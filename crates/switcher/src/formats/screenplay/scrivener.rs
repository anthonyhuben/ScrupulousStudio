//! Scrivener (.scriv) project import adapter.
use crate::{Result, rtf, text, zip};
use scrupulous_studio_doc::Document;
use std::path::Path;

fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let mut it_a = a.chars().peekable();
    let mut it_b = b.chars().peekable();

    loop {
        match (it_a.peek(), it_b.peek()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(ca), Some(cb)) if ca.is_ascii_digit() && cb.is_ascii_digit() => {
                let mut num_a: u64 = 0;
                while let Some(d) = it_a.peek().and_then(|c| c.to_digit(10)) {
                    num_a = num_a.saturating_mul(10).saturating_add(d as u64);
                    it_a.next();
                }
                let mut num_b: u64 = 0;
                while let Some(d) = it_b.peek().and_then(|c| c.to_digit(10)) {
                    num_b = num_b.saturating_mul(10).saturating_add(d as u64);
                    it_b.next();
                }
                if num_a != num_b {
                    return num_a.cmp(&num_b);
                }
            }
            (Some(&ca), Some(&cb)) => {
                let ca_lower = ca.to_ascii_lowercase();
                let cb_lower = cb.to_ascii_lowercase();
                if ca_lower != cb_lower {
                    return ca_lower.cmp(&cb_lower);
                }
                it_a.next();
                it_b.next();
            }
        }
    }
}

pub fn read_bytes(bytes: &[u8]) -> Result<Document> {
    if bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04]) {
        let entries = zip::unpack(bytes)?;
        // Collect all doc entries in Files/Docs/ or Files/Data/
        let mut doc_entries: Vec<_> = entries
            .iter()
            .filter(|e| {
                (e.path.contains("Files/Docs/") || e.path.contains("Files/Data/"))
                    && (e.path.ends_with(".rtf")
                        || e.path.ends_with(".txt")
                        || e.path.ends_with(".fountain"))
            })
            .collect();
        // Scrivener stores Binder documents as separate files with numeric names; natural sort
        // reconstructs the intended draft order so document 2 comes before document 10.
        doc_entries.sort_by(|a, b| natural_cmp(&a.path, &b.path));

        let mut combined_doc = Document::default();
        combined_doc.paragraphs.clear();

        for entry in doc_entries {
            let text = crate::decode_text(&entry.data);
            // Each Binder item may use a different interchange encoding; normalize each one
            // through its own reader, then allocate fresh IDs as paragraphs enter the combined doc.
            let sub_doc = if entry.path.ends_with(".rtf") || text.trim_start().starts_with("{\\rtf")
            {
                rtf::read_bytes(&entry.data)?
            } else if entry.path.ends_with(".fountain") {
                crate::fountain::read(&text)?
            } else {
                text::read_formatted(&text)?
            };
            for mut p in sub_doc.paragraphs {
                p.id = combined_doc.allocate_id()?;
                combined_doc.paragraphs.push(p);
            }
        }

        if !combined_doc.paragraphs.is_empty() {
            return Ok(combined_doc);
        }
    }

    // Fallback: treat as RTF, Fountain, or text
    let str_val = crate::decode_text(bytes);
    if str_val.trim_start().starts_with("{\\rtf") {
        rtf::read_bytes(bytes)
    } else {
        crate::fountain::read(&str_val).or_else(|_| text::read_formatted(&str_val))
    }
}

pub fn read_path(path: &Path) -> Result<Document> {
    if path.is_dir() {
        for sub_dir in ["Files/Docs", "Files/Data"] {
            let docs_dir = path.join(sub_dir);
            if docs_dir.is_dir() {
                let mut paths: Vec<_> = std::fs::read_dir(&docs_dir)
                    .map_err(|e| crate::Error::Invalid(e.to_string()))?
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| {
                        p.extension()
                            .is_some_and(|ext| ext == "rtf" || ext == "txt" || ext == "fountain")
                    })
                    .collect();

                // Sort paths by natural numeric order
                paths.sort_by(|a, b| natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));

                let mut combined_doc = Document::default();
                combined_doc.paragraphs.clear();

                for p_path in paths {
                    let bytes =
                        std::fs::read(&p_path).map_err(|e| crate::Error::Invalid(e.to_string()))?;
                    let text = crate::decode_text(&bytes);
                    let sub_doc = if p_path.extension().is_some_and(|ext| ext == "rtf")
                        || text.trim_start().starts_with("{\\rtf")
                    {
                        rtf::read_bytes(&bytes)?
                    } else if p_path.extension().is_some_and(|ext| ext == "fountain") {
                        crate::fountain::read(&text)?
                    } else {
                        text::read_formatted(&text)?
                    };
                    for mut p in sub_doc.paragraphs {
                        p.id = combined_doc.allocate_id()?;
                        combined_doc.paragraphs.push(p);
                    }
                }

                if !combined_doc.paragraphs.is_empty() {
                    scrupulous_studio_doc::emphasis::mark_imported_document(&mut combined_doc);
                    combined_doc.validate()?;
                    return Ok(combined_doc);
                }
            }
        }
    }

    let bytes = std::fs::read(path).map_err(|e| crate::Error::Invalid(e.to_string()))?;
    crate::finish_import(read_bytes(&bytes)?, &bytes)
}
