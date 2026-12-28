//! Pure safe-Rust `.docx` (OOXML) reader, creator, and paragraph appender.
//!
//! Uses `miniz_oxide` for Deflate decompression of existing Microsoft Word / LibreOffice
//! documents and writes standard store-mode ZIP archives with IEEE CRC-32 checksums.
//! Zero `unsafe` code, zero external processes, zero macro/script execution.

#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};

const MAX_DOCX_BYTES: u64 = 4 * 1024 * 1024;
const CONTENT_TYPES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;

const ROOT_RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

const DOC_RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let slice = bytes.get(off..off + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

struct ZipEntry {
    name: String,
    method: u16,
    crc32: u32,
    uncompressed_size: u32,
    raw_data: Vec<u8>,
}

fn parse_zip_entries(archive: &[u8]) -> Result<Vec<ZipEntry>, String> {
    if archive.len() < 22 {
        return Err("file is too small to be a valid .docx archive".to_string());
    }
    let min_eocd = archive.len().saturating_sub(65_557);
    let mut eocd_off = None;
    let mut i = archive.len() - 22;
    loop {
        if archive.get(i..i + 4) == Some(&[0x50, 0x4b, 0x05, 0x06]) {
            eocd_off = Some(i);
            break;
        }
        if i == min_eocd {
            break;
        }
        i -= 1;
    }
    let eocd = eocd_off.ok_or_else(|| "missing ZIP end-of-central-directory".to_string())?;
    let total_entries = read_u16_le(archive, eocd + 10).ok_or("corrupt EOCD entry count")? as usize;
    let cd_offset = read_u32_le(archive, eocd + 16).ok_or("corrupt EOCD offset")? as usize;

    let mut pos = cd_offset;
    let mut entries = Vec::with_capacity(total_entries.min(256));
    for _ in 0..total_entries {
        if archive.get(pos..pos + 4) != Some(&[0x50, 0x4b, 0x01, 0x02]) {
            return Err("corrupt ZIP central directory header".to_string());
        }
        let method = read_u16_le(archive, pos + 10).ok_or("corrupt ZIP method")?;
        let crc = read_u32_le(archive, pos + 16).ok_or("corrupt ZIP crc")?;
        let comp_size = read_u32_le(archive, pos + 20).ok_or("corrupt ZIP comp size")? as usize;
        let uncomp_size = read_u32_le(archive, pos + 24).ok_or("corrupt ZIP uncomp size")?;
        let name_len = read_u16_le(archive, pos + 28).ok_or("corrupt ZIP name len")? as usize;
        let extra_len = read_u16_le(archive, pos + 30).ok_or("corrupt ZIP extra len")? as usize;
        let comment_len = read_u16_le(archive, pos + 32).ok_or("corrupt ZIP comment len")? as usize;
        let local_off = read_u32_le(archive, pos + 42).ok_or("corrupt ZIP local offset")? as usize;

        let name_slice = archive
            .get(pos + 46..pos + 46 + name_len)
            .ok_or("truncated ZIP entry name")?;
        let name = String::from_utf8_lossy(name_slice).into_owned();
        pos = pos
            .checked_add(46 + name_len + extra_len + comment_len)
            .ok_or("ZIP central directory overflow")?;

        if archive.get(local_off..local_off + 4) != Some(&[0x50, 0x4b, 0x03, 0x04]) {
            return Err(format!("corrupt local header for '{name}'"));
        }
        let l_name_len = read_u16_le(archive, local_off + 26).ok_or("corrupt local name len")? as usize;
        let l_extra_len = read_u16_le(archive, local_off + 28).ok_or("corrupt local extra len")? as usize;
        let data_start = local_off
            .checked_add(30 + l_name_len + l_extra_len)
            .ok_or("local header overflow")?;
        let data_end = data_start
            .checked_add(comp_size)
            .ok_or("compressed data overflow")?;
        let raw_data = archive
            .get(data_start..data_end)
            .ok_or_else(|| format!("truncated entry data for '{name}'"))?
            .to_vec();

        entries.push(ZipEntry {
            name,
            method,
            crc32: crc,
            uncompressed_size: uncomp_size,
            raw_data,
        });
    }
    Ok(entries)
}

fn decompress_entry(entry: &ZipEntry) -> Result<Vec<u8>, String> {
    match entry.method {
        0 => Ok(entry.raw_data.clone()),
        8 => miniz_oxide::inflate::decompress_to_vec(&entry.raw_data)
            .map_err(|e| format!("Deflate decompression failed for '{}': {e:?}", entry.name)),
        other => Err(format!(
            "unsupported ZIP compression method {other} for '{}'",
            entry.name
        )),
    }
}

fn build_zip_bytes(entries: &[ZipEntry]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut cd = Vec::new();

    for e in entries {
        let local_offset = u32::try_from(out.len()).map_err(|_| "archive exceeds 4 GiB")?;
        let name_bytes = e.name.as_bytes();
        let name_len = u16::try_from(name_bytes.len()).map_err(|_| "entry name too long")?;
        let comp_len = u32::try_from(e.raw_data.len()).map_err(|_| "entry exceeds 4 GiB")?;

        // Local file header
        out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&e.method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&e.crc32.to_le_bytes());
        out.extend_from_slice(&comp_len.to_le_bytes());
        out.extend_from_slice(&e.uncompressed_size.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&e.raw_data);

        // Central directory header
        cd.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
        cd.extend_from_slice(&20u16.to_le_bytes()); // version made by
        cd.extend_from_slice(&20u16.to_le_bytes()); // version needed
        cd.extend_from_slice(&0u16.to_le_bytes()); // flags
        cd.extend_from_slice(&e.method.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes()); // mod time
        cd.extend_from_slice(&0u16.to_le_bytes()); // mod date
        cd.extend_from_slice(&e.crc32.to_le_bytes());
        cd.extend_from_slice(&comp_len.to_le_bytes());
        cd.extend_from_slice(&e.uncompressed_size.to_le_bytes());
        cd.extend_from_slice(&name_len.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes()); // extra len
        cd.extend_from_slice(&0u16.to_le_bytes()); // comment len
        cd.extend_from_slice(&0u16.to_le_bytes()); // disk number
        cd.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        cd.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        cd.extend_from_slice(&local_offset.to_le_bytes());
        cd.extend_from_slice(name_bytes);
    }

    let cd_offset = u32::try_from(out.len()).map_err(|_| "archive exceeds 4 GiB")?;
    let cd_size = u32::try_from(cd.len()).map_err(|_| "central directory exceeds 4 GiB")?;
    let count = u16::try_from(entries.len()).map_err(|_| "too many ZIP entries")?;

    out.extend_from_slice(&cd);
    out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
    out.extend_from_slice(&0u16.to_le_bytes()); // disk num
    out.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len
    Ok(out)
}

fn store_entry(name: &str, bytes: &[u8]) -> ZipEntry {
    ZipEntry {
        name: name.to_string(),
        method: 0,
        crc32: crc32(bytes),
        uncompressed_size: bytes.len() as u32,
        raw_data: bytes.to_vec(),
    }
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\0'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F' => {}
            _ => out.push(ch),
        }
    }
    out
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn paragraphs_xml(text: &str) -> String {
    let mut out = String::new();
    for line in text.split('\n') {
        let clean = line.trim_end_matches('\r');
        out.push_str(r#"<w:p><w:r><w:t xml:space="preserve">"#);
        out.push_str(&xml_escape(clean));
        out.push_str("</w:t></w:r></w:p>");
    }
    out
}

fn extract_document_xml_text(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    let mut in_text = false;
    while let Some(lt) = rest.find('<') {
        if in_text {
            out.push_str(&xml_unescape(&rest[..lt]));
        }
        let after_lt = &rest[lt + 1..];
        let Some(gt) = after_lt.find('>') else {
            break;
        };
        let tag = after_lt[..gt].trim();
        let tag_name = tag.split_whitespace().next().unwrap_or("");
        match tag_name {
            "w:t" => in_text = !tag.ends_with('/'),
            "/w:t" => in_text = false,
            "/w:p" => {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
            }
            "w:br" | "w:br/" => out.push('\n'),
            "w:tab" | "w:tab/" => out.push('\t'),
            _ => {}
        }
        rest = &after_lt[gt + 1..];
    }
    out.trim_end().to_string()
}

/// Reads plain text from a Microsoft Word / LibreOffice `.docx` file (supports Store & Deflate).
pub fn read_docx_text(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("cannot read '{}': {e}", path.display()))?;
    if meta.len() > MAX_DOCX_BYTES {
        return Err("Word document exceeds 4 MiB read limit".to_string());
    }
    let bytes = fs::read(path).map_err(|e| format!("read failed: {e}"))?;
    let entries = parse_zip_entries(&bytes)?;
    let doc_entry = entries
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case("word/document.xml"))
        .ok_or_else(|| "missing word/document.xml inside .docx".to_string())?;
    let xml_bytes = decompress_entry(doc_entry)?;
    let xml = String::from_utf8_lossy(&xml_bytes);
    Ok(extract_document_xml_text(&xml))
}

/// Creates a new `.docx` Word document, or appends paragraphs while preserving existing ZIP entries.
pub fn write_docx_text(path: &Path, text: &str, append: bool) -> Result<PathBuf, String> {
    let target = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("docx")) {
        path.to_path_buf()
    } else {
        path.with_extension("docx")
    };

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create parent dir: {e}"))?;
    }

    let entries = if append && target.is_file() {
        let meta = fs::metadata(&target).map_err(|e| e.to_string())?;
        if meta.len() > MAX_DOCX_BYTES {
            return Err("existing Word document exceeds 4 MiB limit".to_string());
        }
        let existing_bytes = fs::read(&target).map_err(|e| e.to_string())?;
        let mut parsed = parse_zip_entries(&existing_bytes)?;
        let idx = parsed
            .iter()
            .position(|e| e.name.eq_ignore_ascii_case("word/document.xml"))
            .ok_or_else(|| "existing .docx is missing word/document.xml".to_string())?;
        let xml_bytes = decompress_entry(&parsed[idx])?;
        let xml = String::from_utf8_lossy(&xml_bytes).into_owned();
        let updated_xml = if let Some(body_end) = xml.rfind("</w:body>") {
            let mut merged = String::with_capacity(xml.len() + text.len() + 64);
            merged.push_str(&xml[..body_end]);
            merged.push_str(&paragraphs_xml(text));
            merged.push_str(&xml[body_end..]);
            merged
        } else {
            return Err("existing word/document.xml is missing </w:body>".to_string());
        };
        parsed[idx] = store_entry("word/document.xml", updated_xml.as_bytes());
        parsed
    } else {
        let doc_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{}<w:sectPr/></w:body></w:document>"#,
            paragraphs_xml(text)
        );
        vec![
            store_entry("[Content_Types].xml", CONTENT_TYPES_XML.as_bytes()),
            store_entry("_rels/.rels", ROOT_RELS_XML.as_bytes()),
            store_entry("word/_rels/document.xml.rels", DOC_RELS_XML.as_bytes()),
            store_entry("word/document.xml", doc_xml.as_bytes()),
        ]
    };

    let archive = build_zip_bytes(&entries)?;
    fs::write(&target, archive).map_err(|e| format!("failed to write '{}': {e}", target.display()))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docx_create_read_and_append_roundtrip() {
        let dir = std::env::temp_dir().join(format!("redemption_docx_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("sample.docx");

        let created = write_docx_text(&path, "Hello <Word> & Redemption 2.0!", false).expect("create docx");
        assert_eq!(created, path);
        assert_eq!(
            read_docx_text(&path).expect("read created docx"),
            "Hello <Word> & Redemption 2.0!"
        );

        write_docx_text(&path, "Second line appended.\nThird line.", true).expect("append docx");
        let after = read_docx_text(&path).expect("read appended docx");
        assert_eq!(
            after,
            "Hello <Word> & Redemption 2.0!\nSecond line appended.\nThird line."
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn docx_reads_deflate_compressed_document_xml() {
        let xml = r#"<?xml version="1.0"?><w:document><w:body><w:p><w:r><w:t>Compressed OK</w:t></w:r></w:p></w:body></w:document>"#;
        let compressed = miniz_oxide::deflate::compress_to_vec(xml.as_bytes(), 6);
        let entry = ZipEntry {
            name: "word/document.xml".to_string(),
            method: 8,
            crc32: crc32(xml.as_bytes()),
            uncompressed_size: xml.len() as u32,
            raw_data: compressed,
        };
        let zip = build_zip_bytes(&[entry]).expect("build deflate zip");
        let dir = std::env::temp_dir().join(format!("redemption_docx_deflate_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("compressed.docx");
        fs::write(&path, zip).unwrap();
        assert_eq!(read_docx_text(&path).expect("read deflate docx"), "Compressed OK");
        let _ = fs::remove_dir_all(&dir);
    }
}
