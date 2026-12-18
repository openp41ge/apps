//! Turns a document into a PDF, with no other program: pictures, text and Markdown are set here;
//! Word, Excel and PowerPoint files are laid out by engines of our own, measured against Office's own
//! PDFs. PDFs pass straight through. What can't yet be shown as Office would is said in the report,
//! never passed off as faithful. (First written in JavaScript, as SmartDoc's @smartdoc/pdf.)
use std::cell::RefCell;

mod docx;
mod flow;
mod font;
mod fonts;
mod image;
mod js;
mod numfmt;
mod office;
mod pdf;
mod plain;
mod pptx;
mod text;
mod xlsx;
mod xml;
mod zip;

pub use fonts::use_bundled;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Pdf, Jpeg, Png, Text, Markdown, Docx, Xlsx, Pptx }

fn refusal(kind: &str) -> String {
  let older = |what: &str, app: &str, ext: &str| format!("This is an older {what}, which can’t be converted. Open it in {app}, save it as {ext} file, and add that instead.");
  match kind {
    "doc" => older("Word document (.doc)", "Word or Pages", "a .docx"),
    "xls" => older("Excel workbook (.xls)", "Excel or Numbers", "an .xlsx"),
    "ppt" => older("PowerPoint presentation (.ppt)", "PowerPoint or Keynote", "a .pptx"),
    "ole" => "This is an older Office file, which can’t be converted. Open it in its app, save it in the newer format (.docx, .xlsx or .pptx), and add that instead.".into(),
    "odf" => "OpenDocument files (.odt, .ods, .odp) can’t be converted yet.".into(),
    _ => "This kind of file can’t be converted to a PDF.".into(),
  }
}

/// What a file is, from its first bytes (and its name, for text, which has no signature), or why it
/// can't be converted.
pub fn detect(bytes: &[u8], name: &str) -> Result<Kind, String> {
  let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
  let ext = ext.as_str();
  // (Some PDFs have bytes before their header: the reader finds it.)
  if bytes.starts_with(b"%PDF-") || ext == "pdf" { return Ok(Kind::Pdf); }
  if bytes.starts_with(&[0xff, 0xd8]) { return Ok(Kind::Jpeg); }
  if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { return Ok(Kind::Png); }
  if bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) { return Err(refusal(if matches!(ext, "doc" | "xls" | "ppt") { ext } else { "ole" })); }
  if bytes.starts_with(b"PK\x03\x04") {
    let head = &bytes[..bytes.len().min(4096)];
    let has = |what: &[u8]| head.windows(what.len()).any(|w| w == what);
    return match () {
      _ if has(b"word/") => Ok(Kind::Docx),
      _ if has(b"xl/") => Ok(Kind::Xlsx),
      _ if has(b"ppt/") => Ok(Kind::Pptx),
      _ if has(b"mimetypeapplication/vnd.oasis.opendocument") => Err(refusal("odf")),
      _ => match ext { "docx" => Ok(Kind::Docx), "xlsx" => Ok(Kind::Xlsx), "pptx" => Ok(Kind::Pptx), _ => Err(refusal("zip")) },
    };
  }
  if matches!(ext, "md" | "markdown" | "mdown" | "mkd") { return Ok(Kind::Markdown); }
  let head = &bytes[..bytes.len().min(4096)];
  // (A character cut in two at the sample's end isn't a mistake in the text.)
  let text = !head.contains(&0) && std::str::from_utf8(head).map_or_else(|e| e.error_len().is_none(), |_| true);
  if text || matches!(ext, "txt" | "text" | "csv" | "log") { return Ok(Kind::Text); }
  Err(refusal("unknown"))
}

/// What didn't come out as it is: fonts stood in for, characters with no font, what isn't drawn yet.
#[derive(Debug, Default)]
pub struct Report { substituted: RefCell<Vec<(String, String)>>, missing: RefCell<Vec<String>>, notes: RefCell<Vec<String>> }
impl Report {
  fn substitute(&self, font: &str, by: &str) {
    let mut all = self.substituted.borrow_mut();
    match all.iter_mut().find(|(f, _)| f == font) { Some(s) => s.1 = by.into(), None => all.push((font.into(), by.into())) }
  }
  fn add(list: &RefCell<Vec<String>>, text: String) { let mut l = list.borrow_mut(); if !l.contains(&text) { l.push(text); } }
  fn missing(&self, character: &str, font: &str) { Self::add(&self.missing, format!("{font}: {character}")); }
  fn note(&self, text: &str) { Self::add(&self.notes, text.into()); }

  /// The report for the user, a sentence a line; empty when everything shows as it is (a font
  /// replaced by one with the same measurements changes nothing).
  pub fn lines(&self) -> Vec<String> {
    let mut lines = Vec::new();
    let fonts: Vec<String> = self.substituted.borrow().iter().filter(|(f, by)| !fonts::same_measurements(f, by)).map(|(f, by)| format!("{f} is shown in {by}")).collect();
    if !fonts.is_empty() { lines.push(format!("{}, as {} on this Mac, so some lines may break differently.", fonts.join(", "), if fonts.len() == 1 { "it isn’t" } else { "they aren’t" })); }
    if !self.missing.borrow().is_empty() { lines.push("Some characters have no font on this Mac, and show as boxes.".into()); }
    lines.extend(self.notes.borrow().iter().cloned());
    lines
  }
}

pub struct Converted { pub pdf: Vec<u8>, pub kind: Kind, pub pages: Option<usize>, pub report: Vec<String> }

/// A document's PDF. `locale` ("en_GB") is the user's, for paper sizes and Excel's currencies and
/// dates. The error is a sentence for the user.
pub fn convert(bytes: &[u8], name: &str, locale: &str) -> Result<Converted, String> {
  let kind = detect(bytes, name)?;
  let report = Report::default();
  let title = Some(name.rsplit_once('.').map_or(name, |(n, _)| n)).filter(|t| !t.is_empty()).map(String::from);
  let text = || String::from_utf8_lossy(bytes);
  let result = match kind {
    Kind::Pdf => return Ok(Converted { pdf: bytes.to_vec(), kind, pages: None, report: Vec::new() }),
    Kind::Jpeg | Kind::Png => plain::image_to_pdf(bytes),
    Kind::Text => plain::text_to_pdf(&text(), title, locale, &report),
    Kind::Markdown => plain::markdown_to_pdf(&text(), title, locale, &report),
    Kind::Docx => docx::to_pdf(bytes, title, &report),
    Kind::Xlsx => xlsx::to_pdf(bytes, name, title, locale, &report),
    Kind::Pptx => pptx::to_pdf(bytes, title, &report),
  };
  text::forget();
  let (pdf, pages) = result?;
  Ok(Converted { pdf, kind, pages: Some(pages), report: report.lines() })
}
