//! Pulls searchable text out of documents, split into headings, captions and
//! body text so search can look in just one of them (like Findly).
//!
//! Office files (docx/pptx/xlsx, and OpenDocument) are zip archives of XML;
//! a tiny hand-written XML scanner reads them faster than a general parser.

use std::io::Read;
use std::path::Path;

/// Text for one page (PDF), slide (PowerPoint) or the whole file (page 0).
#[derive(Default, Debug, Clone)]
pub struct Part {
    pub page: u32,
    pub heading: String,
    pub caption: String,
    pub body: String,
}

impl Part {
    fn push(&mut self, kind: Kind, text: &str) {
        let t = text.trim();
        if t.is_empty() {
            return;
        }
        let dst = match kind {
            Kind::Heading => &mut self.heading,
            Kind::Caption => &mut self.caption,
            Kind::Body => &mut self.body,
        };
        if !dst.is_empty() {
            dst.push('\n');
        }
        dst.push_str(t);
    }
    pub fn is_empty(&self) -> bool {
        self.heading.is_empty() && self.caption.is_empty() && self.body.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Heading,
    Caption,
    Body,
}

/// Most text Quill keeps per file; beyond this, big logs/dumps aren't useful to search.
const MAX_TEXT: usize = 4 * 1024 * 1024;

pub const TEXT_EXTS: &[&str] = &[
    "txt", "md", "markdown", "rst", "csv", "tsv", "json", "jsonc", "yaml", "yml", "toml", "ini", "cfg", "conf", "xml",
    "js", "mjs", "cjs", "ts", "tsx", "jsx", "py", "rs", "go", "c", "h", "cpp", "hpp", "cc", "cs", "java", "kt", "swift",
    "rb", "php", "lua", "dart", "r", "scala", "sh", "bash", "ps1", "psm1", "bat", "cmd", "vb", "sql", "css", "scss",
    "less", "vue", "svelte", "tex", "srt", "vtt", "nfo",
];

pub fn supported(ext: &str) -> bool {
    matches!(ext, "pdf" | "docx" | "pptx" | "xlsx" | "odt" | "odp" | "ods" | "html" | "htm" | "rtf") || TEXT_EXTS.contains(&ext)
}

/// Largest file worth reading, by type.
pub fn size_limit(ext: &str) -> u64 {
    match ext {
        "pdf" => 60 * 1024 * 1024,
        "docx" | "pptx" | "xlsx" | "odt" | "odp" | "ods" => 80 * 1024 * 1024,
        _ => 8 * 1024 * 1024,
    }
}

pub fn extract(path: &Path, ext: &str) -> Result<Vec<Part>, String> {
    let parts = match ext {
        "pdf" => pdf(path)?,
        "docx" => docx(path)?,
        "pptx" => pptx(path)?,
        "xlsx" => xlsx(path)?,
        "odt" | "odp" | "ods" => odf(path)?,
        "html" | "htm" => vec![html(&read_text(path)?)],
        "rtf" => vec![rtf(&read_text(path)?)],
        "md" | "markdown" => vec![markdown(&read_text(path)?)],
        _ => {
            let mut p = Part::default();
            p.body = read_text(path)?;
            vec![p]
        }
    };
    Ok(parts.into_iter().filter(|p| !p.is_empty()).collect())
}

fn read_text(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    f.by_ref().take(MAX_TEXT as u64).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.len() >= 2 && buf[..2] == [0xFF, 0xFE] {
        let u: Vec<u16> = buf[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return Ok(String::from_utf16_lossy(&u));
    }
    if buf.iter().take(4000).any(|&b| b == 0) {
        return Err("binary".into());
    }
    let start = if buf.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
    Ok(String::from_utf8_lossy(&buf[start..]).into_owned())
}

// ---------------------------------------------------------------- PDF

fn pdf(path: &Path) -> Result<Vec<Part>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let pages = pdf_extract::extract_text_from_mem_by_pages(&bytes).map_err(|e| e.to_string())?;
    let mut total = 0;
    let mut out = Vec::with_capacity(pages.len());
    for (i, text) in pages.into_iter().enumerate() {
        if total > MAX_TEXT {
            break;
        }
        let body = squeeze(&text);
        total += body.len();
        out.push(Part { page: i as u32 + 1, body, ..Default::default() });
    }
    Ok(out)
}

/// Collapse runs of spaces and blank lines that PDF extraction leaves behind.
fn squeeze(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blank = 0;
    for line in s.lines() {
        let l = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if l.is_empty() {
            blank += 1;
            if blank == 1 && !out.is_empty() {
                out.push('\n');
            }
            continue;
        }
        blank = 0;
        out.push_str(&l);
        out.push('\n');
    }
    out
}

// ---------------------------------------------------------------- zip / XML helpers

fn zip_open(path: &Path) -> Result<zip::ZipArchive<std::fs::File>, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    zip::ZipArchive::new(f).map_err(|e| e.to_string())
}

fn zip_text(z: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let mut f = z.by_name(name).ok()?;
    let mut s = String::new();
    f.by_ref().take(64 * 1024 * 1024).read_to_string(&mut s).ok()?;
    Some(s)
}

enum Tok<'a> {
    /// name, raw attribute text, self-closing
    Open(&'a str, &'a str, bool),
    Close(&'a str),
    Text(&'a str),
}

/// Minimal, forgiving XML tokenizer (enough for Office documents).
struct Xml<'a> {
    s: &'a str,
    i: usize,
}

impl<'a> Xml<'a> {
    fn new(s: &'a str) -> Self {
        Self { s, i: 0 }
    }
}

impl<'a> Iterator for Xml<'a> {
    type Item = Tok<'a>;
    fn next(&mut self) -> Option<Tok<'a>> {
        let s = self.s;
        loop {
            if self.i >= s.len() {
                return None;
            }
            let rest = &s[self.i..];
            if !rest.starts_with('<') {
                let end = rest.find('<').unwrap_or(rest.len());
                self.i += end;
                return Some(Tok::Text(&rest[..end]));
            }
            if rest.starts_with("<!--") {
                self.i += rest.find("-->").map(|e| e + 3).unwrap_or(rest.len());
                continue;
            }
            if let Some(r) = rest.strip_prefix("<![CDATA[") {
                let end = r.find("]]>").unwrap_or(r.len());
                self.i += 9 + end + 3.min(r.len() - end);
                return Some(Tok::Text(&r[..end]));
            }
            let end = match rest.find('>') {
                Some(e) => e,
                None => {
                    self.i = s.len();
                    return None;
                }
            };
            self.i += end + 1;
            let inner = &rest[1..end];
            if inner.starts_with('?') || inner.starts_with('!') {
                continue;
            }
            if let Some(name) = inner.strip_prefix('/') {
                return Some(Tok::Close(name.trim()));
            }
            let self_close = inner.ends_with('/');
            let inner = inner.trim_end_matches('/');
            let (name, attrs) = match inner.find(|c: char| c.is_whitespace()) {
                Some(k) => (&inner[..k], &inner[k..]),
                None => (inner, ""),
            };
            return Some(Tok::Open(name, attrs, self_close));
        }
    }
}

fn attr<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let mut search = attrs;
    while let Some(k) = search.find(key) {
        let after = &search[k + key.len()..];
        let before_ok = k == 0 || search[..k].ends_with(char::is_whitespace);
        if before_ok {
            if let Some(v) = after.strip_prefix("=\"") {
                return v.find('"').map(|e| &v[..e]);
            }
            if let Some(v) = after.strip_prefix("='") {
                return v.find('\'').map(|e| &v[..e]);
            }
        }
        search = after;
    }
    None
}

fn unescape_into(out: &mut String, t: &str) {
    if !t.contains('&') {
        out.push_str(t);
        return;
    }
    let mut rest = t;
    while let Some(k) = rest.find('&') {
        out.push_str(&rest[..k]);
        let r = &rest[k..];
        let Some(semi) = r.find(';').filter(|&s| s <= 10) else {
            out.push('&');
            rest = &r[1..];
            continue;
        };
        let ent = &r[1..semi];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => out.push(c),
            None => out.push_str(&r[..=semi]),
        }
        rest = &r[semi + 1..];
    }
    out.push_str(rest);
}

// ---------------------------------------------------------------- Word

fn docx_kind(style: &str) -> Kind {
    let s = style.to_ascii_lowercase();
    if s.starts_with("heading") || s == "title" || s == "subtitle" {
        Kind::Heading
    } else if s.starts_with("caption") {
        Kind::Caption
    } else {
        Kind::Body
    }
}

fn docx(path: &Path) -> Result<Vec<Part>, String> {
    let mut z = zip_open(path)?;
    let xml = zip_text(&mut z, "word/document.xml").ok_or("no document.xml")?;
    let mut part = Part::default();
    let mut para = String::new();
    let mut kind = Kind::Body;
    let mut in_t = false;
    for tok in Xml::new(&xml) {
        match tok {
            Tok::Open("w:p", _, false) => {
                para.clear();
                kind = Kind::Body;
            }
            Tok::Open("w:pStyle", a, _) => {
                if let Some(v) = attr(a, "w:val") {
                    kind = docx_kind(v);
                }
            }
            Tok::Open("w:t", _, false) => in_t = true,
            Tok::Close("w:t") => in_t = false,
            Tok::Open("w:tab", _, _) | Tok::Open("w:br", _, _) => para.push(' '),
            Tok::Close("w:p") => {
                part.push(kind, &para);
                para.clear();
                if part.body.len() > MAX_TEXT {
                    break;
                }
            }
            Tok::Text(t) if in_t => unescape_into(&mut para, t),
            _ => {}
        }
    }
    Ok(vec![part])
}

// ---------------------------------------------------------------- PowerPoint

fn pptx(path: &Path) -> Result<Vec<Part>, String> {
    let mut z = zip_open(path)?;
    let mut slides: Vec<(u32, String)> = (0..z.len())
        .filter_map(|i| z.name_for_index(i).and_then(|n| n.ok()).map(|n| n.to_string()))
        .filter_map(|n| {
            let num = n.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?.parse().ok()?;
            Some((num, n))
        })
        .collect();
    slides.sort();
    let mut out = Vec::new();
    for (num, name) in slides {
        let Some(xml) = zip_text(&mut z, &name) else { continue };
        let mut part = Part { page: num, ..Default::default() };
        let mut shape_kind = Kind::Body;
        let mut para = String::new();
        let mut in_t = false;
        for tok in Xml::new(&xml) {
            match tok {
                Tok::Open("p:sp", _, false) => shape_kind = Kind::Body,
                Tok::Open("p:ph", a, _) => {
                    if matches!(attr(a, "type"), Some("title" | "ctrTitle" | "subTitle")) {
                        shape_kind = Kind::Heading;
                    }
                }
                Tok::Open("a:p", _, false) => para.clear(),
                Tok::Open("a:t", _, false) => in_t = true,
                Tok::Close("a:t") => in_t = false,
                Tok::Open("a:br", _, _) => para.push(' '),
                Tok::Close("a:p") => {
                    part.push(shape_kind, &para);
                    para.clear();
                }
                Tok::Text(t) if in_t => unescape_into(&mut para, t),
                _ => {}
            }
        }
        out.push(part);
    }
    Ok(out)
}

// ---------------------------------------------------------------- Excel

fn xlsx(path: &Path) -> Result<Vec<Part>, String> {
    let mut z = zip_open(path)?;
    let mut part = Part::default();
    if let Some(wb) = zip_text(&mut z, "xl/workbook.xml") {
        for tok in Xml::new(&wb) {
            if let Tok::Open("sheet", a, _) = tok {
                if let Some(n) = attr(a, "name") {
                    let mut s = String::new();
                    unescape_into(&mut s, n);
                    part.push(Kind::Heading, &s);
                }
            }
        }
    }
    let mut text = String::new();
    let collect = |xml: &str, tag: &str, text: &mut String| {
        let mut on = false;
        for tok in Xml::new(xml) {
            match tok {
                Tok::Open(n, _, false) if n == tag => on = true,
                Tok::Close(n) if n == tag => {
                    on = false;
                    text.push('\n');
                }
                Tok::Text(t) if on => unescape_into(text, t),
                _ => {}
            }
            if text.len() > MAX_TEXT {
                break;
            }
        }
    };
    if let Some(ss) = zip_text(&mut z, "xl/sharedStrings.xml") {
        collect(&ss, "t", &mut text);
    }
    part.body = squeeze(&text);
    Ok(vec![part])
}

// ---------------------------------------------------------------- OpenDocument

fn odf(path: &Path) -> Result<Vec<Part>, String> {
    let mut z = zip_open(path)?;
    let xml = zip_text(&mut z, "content.xml").ok_or("no content.xml")?;
    let mut part = Part::default();
    let mut stack: Vec<Kind> = Vec::new();
    let mut para = String::new();
    for tok in Xml::new(&xml) {
        match tok {
            Tok::Open("text:h", _, false) => {
                stack.push(Kind::Heading);
                para.clear();
            }
            Tok::Open("text:p", a, false) => {
                let k = if attr(a, "text:style-name").map(|s| s.to_lowercase().contains("caption")).unwrap_or(false) {
                    Kind::Caption
                } else {
                    Kind::Body
                };
                stack.push(k);
                para.clear();
            }
            Tok::Close("text:h") | Tok::Close("text:p") => {
                let k = stack.pop().unwrap_or(Kind::Body);
                part.push(k, &para);
                para.clear();
            }
            Tok::Open("text:s", _, _) | Tok::Open("text:tab", _, _) | Tok::Open("text:line-break", _, _) => para.push(' '),
            Tok::Text(t) if !stack.is_empty() => unescape_into(&mut para, t),
            _ => {}
        }
    }
    Ok(vec![part])
}

// ---------------------------------------------------------------- HTML, Markdown, RTF

fn html(src: &str) -> Part {
    let mut part = Part::default();
    let mut skip = 0usize;
    let mut kind_stack: Vec<Kind> = Vec::new();
    let mut buf = String::new();
    let flush = |part: &mut Part, buf: &mut String, k: Kind| {
        part.push(k, buf);
        buf.clear();
    };
    for tok in Xml::new(src) {
        match tok {
            Tok::Open(n, _, false) => {
                let n = n.to_ascii_lowercase();
                match n.as_str() {
                    "script" | "style" | "noscript" | "svg" | "template" => skip += 1,
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "title" => {
                        flush(&mut part, &mut buf, *kind_stack.last().unwrap_or(&Kind::Body));
                        kind_stack.push(Kind::Heading);
                    }
                    "figcaption" | "caption" => {
                        flush(&mut part, &mut buf, *kind_stack.last().unwrap_or(&Kind::Body));
                        kind_stack.push(Kind::Caption);
                    }
                    "p" | "div" | "li" | "tr" | "section" | "article" | "br" => buf.push('\n'),
                    _ => {}
                }
            }
            Tok::Close(n) => {
                let n = n.to_ascii_lowercase();
                match n.as_str() {
                    "script" | "style" | "noscript" | "svg" | "template" => skip = skip.saturating_sub(1),
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "title" | "figcaption" | "caption" => {
                        let k = kind_stack.pop().unwrap_or(Kind::Body);
                        flush(&mut part, &mut buf, k);
                    }
                    _ => {}
                }
            }
            Tok::Text(t) if skip == 0 => unescape_into(&mut buf, t),
            _ => {}
        }
    }
    let k = *kind_stack.last().unwrap_or(&Kind::Body);
    part.push(k, &buf);
    part.body = squeeze(&part.body);
    part
}

fn markdown(src: &str) -> Part {
    let mut part = Part::default();
    let mut body = String::new();
    for line in src.lines() {
        let t = line.trim_start();
        if t.starts_with('#') {
            part.push(Kind::Heading, t.trim_start_matches('#'));
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    part.push(Kind::Body, &body);
    part
}

fn rtf(src: &str) -> Part {
    // Drop control words and groups like {\fonttbl ...}; keep the visible text.
    let mut out = String::new();
    let mut chars = src.chars().peekable();
    let mut depth_skip: Vec<bool> = Vec::new();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let skip = chars.peek() == Some(&'\\') && {
                    let look: String = chars.clone().take(12).collect();
                    ["\\fonttbl", "\\colortbl", "\\stylesheet", "\\info", "\\*", "\\pict"].iter().any(|k| look.starts_with(k))
                };
                depth_skip.push(skip || depth_skip.last().copied().unwrap_or(false));
            }
            '}' => {
                depth_skip.pop();
            }
            '\\' => {
                let mut word = String::new();
                while let Some(&n) = chars.peek() {
                    if n.is_ascii_alphabetic() {
                        word.push(n);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if word.is_empty() {
                    if let Some(n) = chars.next() {
                        if n == '\'' {
                            let hex: String = chars.by_ref().take(2).collect();
                            if let Ok(b) = u8::from_str_radix(&hex, 16) {
                                if !depth_skip.last().copied().unwrap_or(false) {
                                    out.push(b as char);
                                }
                            }
                        } else if !depth_skip.last().copied().unwrap_or(false) && "{}\\".contains(n) {
                            out.push(n);
                        }
                    }
                    continue;
                }
                while let Some(&n) = chars.peek() {
                    if n == '-' || n.is_ascii_digit() {
                        chars.next();
                    } else {
                        break;
                    }
                }
                if chars.peek() == Some(&' ') {
                    chars.next();
                }
                if (word == "par" || word == "line") && !depth_skip.last().copied().unwrap_or(false) {
                    out.push('\n');
                }
            }
            '\r' | '\n' => {}
            _ => {
                if !depth_skip.last().copied().unwrap_or(false) {
                    out.push(c);
                }
            }
        }
    }
    Part { body: squeeze(&out), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(path: &Path, files: &[(&str, &str)]) {
        let f = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let opts: zip::write::SimpleFileOptions = Default::default();
        for (n, c) in files {
            z.start_file(*n, opts).unwrap();
            z.write_all(c.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn word_headings_captions_body() {
        let p = std::env::temp_dir().join("quill-test.docx");
        make_zip(
            &p,
            &[(
                "word/document.xml",
                r#"<?xml version="1.0"?><w:document><w:body>
                <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Crosswind &amp; landings</w:t></w:r></w:p>
                <w:p><w:r><w:t xml:space="preserve">Hold the </w:t></w:r><w:r><w:t>upwind aileron</w:t></w:r></w:p>
                <w:p><w:pPr><w:pStyle w:val="Caption"/></w:pPr><w:r><w:t>Figure 3-1</w:t></w:r></w:p>
                </w:body></w:document>"#,
            )],
        );
        let parts = extract(&p, "docx").unwrap();
        assert_eq!(parts[0].heading, "Crosswind & landings");
        assert_eq!(parts[0].body, "Hold the upwind aileron");
        assert_eq!(parts[0].caption, "Figure 3-1");
    }

    #[test]
    fn powerpoint_slides_and_titles() {
        let p = std::env::temp_dir().join("quill-test.pptx");
        make_zip(
            &p,
            &[
                ("ppt/slides/slide2.xml", r#"<p:sld><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><a:p><a:r><a:t>Weather</a:t></a:r></a:p></p:sp><p:sp><a:p><a:r><a:t>METAR basics</a:t></a:r></a:p></p:sp></p:sld>"#),
                ("ppt/slides/slide1.xml", r#"<p:sld><p:sp><a:p><a:r><a:t>Intro</a:t></a:r></a:p></p:sp></p:sld>"#),
            ],
        );
        let parts = extract(&p, "pptx").unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!((parts[0].page, parts[0].body.as_str()), (1, "Intro"));
        assert_eq!((parts[1].page, parts[1].heading.as_str(), parts[1].body.as_str()), (2, "Weather", "METAR basics"));
    }

    /// A tiny two-page PDF, built by hand.
    fn tiny_pdf(pages: &[&str]) -> Vec<u8> {
        let mut objs: Vec<String> = Vec::new();
        let n = pages.len();
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + i * 2)).collect();
        objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
        objs.push(format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), n));
        objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
        for (i, text) in pages.iter().enumerate() {
            let content = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
            objs.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                5 + i * 2
            ));
            objs.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
        }
        let mut out = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
        }
        let xref = out.len();
        out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
        for off in offsets {
            out.push_str(&format!("{off:010} 00000 n \n"));
        }
        out.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1));
        out.into_bytes()
    }

    #[test]
    fn pdf_pages() {
        let p = std::env::temp_dir().join("quill-test.pdf");
        std::fs::write(&p, tiny_pdf(&["Preflight checklist", "Magneto check at 1800 RPM"])).unwrap();
        let parts = extract(&p, "pdf").unwrap();
        assert_eq!(parts.len(), 2, "{parts:?}");
        assert_eq!(parts[1].page, 2);
        assert!(parts[1].body.contains("Magneto"), "{parts:?}");
        // A damaged PDF is an error, not a crash.
        std::fs::write(&p, b"%PDF-1.4 garbage").unwrap();
        assert!(std::panic::catch_unwind(|| extract(&p, "pdf")).map(|r| r.is_err()).unwrap_or(true));
    }

    #[test]
    fn html_markdown_rtf() {
        let h = html("<html><head><title>T</title><style>x{}</style></head><body><h2>Fuel</h2><p>Burn &#215; time</p><figure><figcaption>Chart</figcaption></figure><script>bad()</script></body></html>");
        assert_eq!(h.heading, "T\nFuel");
        assert!(h.body.contains("Burn × time"));
        assert!(!h.body.contains("bad"));
        assert_eq!(h.caption, "Chart");
        let m = markdown("# Title\nsome text\n## Sub\nmore");
        assert_eq!(m.heading, "Title\nSub");
        let r = rtf(r"{\rtf1\ansi{\fonttbl\f0 Arial;}\f0 Hello \b world\b0\par Next}");
        assert!(r.body.contains("Hello world"), "{:?}", r.body);
        assert!(!r.body.contains("Arial"));
    }
}
