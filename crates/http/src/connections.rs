//! Connections that do nothing must not use the server up (SECURITY.md, "slow connections").
//!
//! A caller can open a connection and never finish a request. Each one costs a file descriptor,
//! and a process has about a thousand. Two guards, at the listener:
//!
//! - one network address reached directly holds at most [`PER_ADDRESS`] connections; the next is
//!   closed at once. A trusted proxy and a private address are not counted: they stand for many
//!   callers (`limits::client`), and a balancer in front is then the one that bounds them;
//! - a connection on which no byte has moved either way for [`IDLE`] is closed, so a peer that
//!   went away does not hold one for ever. It is longer than the longest answer a person can be
//!   waiting for (a model call that times out and is tried again).
//!
//! What this cannot stop is many addresses each trickling a byte now and then: bounding the time
//! a request's head may take needs the HTTP server's own timer, which `axum::serve` does not
//! expose, and is the balancer's work in production.

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use axum::serve::Listener;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::{Instant, Sleep};

use crate::limits::{Net, uncounted};

/// Connections one directly-reached address may hold at once. A browser opens six.
pub const PER_ADDRESS: usize = 64;
/// How long a connection may stay open with no byte moving either way.
pub const IDLE: Duration = Duration::from_secs(300);

type Held = Arc<Mutex<HashMap<IpAddr, usize>>>;

/// A listener whose connections are counted per address and closed when idle.
pub struct Guarded<L: Listener> {
    inner: L,
    /// The network address of a peer, when it has one.
    address: fn(&L::Addr) -> Option<IpAddr>,
    proxies: Vec<Net>,
    held: Held,
    idle: Duration,
}

impl<L: Listener> Guarded<L> {
    /// Guards `inner`. `proxies` are never counted; `address` says which network address a peer has.
    pub fn new(inner: L, proxies: Vec<Net>, address: fn(&L::Addr) -> Option<IpAddr>) -> Self {
        Guarded {
            inner,
            address,
            proxies,
            held: Held::default(),
            idle: IDLE,
        }
    }
}

/// One counted connection of an address; dropping it gives the place back.
struct Place(Held, IpAddr);

impl Drop for Place {
    fn drop(&mut self) {
        let mut held = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(count) = held.get_mut(&self.1) {
            *count -= 1;
            if *count == 0 {
                held.remove(&self.1);
            }
        }
    }
}

impl<L: Listener> Listener for Guarded<L> {
    type Io = Idle<L::Io>;
    type Addr = L::Addr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            let (io, peer) = self.inner.accept().await;
            let counted = (self.address)(&peer).filter(|ip| !uncounted(*ip, &self.proxies));
            let place = match counted {
                None => None,
                Some(ip) => {
                    let mut held = self
                        .held
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let count = held.entry(ip).or_insert(0);
                    if *count >= PER_ADDRESS {
                        // Dropping `io` closes it. Not logged for each: that would be a flood too.
                        continue;
                    }
                    *count += 1;
                    Some(Place(self.held.clone(), ip))
                }
            };
            let idle = Idle {
                io,
                sleep: Box::pin(tokio::time::sleep(self.idle)),
                idle: self.idle,
                _place: place,
            };
            return (idle, peer);
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.inner.local_addr()
    }
}

/// A connection that fails with `TimedOut` once nothing has moved on it for the idle time.
pub struct Idle<Io> {
    io: Io,
    sleep: Pin<Box<Sleep>>,
    idle: Duration,
    _place: Option<Place>,
}

impl<Io> Idle<Io> {
    /// After a read or a write: bytes moved, so the wait starts again; none could move, so the
    /// connection fails if the wait is over.
    fn moved<T>(
        &mut self,
        cx: &mut Context<'_>,
        result: Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        match result {
            Poll::Ready(done) => {
                let again = Instant::now() + self.idle;
                self.sleep.as_mut().reset(again);
                Poll::Ready(done)
            }
            Poll::Pending if self.sleep.as_mut().poll(cx).is_ready() => {
                Poll::Ready(Err(io::ErrorKind::TimedOut.into()))
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

impl<Io: AsyncRead + Unpin> AsyncRead for Idle<Io> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let result = Pin::new(&mut self.io).poll_read(cx, buf);
        self.moved(cx, result)
    }
}

impl<Io: AsyncWrite + Unpin> AsyncWrite for Idle<Io> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.io).poll_write(cx, buf);
        self.moved(cx, result)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, duplex};
    use tokio::sync::mpsc;

    use super::*;

    /// A listener fed by the test: each connection with the address it claims to come from.
    struct Fed(mpsc::UnboundedReceiver<(DuplexStream, IpAddr)>);

    impl Listener for Fed {
        type Io = DuplexStream;
        type Addr = IpAddr;

        async fn accept(&mut self) -> (DuplexStream, IpAddr) {
            self.0.recv().await.expect("the test keeps the sender")
        }

        fn local_addr(&self) -> io::Result<IpAddr> {
            Ok(IpAddr::from([127, 0, 0, 1]))
        }
    }

    fn listener(proxies: &str) -> (mpsc::UnboundedSender<(DuplexStream, IpAddr)>, Guarded<Fed>) {
        let (connect, accepted) = mpsc::unbounded_channel();
        let proxies = crate::limits::trusted(proxies).unwrap();
        (
            connect,
            Guarded::new(Fed(accepted), proxies, |ip| Some(*ip)),
        )
    }

    #[tokio::test]
    async fn one_address_holds_so_many_connections_and_the_next_is_closed() {
        let (connect, mut guarded) = listener("192.0.2.10");
        let attacker = IpAddr::from([203, 0, 113, 7]);
        let mut theirs = Vec::new();
        let mut ours = Vec::new();
        for _ in 0..PER_ADDRESS {
            let (client, server) = duplex(64);
            connect.send((server, attacker)).unwrap();
            theirs.push(client);
            ours.push(guarded.accept().await.0);
        }
        // One more from the same address is closed; someone else's is taken.
        let (mut refused, server) = duplex(64);
        connect.send((server, attacker)).unwrap();
        let (mut other, server) = duplex(64);
        connect
            .send((server, IpAddr::from([198, 51, 100, 1])))
            .unwrap();
        let (_kept, peer) = guarded.accept().await;
        assert_eq!(peer, IpAddr::from([198, 51, 100, 1]));
        assert_eq!(
            refused.read(&mut [0; 8]).await.unwrap(),
            0,
            "closed at once"
        );
        other.write_all(b"x").await.unwrap();
        // A place given back is a place again.
        ours.pop();
        let (_again, server) = duplex(64);
        connect.send((server, attacker)).unwrap();
        assert_eq!(guarded.accept().await.1, attacker);
        // A trusted proxy and a private address stand for many callers: not counted.
        for many in [IpAddr::from([192, 0, 2, 10]), IpAddr::from([10, 0, 0, 5])] {
            for _ in 0..PER_ADDRESS + 5 {
                let (client, server) = duplex(64);
                connect.send((server, many)).unwrap();
                theirs.push(client);
                ours.push(guarded.accept().await.0);
            }
        }
        assert_eq!(guarded.held.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_connection_with_nothing_moving_is_closed_and_one_in_use_is_not() {
        const IDLE: Duration = Duration::from_millis(300);
        let (connect, mut guarded) = listener("");
        guarded.idle = IDLE;
        let (mut client, server) = duplex(64);
        connect
            .send((server, IpAddr::from([203, 0, 113, 7])))
            .unwrap();
        let (mut io, _) = guarded.accept().await;
        // Bytes keep arriving, slower than the wait: it stays open well past it.
        for _ in 0..4 {
            tokio::time::sleep(IDLE / 2).await;
            client.write_all(b"x").await.unwrap();
            assert_eq!(io.read(&mut [0; 8]).await.unwrap(), 1);
        }
        // Then nothing: the read fails when the wait is over, not before.
        let started = Instant::now();
        let error = io.read(&mut [0; 8]).await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(
            started.elapsed() >= IDLE - Duration::from_millis(20),
            "{:?}",
            started.elapsed()
        );
        drop(io);
        assert!(guarded.held.lock().unwrap().is_empty());
    }
}
