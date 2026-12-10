//! PDF text in a process of its own (objective 19, LOG #79). A CV is untrusted input and PDF
//! parsers are a classic place for crashes and memory blow-ups, so the parsing never runs in
//! the server: the server starts `app extract`, hands it the file on standard input with an
//! empty environment, and reads Markdown back. The child first limits itself (CPU seconds,
//! address space on Linux, no new files or sockets, no core file); the parent kills it after
//! `TIME_LIMIT`. Anything short of a clean answer with enough text means the PDF goes to the
//! model whole, as before, so a hostile file costs at most one child process.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{ExitCode, Stdio};
use std::time::Duration;

use profile::cv::{MAX_FILE_BYTES, MAX_TEXT_BYTES};
use rlimit::Resource;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The mode name on the command line.
pub const MODE: &str = "extract";
/// The wall-clock time the parent waits.
pub const TIME_LIMIT: Duration = Duration::from_secs(10);
/// CPU seconds the child may use.
pub const CPU_SECONDS: u64 = 8;
/// Address space the child may map (enforced on Linux; macOS ignores it, and the time limit
/// still holds there).
pub const MEMORY_BYTES: u64 = 1 << 30;

/// The child: limits itself, then reads the PDF and writes Markdown.
pub fn child() -> ExitCode {
    limit_self();
    ExitCode::from(answer(std::io::stdin(), std::io::stdout()))
}

/// The child's work, apart from its limits: 0 when text was written, 2 when the file was
/// too large or not readable.
pub fn answer(input: impl Read, mut output: impl Write) -> u8 {
    let mut bytes = Vec::new();
    let read = input
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() > MAX_FILE_BYTES {
        return 2;
    }
    match profile::cv::pdf_markdown(&bytes) {
        Ok(text) if output.write_all(text.as_bytes()).is_ok() => 0,
        _ => 2,
    }
}

/// Each limit is best effort: a system that refuses one still has the parent's time limit.
fn limit_self() {
    let _ = rlimit::setrlimit(Resource::CPU, CPU_SECONDS, CPU_SECONDS);
    let _ = rlimit::setrlimit(Resource::AS, MEMORY_BYTES, MEMORY_BYTES);
    let _ = rlimit::setrlimit(Resource::CORE, 0, 0);
    // No file may grow, and no descriptor beyond standard input, output and error may open:
    // no files, no sockets.
    let _ = rlimit::setrlimit(Resource::FSIZE, 0, 0);
    let _ = rlimit::setrlimit(Resource::NOFILE, 3, 3);
}

/// The parent: the PDF's text as Markdown, or `None` when the child failed, was too slow or
/// found too little text (the caller then sends the PDF to the model whole).
pub async fn pdf_text(program: &Path, bytes: &[u8]) -> Option<String> {
    let mut child = tokio::process::Command::new(program)
        .arg(MODE)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let stdout = child.stdout.take()?;
    let input = bytes.to_vec();
    let work = async move {
        let write = async move {
            // A child that stops reading early (it refused the file) closes the pipe: fine.
            let _ = stdin.write_all(&input).await;
        };
        let read = async move {
            let mut out = Vec::new();
            let _ = stdout.take(MAX_TEXT_BYTES + 1).read_to_end(&mut out).await;
            out
        };
        let ((), out) = tokio::join!(write, read);
        let status = child.wait().await.ok()?;
        if !status.success() || out.len() as u64 > MAX_TEXT_BYTES {
            return None;
        }
        String::from_utf8(out).ok()
    };
    // On time out the future is dropped, and with it the child, which is then killed.
    tokio::time::timeout(TIME_LIMIT, work).await.ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_child_writes_text_or_answers_two() {
        let mut out = Vec::new();
        assert_eq!(
            answer(
                &profile::testing::pdf(&profile::testing::CV_LINES)[..],
                &mut out
            ),
            0
        );
        assert!(String::from_utf8(out).unwrap().contains("Ada Tremblay"));
        let mut out = Vec::new();
        assert_eq!(answer(&b"%PDF-1.7 nothing"[..], &mut out), 2);
        assert!(out.is_empty());
        let too_large = vec![b' '; MAX_FILE_BYTES + 1];
        assert_eq!(answer(&too_large[..], Vec::new()), 2);
    }

    #[tokio::test]
    async fn a_missing_program_means_no_text() {
        assert_eq!(
            pdf_text(Path::new("/nonexistent/app"), b"%PDF-").await,
            None
        );
    }
}
