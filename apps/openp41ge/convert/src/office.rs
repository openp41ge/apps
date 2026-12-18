//! What Word, Excel and PowerPoint files share: a zip of XML parts tied together by relationships,
//! and a theme (its fonts and colours).
use crate::{js, xml::{self, attr, child, children, Element}, zip::Zip};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Debug, Clone)]
pub struct Rel { pub target: String, pub kind: String, pub external: bool }
pub type Rels = HashMap<String, Rel>;

pub struct Package { pub zip: Zip, cache: RefCell<HashMap<String, Option<Rc<Element>>>> }

impl Package {
  pub fn open(bytes: &[u8]) -> Result<Package, String> { Ok(Package { zip: Zip::read_from(bytes)?, cache: RefCell::default() }) }

  /// A part, parsed; None if the file has no such part.
  pub fn part(&self, name: &str) -> Result<Option<Rc<Element>>, String> {
    if let Some(part) = self.cache.borrow().get(name) { return Ok(part.clone()); }
    let part = self.zip.read(name)?.and_then(|b| xml::parse(&b)).map(Rc::new);
    self.cache.borrow_mut().insert(name.into(), part.clone());
    Ok(part)
  }

  /// A part's relationships by id, targets resolved to part names.
  pub fn rels(&self, name: &str) -> Result<Rels, String> {
    let (dir, file) = name.split_at(name.rfind('/').map_or(0, |i| i + 1));
    let part = self.part(&format!("{dir}_rels/{file}.rels"))?;
    Ok(children(part.as_deref(), "Relationship").into_iter().filter_map(|r| {
      let external = r.attr("TargetMode") == Some("External");
      let target = r.attr("Target").unwrap_or_default();
      let kind = r.attr("Type").and_then(|t| t.rsplit('/').next()).unwrap_or_default().into();
      Some((r.attr("Id")?.to_string(), Rel { target: if external { target.into() } else { resolve(dir, target) }, kind, external }))
    }).collect())
  }

  /// The main part, as the package's own relationships name it.
  pub fn main(&self, fallback: &str) -> Result<String, String> {
    let part = self.part("_rels/.rels")?;
    Ok(children(part.as_deref(), "Relationship").into_iter()
      .find(|r| r.attr("Type").is_some_and(|t| t.ends_with("/officeDocument")))
      .and_then(|r| r.attr("Target")).map(|t| t.strip_prefix('/').unwrap_or(t).to_string()).unwrap_or(fallback.into()))
  }
}

pub fn resolve(dir: &str, target: &str) -> String {
  if let Some(absolute) = target.strip_prefix('/') { return absolute.into(); }
  let mut out: Vec<&str> = Vec::new();
  let whole = format!("{dir}{target}");
  for p in whole.split('/') {
    if p == ".." { out.pop(); } else if p != "." { out.push(p); }
  }
  out.join("/")
}

/// A theme's fonts and colours, by DrawingML's names (dk1, lt1, accent1 …) and Word's.
#[derive(Debug, Clone)]
pub struct Theme { pub major: String, pub minor: String, pub colors: HashMap<String, String> }

pub fn read_theme(theme: Option<&Element>) -> Theme {
  let mut out = Theme { major: "Calibri Light".into(), minor: "Calibri".into(), colors: HashMap::new() };
  let elements = child(theme, "a:themeElements");
  let fonts = child(elements, "a:fontScheme");
  let face = |which| attr(child(child(fonts, which), "a:latin"), "typeface").filter(|f| !f.is_empty());
  if let Some(major) = face("a:majorFont") { out.major = major.into(); }
  if let Some(minor) = face("a:minorFont") { out.minor = minor.into(); }
  for c in xml::elements(child(elements, "a:clrScheme")) {
    if let Some(value) = attr(child(Some(c), "a:srgbClr"), "val").or_else(|| attr(child(Some(c), "a:sysClr"), "lastClr")) {
      out.colors.insert(c.name.replace("a:", ""), format!("#{value}"));
    }
  }
  for (name, from) in [("text1", "dk1"), ("background1", "lt1"), ("text2", "dk2"), ("background2", "lt2"), ("dark1", "dk1"), ("light1", "lt1"), ("dark2", "dk2"), ("light2", "lt2")] {
    if let Some(value) = out.colors.get(from).cloned() { out.colors.insert(name.into(), value); }
  }
  out
}

/// "#rrggbb" as its three channels, 0–255.
pub fn rgb(hex: &str) -> [f64; 3] {
  [1, 3, 5].map(|i| hex.get(i..i + 2).and_then(js::parse_hex).map_or(0.0, |v| v as f64))
}
pub fn hex([r, g, b]: [f64; 3]) -> String {
  let c = |v: f64| js::round(v).clamp(0.0, 255.0) as u8;
  format!("#{:02x}{:02x}{:02x}", c(r), c(g), c(b))
}

/// A theme colour with Word's tint or shade (each 0–255, as hex).
pub fn theme_color(theme: &Theme, name: &str, tint: Option<&str>, shade: Option<&str>) -> Option<String> {
  let mut c = rgb(theme.colors.get(name)?);
  if let Some(t) = tint.and_then(js::parse_hex) { let t = t as f64 / 255.0; c = c.map(|v| v * t + 255.0 * (1.0 - t)); }
  if let Some(s) = shade.and_then(js::parse_hex) { let s = s as f64 / 255.0; c = c.map(|v| v * s); }
  Some(hex(c))
}

/// Excel's theme colour numbers (light before dark, unlike the scheme's order).
pub const EXCEL_THEME: [&str; 12] = ["lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];

/// A colour lightened (tint > 0) or darkened (tint < 0) as Excel does it: in HSL, on its luminance.
pub fn excel_tint(color: &str, tint: f64) -> String {
  if tint == 0.0 { return color.into(); }
  let [r, g, b] = rgb(color).map(|v| v / 255.0);
  let (max, min) = (r.max(g).max(b), r.min(g).min(b));
  let (mut h, mut s, mut l) = (0.0, 0.0, (max + min) / 2.0);
  if max != min {
    let d = max - min;
    s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    h = if max == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    h /= 6.0;
  }
  l = if tint < 0.0 { l * (1.0 + tint) } else { l * (1.0 - tint) + tint };
  let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
  let p = 2.0 * l - q;
  let channel = |mut t: f64| {
    if t < 0.0 { t += 1.0; }
    if t > 1.0 { t -= 1.0; }
    if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t } else if t < 0.5 { q } else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 } else { p }
  };
  if s == 0.0 { hex([l * 255.0; 3]) } else { hex([channel(h + 1.0 / 3.0) * 255.0, channel(h) * 255.0, channel(h - 1.0 / 3.0) * 255.0]) }
}
