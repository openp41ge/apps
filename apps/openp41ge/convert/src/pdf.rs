//! Writes a PDF: pages drawn in points from the page's top left (as layout thinks of them), text in
//! embedded font subsets placed glyph by glyph at the positions layout gave (so kerning, justified
//! spaces and letter spacing come out exactly as laid out), with a ToUnicode map so it can be
//! selected, searched and copied; pictures; rectangles, lines and paths; links; and an outline.
use crate::{font::Font, image::{self, Pixels}, js};
use std::{collections::BTreeMap, fmt::Write as _, io::Write as _, sync::Arc, time::{SystemTime, UNIX_EPOCH}};

/// A number as the PDF has it: to a thousandth.
pub fn fmt(n: f64) -> String {
  if !n.is_finite() { return "0".into(); }
  let r = js::round(n * 1000.0) / 1000.0;
  if r == 0.0 { "0".into() } else { r.to_string() }
}
fn all(numbers: &[f64]) -> String { numbers.iter().map(|&n| fmt(n)).collect::<Vec<_>>().join(" ") }

fn utf16_hex(text: &str) -> String { text.encode_utf16().fold(String::new(), |mut s, u| { let _ = write!(s, "{u:04x}"); s }) }
/// UTF-16BE with a byte order mark, as hex: any character, nothing to escape.
fn pdf_string(text: &str) -> String { format!("<feff{}>", utf16_hex(text)) }

/// A link's address: plain ASCII, percent-encoded once however it came, and escaped.
fn address(url: &str) -> String {
  let mut out = String::from("(");
  let bytes = url.as_bytes();
  for (i, &c) in bytes.iter().enumerate() {
    let encoded = c == b'%' && bytes.get(i + 1..i + 3).is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit));
    if matches!(c, b'(' | b')') { out.push('\\'); }
    if encoded || c.is_ascii_alphanumeric() || b";,/?:@&=+$-_.!~*'()#".contains(&c) { out.push(c as char); } else { let _ = write!(out, "%{c:02X}"); }
  }
  out + ")"
}

/// "#rrggbb" as the PDF's three numbers.
fn colour(c: &str) -> String {
  let hex = c.trim_start_matches('#');
  all(&[0, 2, 4].map(|i| hex.get(i..i + 2).and_then(js::parse_hex).map_or(0.0, |v| v as f64 / 255.0)))
}

#[derive(Debug, Clone)]
pub struct Placed { pub gid: u32, pub text: String, pub advance: f64 }
pub struct TextLook<'a> { pub color: &'a str, pub rise: f64, pub scale_x: f64, pub render: u8, pub outline: f64 }
impl Default for TextLook<'_> { fn default() -> Self { TextLook { color: "#000000", rise: 0.0, scale_x: 1.0, render: 0, outline: 0.0 } } }
#[derive(Default, Clone)]
pub struct Paint<'a> { pub fill: Option<&'a str>, pub stroke: Option<&'a str>, pub line_width: Option<f64>, pub dash: Option<Vec<f64>>, pub even_odd: bool }
impl<'a> Paint<'a> {
  pub fn fill(color: &'a str) -> Self { Paint { fill: Some(color), ..Default::default() } }
  pub fn stroke(color: &'a str, width: f64) -> Self { Paint { stroke: Some(color), line_width: Some(width), ..Default::default() } }
  fn start(&self) -> String {
    let mut out = String::from("q");
    if let Some(f) = self.fill { let _ = write!(out, " {} rg", colour(f)); }
    if let Some(s) = self.stroke { let _ = write!(out, " {} RG {} w", colour(s), fmt(self.line_width.unwrap_or(1.0))); }
    out
  }
  fn end(&self) -> &'static str {
    match (self.fill.is_some() && self.stroke.is_some(), self.fill.is_some(), self.even_odd) { (true, _, false) => "B", (true, _, true) => "B*", (_, true, false) => "f", (_, true, true) => "f*", _ => "S" }
  }
}
#[derive(Debug, Clone, Copy)]
pub enum Step { Move(f64, f64), Line(f64, f64), Curve(f64, f64, f64, f64, f64, f64), Close }
#[derive(Debug, Clone, Copy)]
pub struct Rect { pub x: f64, pub top: f64, pub w: f64, pub h: f64 }

struct FontUse { font: Arc<Font>, key: String, r#ref: usize, used: BTreeMap<u32, String> }
#[derive(Default)]
struct Page { width: f64, height: f64, ops: Vec<String>, links: Vec<([f64; 4], String)>, fonts: Vec<usize>, images: Vec<usize> }
struct Mark { text: String, page: usize, top: f64, level: i32 }

#[derive(Default)]
pub struct Pdf {
  pub title: Option<String>,
  pub lang: Option<String>,
  objects: Vec<Option<Vec<u8>>>,
  pages: Vec<Page>,
  fonts: Vec<FontUse>,
  images: Vec<(usize, image::Info)>,
  outline: Vec<Mark>,
}

fn stream(dict: &str, data: &[u8], compress: bool) -> Vec<u8> {
  let packed = compress.then(|| {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(data).and_then(|()| z.finish()).expect("writing to memory")
  });
  let body = packed.as_deref().unwrap_or(data);
  let mut out = format!("<< {dict}{} /Length {} >>\nstream\n", if compress { " /Filter /FlateDecode" } else { "" }, body.len()).into_bytes();
  out.extend_from_slice(body);
  out.extend_from_slice(b"\nendstream");
  out
}

impl Pdf {
  fn reserve(&mut self) -> usize { self.objects.push(None); self.objects.len() }
  fn set(&mut self, n: usize, body: impl Into<Vec<u8>>) { self.objects[n - 1] = Some(body.into()); }
  pub fn page_count(&self) -> usize { self.pages.len() }

  /// A new page, by its number from 0, which everything drawn names.
  pub fn add_page(&mut self, width: f64, height: f64) -> usize {
    self.pages.push(Page { width, height, ..Default::default() });
    self.pages.len() - 1
  }
  /// A picture to draw with `image`, by its number.
  pub fn add_image(&mut self, data: &[u8]) -> Result<usize, String> {
    let info = image::info(data)?;
    let r = self.reserve();
    self.images.push((r, info));
    Ok(self.images.len() - 1)
  }
  pub fn image_size(&self, image: usize) -> (f64, f64) { let i = &self.images[image].1; (i.width as f64, i.height as f64) }
  /// A bookmark in the PDF's outline: a heading's text, its page, and how far down it is.
  pub fn bookmark(&mut self, text: &str, page: usize, top: f64, level: i32) { self.outline.push(Mark { text: text.into(), page, top, level }); }

  /// Raw content, for what nothing below draws.
  pub fn raw(&mut self, p: usize, content: impl Into<String>) { self.pages[p].ops.push(content.into()); }

  /// A run of glyphs on one baseline, each advance in points, as laid out.
  pub fn glyphs(&mut self, p: usize, font: &Arc<Font>, size: f64, x: f64, baseline: f64, glyphs: &[Placed], look: &TextLook) {
    if glyphs.is_empty() { return; }
    let f = self.fonts.iter().position(|f| Arc::ptr_eq(&f.font, font)).unwrap_or_else(|| {
      let r = self.reserve();
      self.fonts.push(FontUse { font: font.clone(), key: format!("F{}", self.fonts.len() + 1), r#ref: r, used: BTreeMap::new() });
      self.fonts.len() - 1
    });
    let entry = &mut self.fonts[f];
    let page = &mut self.pages[p];
    if !page.fonts.contains(&f) { page.fonts.push(f); }
    let mut parts = Vec::new();
    let mut hex = String::new();
    for (i, g) in glyphs.iter().enumerate() {
      entry.used.entry(g.gid).or_insert_with(|| g.text.clone());
      let _ = write!(hex, "{:04x}", g.gid);
      let natural = font.advance(g.gid) / font.units() * size * look.scale_x;
      let adjust = (natural - g.advance) * 1000.0 / (size * look.scale_x);
      if adjust.abs() > 0.01 && i < glyphs.len() - 1 { parts.push(format!("<{hex}> {}", fmt(adjust))); hex.clear(); }
    }
    if !hex.is_empty() { parts.push(format!("<{hex}>")); }
    let fill = colour(look.color);
    let mut op = format!("BT /{} {} Tf ", entry.key, fmt(size));
    if look.scale_x != 1.0 { let _ = write!(op, "{} Tz ", fmt(look.scale_x * 100.0)); }
    if look.rise != 0.0 { let _ = write!(op, "{} Ts ", fmt(look.rise)); }
    if look.render != 0 { let _ = write!(op, "{} Tr {} w {fill} RG ", look.render, fmt(look.outline)); }
    let _ = write!(op, "{fill} rg {} {} Td [{}] TJ ET", fmt(x), fmt(page.height - baseline), parts.join(" "));
    page.ops.push(op);
  }

  pub fn rect(&mut self, p: usize, x: f64, top: f64, w: f64, h: f64, paint: &Paint) {
    let y = self.pages[p].height - (top + h);
    let dash = paint.dash.as_ref().map(|d| format!(" [{}] 0 d", all(d))).unwrap_or_default();
    self.raw(p, format!("{}{dash} {} re {} Q", paint.start(), all(&[x, y, w, h]), paint.end()));
  }
  pub fn line(&mut self, p: usize, x1: f64, top1: f64, x2: f64, top2: f64, color: &str, width: f64, dash: Option<&[f64]>) {
    let height = self.pages[p].height;
    let dash = dash.map(|d| format!("[{}] 0 d ", all(d))).unwrap_or_default();
    self.raw(p, format!("q {} RG {} w 0 J {dash}{} m {} l S Q", colour(color), fmt(width), all(&[x1, height - top1]), all(&[x2, height - top2])));
  }
  pub fn path(&mut self, p: usize, steps: &[Step], paint: &Paint) {
    let h = self.pages[p].height;
    let mut op = paint.start();
    if let (Some(_), Some(d)) = (paint.stroke, &paint.dash) { let _ = write!(op, " [{}] 0 d", all(d)); }
    for step in steps {
      let _ = match *step {
        Step::Move(x, t) => write!(op, " {} m", all(&[x, h - t])),
        Step::Line(x, t) => write!(op, " {} l", all(&[x, h - t])),
        Step::Curve(a, b, c, d, x, t) => write!(op, " {} c", all(&[a, h - b, c, h - d, x, h - t])),
        Step::Close => write!(op, " h"),
      };
    }
    self.raw(p, format!("{op} {} Q", paint.end()));
  }
  /// A picture in a box; `clip` keeps it inside another.
  pub fn image(&mut self, p: usize, image: usize, at: Rect, clip: Option<Rect>) {
    let page = &mut self.pages[p];
    if !page.images.contains(&image) { page.images.push(image); }
    let mut op = String::from("q");
    if let Some(c) = clip { let _ = write!(op, " {} re W n", all(&[c.x, page.height - (c.top + c.h), c.w, c.h])); }
    let _ = write!(op, " {} 0 0 {} {} {} cm /I{} Do Q", fmt(at.w), fmt(at.h), fmt(at.x), fmt(page.height - (at.top + at.h)), image + 1);
    page.ops.push(op);
  }
  /// What's drawn until `unclip` only shows inside the box.
  pub fn clip(&mut self, p: usize, x: f64, top: f64, w: f64, h: f64) {
    let y = self.pages[p].height - (top + h);
    self.raw(p, format!("q {} re W n", all(&[x, y, w, h])));
  }
  pub fn unclip(&mut self, p: usize) { self.raw(p, "Q"); }
  pub fn link(&mut self, p: usize, x: f64, top: f64, w: f64, h: f64, url: &str) {
    let page = &mut self.pages[p];
    page.links.push(([x, page.height - (top + h), x + w, page.height - top], url.into()));
  }

  pub fn finish(mut self) -> Vec<u8> {
    let catalog = self.reserve();
    let pages_ref = self.reserve();
    let pages = std::mem::take(&mut self.pages);
    let page_refs: Vec<usize> = pages.iter().map(|_| self.reserve()).collect();
    for (page, &r) in pages.iter().zip(&page_refs) {
      let content = self.reserve();
      self.set(content, stream("", page.ops.join("\n").as_bytes(), true));
      let fonts: Vec<_> = page.fonts.iter().map(|&f| format!("/{} {} 0 R", self.fonts[f].key, self.fonts[f].r#ref)).collect();
      let images: Vec<_> = page.images.iter().map(|&i| format!("/I{} {} 0 R", i + 1, self.images[i].0)).collect();
      let mut annots = Vec::new();
      for (rect, url) in &page.links {
        let a = self.reserve();
        self.set(a, format!("<< /Type /Annot /Subtype /Link /Rect [{}] /Border [0 0 0] /A << /S /URI /URI {} >> >>", all(rect), address(url)));
        annots.push(format!("{a} 0 R"));
      }
      let annots = if annots.is_empty() { String::new() } else { format!(" /Annots [{}]", annots.join(" ")) };
      self.set(r, format!("<< /Type /Page /Parent {pages_ref} 0 R /MediaBox [0 0 {} {}] /Contents {content} 0 R /Resources << /Font << {} >> /XObject << {} >> >>{annots} >>", fmt(page.width), fmt(page.height), fonts.join(" "), images.join(" ")));
    }
    let kids: Vec<_> = page_refs.iter().map(|r| format!("{r} 0 R")).collect();
    self.set(pages_ref, format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()));

    for (i, entry) in std::mem::take(&mut self.fonts).into_iter().enumerate() { self.write_font(i, entry); }
    for (r, info) in std::mem::take(&mut self.images) { self.write_image(r, info); }
    let outline = self.write_outline(&pages, &page_refs);

    let outline = outline.map(|o| format!(" /Outlines {o} 0 R /PageMode /UseOutlines")).unwrap_or_default();
    let lang = self.lang.as_ref().map(|l| format!(" /Lang {}", pdf_string(l))).unwrap_or_default();
    self.set(catalog, format!("<< /Type /Catalog /Pages {pages_ref} 0 R{outline}{lang} >>"));
    let info = self.reserve();
    let title = self.title.as_ref().map(|t| format!(" /Title {}", pdf_string(t))).unwrap_or_default();
    self.set(info, format!("<< /Producer (openp41ge) /CreationDate ({}){title} >>", stamp()));

    // The file: header, objects, cross-reference table, trailer.
    let mut out = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut xref = format!("xref\n0 {}\n0000000000 65535 f \n", self.objects.len() + 1);
    for (i, body) in self.objects.iter().enumerate() {
      let _ = write!(xref, "{:010} 00000 n \n", out.len());
      out.extend(format!("{} 0 obj\n", i + 1).bytes());
      out.extend_from_slice(body.as_deref().unwrap_or(b"null"));
      out.extend_from_slice(b"\nendobj\n");
    }
    let start = out.len();
    out.extend(format!("{xref}trailer\n<< /Size {} /Root {catalog} 0 R /Info {info} 0 R >>\nstartxref\n{start}\n%%EOF\n", self.objects.len() + 1).bytes());
    out
  }

  /// A Type 0 font over a CID font, glyph ids straight through (Identity-H).
  fn write_font(&mut self, i: usize, entry: FontUse) {
    let font = &entry.font;
    let name: String = font.postscript.as_deref().or(font.family.as_deref()).unwrap_or("Font").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    let base = format!("{}+{name}", subset_tag(i));
    let k = 1000.0 / font.units();
    let widths: Vec<_> = entry.used.keys().map(|&g| format!("{g} [{}]", fmt(font.advance(g) * k))).collect();
    let file = self.reserve();
    if font.cff {
      // The font file whole (an OpenType font with CFF outlines).
      let data = if font.base != 0 { stream("/Subtype /OpenType", &font.extracted(), true) } else { stream("/Subtype /OpenType", &font.data, true) };
      self.set(file, data);
    } else {
      let subset = font.subset(entry.used.keys().copied());
      let data = subset.as_deref().unwrap_or(&font.data);
      self.set(file, stream(&format!("/Length1 {}", data.len()), data, true));
    }
    let descriptor = self.reserve();
    let flags = 32 | if font.fixed_pitch { 1 } else { 0 } | if font.italic { 64 } else { 0 };
    self.set(descriptor, format!("<< /Type /FontDescriptor /FontName /{base} /Flags {flags} /FontBBox [{}] /ItalicAngle {} /Ascent {} /Descent {} /CapHeight {} /StemV {} /{} {file} 0 R >>",
      all(&font.bbox.map(|v| v * k)), fmt(font.italic_angle), fmt(font.metrics.ascent * k), fmt(-font.metrics.descent * k), fmt(font.cap_height * k), if font.bold { 120 } else { 80 }, if font.cff { "FontFile3" } else { "FontFile2" }));
    let cid = self.reserve();
    self.set(cid, format!("<< /Type /Font /Subtype /{} /BaseFont /{base} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} 0 R /W [{}]{} >>",
      if font.cff { "CIDFontType0" } else { "CIDFontType2" }, widths.join(" "), if font.cff { "" } else { " /CIDToGIDMap /Identity" }));
    let unicode = self.reserve();
    self.set(unicode, stream("", to_unicode(&entry.used).as_bytes(), true));
    self.set(entry.r#ref, format!("<< /Type /Font /Subtype /Type0 /BaseFont /{base} /Encoding /Identity-H /DescendantFonts [{cid} 0 R] /ToUnicode {unicode} 0 R >>"));
  }

  fn write_image(&mut self, r: usize, info: image::Info) {
    let size = format!("/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace", info.width, info.height);
    let body = match info.pixels {
      Pixels::Jpeg { components, adobe, data } => {
        let space = match components { 1 => "/DeviceGray", 4 => "/DeviceCMYK", _ => "/DeviceRGB" };
        let decode = if components == 4 && adobe { " /Decode [1 0 1 0 1 0 1 0]" } else { "" };
        stream(&format!("{size} {space} /BitsPerComponent 8 /Filter /DCTDecode{decode}"), &data, false)
      }
      Pixels::Raw { colors, pixels, alpha } => {
        let mask = alpha.map(|a| {
          let m = self.reserve();
          self.set(m, stream(&format!("{size} /DeviceGray /BitsPerComponent 8"), &a, true));
          format!(" /SMask {m} 0 R")
        }).unwrap_or_default();
        stream(&format!("{size} {} /BitsPerComponent 8{mask}", if colors == 1 { "/DeviceGray" } else { "/DeviceRGB" }), &pixels, true)
      }
    };
    self.set(r, body);
  }

  /// The outline, nested by level.
  fn write_outline(&mut self, pages: &[Page], page_refs: &[usize]) -> Option<usize> {
    let outline = std::mem::take(&mut self.outline);
    if outline.is_empty() { return None; }
    let root = self.reserve();
    let refs: Vec<usize> = outline.iter().map(|_| self.reserve()).collect();
    let parents: Vec<Option<usize>> = (0..outline.len()).map(|i| (0..i).rev().find(|&j| outline[j].level < outline[i].level)).collect();
    let kids_of = |p: Option<usize>| (0..outline.len()).filter(|&i| parents[i] == p).collect::<Vec<_>>();
    fn count(p: Option<usize>, parents: &[Option<usize>]) -> usize { (0..parents.len()).filter(|&i| parents[i] == p).map(|i| 1 + count(Some(i), parents)).sum() }
    for (i, mark) in outline.iter().enumerate() {
      let siblings = kids_of(parents[i]);
      let at = siblings.iter().position(|&s| s == i).unwrap_or(0);
      let kids = kids_of(Some(i));
      let mut body = format!("<< /Title {} /Parent {} 0 R", pdf_string(&mark.text), parents[i].map_or(root, |p| refs[p]));
      if at > 0 { let _ = write!(body, " /Prev {} 0 R", refs[siblings[at - 1]]); }
      if at + 1 < siblings.len() { let _ = write!(body, " /Next {} 0 R", refs[siblings[at + 1]]); }
      if let (Some(&first), Some(&last)) = (kids.first(), kids.last()) { let _ = write!(body, " /First {} 0 R /Last {} 0 R /Count {}", refs[first], refs[last], count(Some(i), &parents)); }
      let _ = write!(body, " /Dest [{} 0 R /XYZ 0 {} 0] >>", page_refs[mark.page], fmt(pages[mark.page].height - mark.top));
      self.set(refs[i], body);
    }
    let top = kids_of(None);
    self.set(root, format!("<< /Type /Outlines /First {} 0 R /Last {} 0 R /Count {} >>", refs[top[0]], refs[top[top.len() - 1]], count(None, &parents)));
    Some(root)
  }
}

/// Now, as a PDF's date.
fn stamp() -> String {
  let s = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
  let (y, m, d) = js::civil((s / 86400) as i64);
  let t = s % 86400;
  format!("D:{y:04}{m:02}{d:02}{:02}{:02}{:02}Z", t / 3600, t / 60 % 60, t % 60)
}

/// Six capital letters naming a subset, different for each font in the file.
fn subset_tag(n: usize) -> String {
  let mut v = n + 1;
  let mut tag = [b'A'; 6];
  for c in tag.iter_mut().rev() { *c = b'A' + (v % 26) as u8; v /= 26; }
  tag.iter().map(|&c| c as char).collect()
}

/// Glyph ids back to the characters they show, so the PDF's text can be selected and searched.
fn to_unicode(used: &BTreeMap<u32, String>) -> String {
  let entries: Vec<_> = used.iter().filter(|(_, t)| !t.is_empty()).collect();
  let mut lines = Vec::new();
  for chunk in entries.chunks(100) {
    lines.push(format!("{} beginbfchar", chunk.len()));
    lines.extend(chunk.iter().map(|(gid, text)| format!("<{gid:04x}> <{}>", utf16_hex(text))));
    lines.push("endbfchar".into());
  }
  format!("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <ffff>\nendcodespacerange\n{}\nendcmap\nCMapName currentdict /CMap defineresource pop\nend\nend", lines.join("\n"))
}
