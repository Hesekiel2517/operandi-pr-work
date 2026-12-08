//! Word documents (`.docx`) as a Rich Text source: paragraphs, their
//! alignment, and runs with bold, italic, size and font family, turned
//! into TypeOp JSON (typeop_document.rs `load_json`).
//!
//! Follows the TypeOp kit's `docx_import.py` (Leonard Billeke, MIT): a
//! .docx is a zip of XML, and the small part that matters is read
//! directly. The most used size becomes the op's Size; other sizes become
//! a size factor. A bold or italic run without its own family takes the
//! op's Bold, Italic or Bold Italic font.
use crate::Result;
use crate::typeop_document::StyleMap;
use serde_json::{Value, json};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

struct DocxRun {
    text: String,
    bold: bool,
    italic: bool,
    /// Points.
    size: Option<f64>,
    family: String,
}

/// Whether a toggle like `<w:b/>` or `<w:b w:val="1"/>` is on.
fn on(node: Option<roxmltree::Node>) -> bool {
    node.is_some_and(|n| !matches!(n.attribute((W, "val")), Some("0" | "false" | "off")))
}

fn child<'a, 'i>(n: roxmltree::Node<'a, 'i>, name: &str) -> Option<roxmltree::Node<'a, 'i>> {
    n.children()
        .find(|c| c.tag_name().namespace() == Some(W) && c.tag_name().name() == name)
}

fn children<'a, 'i>(
    n: roxmltree::Node<'a, 'i>,
    name: &'static str,
) -> impl Iterator<Item = roxmltree::Node<'a, 'i>> {
    n.children()
        .filter(move |c| c.tag_name().namespace() == Some(W) && c.tag_name().name() == name)
}

/// The document as TypeOp JSON.
pub fn docx_to_json(bytes: &[u8], fonts: &StyleMap) -> Result<String> {
    let parts = crate::interchange::zip::read(bytes).map_err(|e| format!("Not a .docx: {e}"))?;
    let xml = parts
        .iter()
        .find(|(name, _)| name == "word/document.xml")
        .map(|(_, data)| data)
        .ok_or("Not a .docx: it has no word/document.xml")?;
    let xml = std::str::from_utf8(xml).map_err(|_| "The .docx text isn't UTF-8")?;
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("The .docx is damaged: {e}"))?;
    let body = child(doc.root_element(), "body").ok_or("The .docx has no body")?;
    let mut paragraphs = Vec::new();
    let mut sizes: Vec<(f64, usize)> = Vec::new();
    for p in children(body, "p") {
        let align = child(p, "pPr")
            .and_then(|ppr| child(ppr, "jc"))
            .and_then(|jc| jc.attribute((W, "val")))
            .map_or("left", |v| match v {
                "center" => "center",
                "right" | "end" => "right",
                "both" | "distribute" => "justify",
                _ => "left",
            });
        let mut runs = Vec::new();
        for r in children(p, "r") {
            let mut text = String::new();
            for c in r.children() {
                match c.tag_name().name() {
                    "t" => text.push_str(c.text().unwrap_or("")),
                    "tab" => text.push(' '),
                    "br" | "cr" => text.push('\n'),
                    _ => {}
                }
            }
            if text.is_empty() {
                continue;
            }
            let rpr = child(r, "rPr");
            let size = rpr
                .and_then(|x| child(x, "sz"))
                .and_then(|s| s.attribute((W, "val")))
                .and_then(|v| v.parse::<f64>().ok())
                .map(|half_points| half_points / 2.);
            if let Some(s) = size {
                let n = text.chars().count();
                match sizes.iter_mut().find(|(k, _)| (*k - s).abs() < 1e-9) {
                    Some((_, count)) => *count += n,
                    None => sizes.push((s, n)),
                }
            }
            let family = rpr
                .and_then(|x| child(x, "rFonts"))
                .and_then(|f| f.attribute((W, "ascii")).or(f.attribute((W, "hAnsi"))))
                .unwrap_or("")
                .trim()
                .to_owned();
            runs.push(DocxRun {
                text,
                bold: on(rpr.and_then(|x| child(x, "b"))),
                italic: on(rpr.and_then(|x| child(x, "i"))),
                size,
                family,
            });
        }
        paragraphs.push((align, runs));
    }
    // The most used size is the op's Size.
    let base = sizes
        .iter()
        .max_by_key(|(_, n)| *n)
        .map_or(12., |(s, _)| *s);
    let mut blocks = Vec::new();
    for (align, runs) in paragraphs {
        let runs: Vec<Value> = runs
            .into_iter()
            .map(|r| {
                let font = match (r.family.is_empty(), r.bold, r.italic) {
                    (true, false, false) => fonts.regular.clone(),
                    (true, true, false) => fonts.bold.clone(),
                    (true, false, true) => fonts.italic.clone(),
                    (true, true, true) => fonts.bold_italic.clone(),
                    (false, true, true) => format!("{} Bold Italic", r.family),
                    (false, true, false) => format!("{} Bold", r.family),
                    (false, false, true) => format!("{} Italic", r.family),
                    (false, false, false) => r.family.clone(),
                };
                let mut run = json!({ "text": r.text, "font": font });
                if let Some(s) = r.size
                    && (s - base).abs() > 0.01
                {
                    run["sizeFactor"] = json!(((s / base) * 1e4).round() / 1e4);
                }
                run
            })
            .collect();
        if runs.is_empty() {
            continue;
        }
        let mut block = json!({ "type": "paragraph", "runs": runs });
        if align != "left" {
            block["align"] = json!(align);
        }
        blocks.push(block);
    }
    Ok(json!({ "version": 1, "blocks": blocks }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn docx(body: &str) -> Vec<u8> {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>"#
        );
        crate::interchange::zip::write(&[("word/document.xml", xml.as_bytes())]).unwrap()
    }

    fn fonts() -> StyleMap {
        StyleMap {
            regular: "R".into(),
            bold: "B".into(),
            italic: "I".into(),
            bold_italic: "BI".into(),
        }
    }

    #[test]
    fn paragraphs_runs_styles_and_sizes_come_across() {
        let bytes = docx(
            r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr>
                 <w:r><w:rPr><w:b/><w:sz w:val="48"/></w:rPr><w:t>Title</w:t></w:r></w:p>
               <w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t xml:space="preserve">Body </w:t></w:r>
                 <w:r><w:rPr><w:i/><w:b w:val="0"/><w:sz w:val="24"/><w:rFonts w:ascii="Lora"/></w:rPr><w:t>text</w:t></w:r></w:p>
               <w:p></w:p>"#,
        );
        let json: Value = serde_json::from_str(&docx_to_json(&bytes, &fonts()).unwrap()).unwrap();
        let blocks = json["blocks"].as_array().unwrap();
        assert_eq!(blocks.len(), 2, "the empty paragraph is left out");
        assert_eq!(blocks[0]["align"], "center");
        assert_eq!(blocks[0]["runs"][0]["font"], "B");
        // 12 pt is used most: the title is twice that.
        assert_eq!(blocks[0]["runs"][0]["sizeFactor"], 2.0);
        assert_eq!(blocks[1]["runs"][0]["text"], "Body ");
        assert_eq!(blocks[1]["runs"][0]["font"], "R");
        assert!(blocks[1]["runs"][0].get("sizeFactor").is_none());
        assert_eq!(blocks[1]["runs"][1]["font"], "Lora Italic");
    }

    #[test]
    fn other_files_are_errors() {
        assert!(docx_to_json(b"not a zip", &fonts()).is_err());
        let empty = crate::interchange::zip::write(&[("a.txt", b"x".as_slice())]).unwrap();
        let err = docx_to_json(&empty, &fonts()).unwrap_err();
        assert!(err.contains("word/document.xml"), "{err}");
    }
}
