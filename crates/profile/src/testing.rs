//! Files for tests, built in code so the repository holds no binary fixtures.

/// A valid one-page PDF showing `lines` in Helvetica, one under another; `extra` objects are
/// appended (numbered from 6) and `catalog_extra` is added inside the catalog dictionary.
pub fn pdf_with(lines: &[&str], extra: &[&[u8]], catalog_extra: &str) -> Vec<u8> {
    let mut content = String::from("BT /F1 11 Tf 14 TL 72 760 Td\n");
    for line in lines {
        let escaped = line
            .replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)");
        content.push_str(&format!("({escaped}) Tj T*\n"));
    }
    content.push_str("ET");
    let mut objects: Vec<Vec<u8>> = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog_extra}>>").into_bytes(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()).into_bytes(),
    ];
    objects.extend(extra.iter().map(|object| object.to_vec()));
    assemble(&objects)
}

/// A one-page PDF showing `lines`.
pub fn pdf(lines: &[&str]) -> Vec<u8> {
    pdf_with(lines, &[], "")
}

/// Numbers `objects` from 1, writes the cross-reference table and the trailer.
pub fn assemble(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        out.extend_from_slice(object);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// The lines of a plain CV, long enough to count as readable.
pub const CV_LINES: [&str; 12] = [
    "Ada Tremblay",
    "Data Analyst, Toronto, Ontario",
    "Experience",
    "Shopify, Data Analyst, 2022 to 2025",
    "Built weekly revenue dashboards in SQL and Python for the merchant success team.",
    "Cut the monthly reporting cycle from five days to two by automating exports.",
    "Loblaw Digital, Junior Analyst, 2020 to 2022",
    "Analysed basket data for 2,400 stores and presented findings to category managers.",
    "Education",
    "University of Waterloo, Bachelor of Mathematics, Statistics, 2020",
    "Skills",
    "SQL, Python, pandas, Looker, Excel, A/B testing, stakeholder communication",
];
