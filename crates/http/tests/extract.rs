//! The PDF extractor against hostile files (objective 19, LOG #79). Each case runs the real
//! binary in `extract` mode, as the server does; the property tested is that the server gets
//! an answer (text or `None`) within the time limit, whatever the file does to the child.

use std::io::Write;
use std::time::{Duration, Instant};

use http::extract::{TIME_LIMIT, pdf_text};
use profile::testing::{CV_LINES, assemble, pdf, pdf_with};

const APP: &str = env!("CARGO_BIN_EXE_app");

async fn extract(bytes: &[u8]) -> (Option<String>, Duration) {
    let started = Instant::now();
    let text = pdf_text(std::path::Path::new(APP), bytes).await;
    (text, started.elapsed())
}

fn in_time(took: Duration) {
    assert!(took < TIME_LIMIT + Duration::from_secs(2), "took {took:?}");
}

#[tokio::test]
async fn a_cv_comes_back_as_text_and_files_without_text_do_not() {
    let (text, took) = extract(&pdf(&CV_LINES)).await;
    let text = text.expect("a plain CV is read");
    assert!(text.contains("Ada Tremblay") && text.contains("stakeholder communication"));
    in_time(took);
    for bytes in [
        pdf(&["Ada Tremblay"]),
        b"%PDF-1.7\n garbage".to_vec(),
        Vec::new(),
    ] {
        let (text, took) = extract(&bytes).await;
        assert_eq!(text, None);
        in_time(took);
    }
}

/// A content stream that inflates to 1.5 GB of spaces, twice compressed so the file stays
/// small: more than the child may map.
fn compression_bomb() -> Vec<u8> {
    let compress = |data: &mut dyn FnMut(&mut dyn Write)| {
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        data(&mut encoder);
        encoder.finish().unwrap()
    };
    let chunk = vec![b' '; 1 << 20];
    let once = compress(&mut |out| {
        for _ in 0..1536 {
            out.write_all(&chunk).unwrap();
        }
    });
    let twice = compress(&mut |out| out.write_all(&once).unwrap());
    let mut content = format!(
        "<< /Length {} /Filter [/FlateDecode /FlateDecode] >>\nstream\n",
        twice.len()
    )
    .into_bytes();
    content.extend_from_slice(&twice);
    content.extend_from_slice(b"\nendstream");
    let page = b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>".to_vec();
    assemble(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        page,
        content,
    ])
}

#[tokio::test]
async fn hostile_files_cost_one_child_process_and_never_the_server() {
    let deep = format!("/Deep {}{}", "[".repeat(500_000), "]".repeat(500_000));
    let mut broken_xref = pdf(&CV_LINES);
    let at = broken_xref.windows(5).position(|w| w == b"xref\n").unwrap();
    broken_xref[at + 5..at + 40].fill(b'9');
    let mut truncated = pdf(&CV_LINES);
    truncated.truncate(truncated.len() / 2);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("compression bomb", compression_bomb()),
        ("nesting 500,000 deep", pdf_with(&CV_LINES, &[], &deep)),
        (
            "a page tree that contains itself and claims a billion pages",
            assemble(&[
                b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
                b"<< /Type /Pages /Kids [2 0 R 3 0 R] /Count 1000000000 >>".to_vec(),
                b"<< /Type /Pages /Parent 2 0 R /Kids [2 0 R] /Count 1000000000 >>".to_vec(),
            ]),
        ),
        (
            "a reference loop",
            pdf_with(&CV_LINES, &[b"7 0 R", b"6 0 R"], "/Loop 6 0 R "),
        ),
        ("a broken cross-reference table", broken_xref),
        ("half a file", truncated),
    ];
    for (name, bytes) in cases {
        let (text, took) = extract(&bytes).await;
        in_time(took);
        if let Some(text) = text {
            assert!(text.len() as u64 <= profile::cv::MAX_TEXT_BYTES, "{name}");
        }
    }
    // The server process is still here, and still reads a good file.
    assert!(extract(&pdf(&CV_LINES)).await.0.is_some());
}
