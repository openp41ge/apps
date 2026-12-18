//! Text, ready to lay out: a run's characters as glyphs in its font (falling back to another font
//! for characters it has no glyph for, as Word and LibreOffice do), each with its advance in points,
//! the run's letter spacing, pair kerning and horizontal scale applied, and where a line may break
//! after it. Breaks follow the rules Word and LibreOffice share for the scripts this handles: after
//! spaces and hyphens and dashes, at a soft hyphen (which then shows), between ideographs, never at
//! a no-break space or hyphen.
use crate::{flow::{BreakKind, Picture, Stop, Style}, font::{Font, Metrics}, fonts::{self, Found}, Report};
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

/// How a run is set, worked out from its `Style`.
#[derive(Debug, Clone, PartialEq)]
pub struct Look { pub family: String, pub bold: bool, pub italic: bool, pub size: f64, pub spacing: f64, pub kern: bool, pub scale: f64, pub caps: bool, pub small_caps: bool }
impl Default for Look {
  fn default() -> Self { Look { family: "Calibri".into(), bold: false, italic: false, size: 11.0, spacing: 0.0, kern: false, scale: 1.0, caps: false, small_caps: false } }
}

/// What a line holds: a glyph, or a tab, a break or a picture.
#[derive(Clone, Default)]
pub struct Item {
  pub text: String,
  pub cp: u32,
  pub gid: u32,
  pub font: Option<Arc<Font>>,
  /// The measurements its line stands by, where they aren't its font's own.
  pub metrics: Option<Metrics>,
  pub size: f64,
  pub advance: f64,
  pub space: bool,
  pub break_after: Option<bool>,
  pub soft_hyphen: bool,
  pub show_hyphen: bool,
  pub hyphen_width: f64,
  pub zero_width: bool,
  pub synthetic_bold: bool,
  pub style: Option<Rc<Style>>,
  pub footnote: Option<String>,
  pub tab: bool,
  pub stop: Option<Stop>,
  pub hard_break: Option<BreakKind>,
  pub picture: Option<Rc<Picture>>,
}

type Faces = HashMap<(String, bool, bool), Option<Found>>;
thread_local! { static FACES: RefCell<Faces> = RefCell::default(); }
/// Lets the fonts found for a conversion go.
pub fn forget() { FACES.with_borrow_mut(HashMap::clear); fonts::forget(); }

pub fn font_for(look: &Look) -> Option<Found> {
  let key = (look.family.clone(), look.bold, look.italic);
  if let Some(found) = FACES.with_borrow(|f| f.get(&key).cloned()) { return found; }
  let found = fonts::find(&look.family, look.bold, look.italic).or_else(|| fonts::find("Liberation Sans", look.bold, look.italic));
  FACES.with_borrow_mut(|f| f.insert(key, found.clone()));
  found
}

pub fn is_space(c: u32) -> bool { matches!(c, 0x20 | 0x3000 | 0x2002..=0x2006 | 0x2008..=0x200a) }
fn no_break(c: u32) -> bool { matches!(c, 0xa0 | 0x202f | 0x2007 | 0x2011 | 0xfeff | 0x2060) }
fn hyphen(c: u32) -> bool { matches!(c, 0x2d | 0x2010 | 0x2012..=0x2014 | 0x2e3a | 0x2e3b) }
fn among(list: &str, c: u32) -> bool { char::from_u32(c).is_some_and(|c| list.contains(c)) }
/// Characters no line may start with (closing punctuation and the like).
fn no_start(c: u32) -> bool { among(")]}»›’”,.:;!?%‰、。，．：；！？）］｝〉》」』】〕〗〙〛ヽヾーァィゥェォッャュョヮヵヶぁぃぅぇぉっゃゅょゎゕゖㇰㇱㇲㇳㇴㇵㇶㇷㇸㇹㇺㇻㇼㇽㇾㇿ々〻", c) }
/// Characters no line may end with.
fn no_end(c: u32) -> bool { among("([{«‹‘“（［｛〈《「『【〔〖〘〚", c) }
fn ideograph(c: u32) -> bool { matches!(c, 0x2e80..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff | 0xff00..=0xffef | 0x20000..=0x2fa1f) }
fn letter_or_digit(c: u32) -> bool { char::from_u32(c).is_some_and(char::is_alphanumeric) }

/// The text a symbol font's character stands for, for copying and searching (the PDF's ToUnicode),
/// as Word gives it: Word's symbol codes (U+F020–U+F0FF) in Symbol as what Symbol draws there (its
/// own encoding: Greek, maths, the bullet), in any other symbol font (Wingdings) as the Latin-1
/// character of that code.
fn symbol_text(family: &str, code: u32) -> char {
  let latin = char::from_u32(code).unwrap_or(' ');
  if !family.eq_ignore_ascii_case("symbol") { return latin; }
  const GREEK: [char; 26] = ['Α', 'Β', 'Χ', 'Δ', 'Ε', 'Φ', 'Γ', 'Η', 'Ι', 'ϑ', 'Κ', 'Λ', 'Μ', 'Ν', 'Ο', 'Π', 'Θ', 'Ρ', 'Σ', 'Τ', 'Υ', 'ς', 'Ω', 'Ξ', 'Ψ', 'Ζ'];
  match code {
    0x22 => '∀', 0x24 => '∃', 0x27 => '∋', 0x2a => '∗', 0x2d => '−', 0x40 => '≅', 0x5c => '∴', 0x5e => '⊥', 0x60 => '‾', 0x7e => '∼',
    0xa1 => 'ϒ', 0xa2 => '′', 0xa3 => '≤', 0xa4 => '⁄', 0xa5 => '∞', 0xa6 => 'ƒ', 0xa7 => '♣', 0xa8 => '♦', 0xa9 => '♥', 0xaa => '♠',
    0xab => '↔', 0xac => '←', 0xad => '↑', 0xae => '→', 0xaf => '↓', 0xb0 => '°', 0xb1 => '±', 0xb2 => '″', 0xb3 => '≥', 0xb4 => '×',
    0xb5 => '∝', 0xb6 => '∂', 0xb7 => '•', 0xb8 => '÷', 0xb9 => '≠', 0xba => '≡', 0xbb => '≈', 0xbc => '…', 0xbf => '↵', 0xc0 => 'ℵ',
    0xc4 => '⊗', 0xc5 => '⊕', 0xc6 => '∅', 0xc7 => '∩', 0xc8 => '∪', 0xc9 => '⊃', 0xca => '⊇', 0xcb => '⊄', 0xcc => '⊂', 0xcd => '⊆',
    0xce => '∈', 0xcf => '∉', 0xd0 => '∠', 0xd1 => '∇', 0xd2 => '®', 0xd3 => '©', 0xd4 => '™', 0xd5 => '∏', 0xd6 => '√', 0xd7 => '⋅',
    0xd8 => '¬', 0xd9 => '∧', 0xda => '∨', 0xdb => '⇔', 0xdc => '⇐', 0xdd => '⇑', 0xde => '⇒', 0xdf => '⇓', 0xe0 => '◊', 0xe1 => '〈',
    0xe5 => '∑', 0xf1 => '〉', 0xf2 => '∫',
    0x41..=0x5a => GREEK[code as usize - 0x41],
    0x6a => 'φ', 0x76 => 'ϖ',
    0x61..=0x7a => GREEK[code as usize - 0x61].to_lowercase().next().unwrap_or(latin),
    _ => latin,
  }
}

/// What a symbol font's character looks like, where no font here has Word's code for it (Office's
/// Symbol isn't on a Mac without Office): Symbol's as its own meaning, Wingdings' commonest bullets
/// as their Unicode look-alikes.
fn symbol_look(family: &str, code: u32) -> Option<char> {
  match family.to_lowercase().as_str() {
    "symbol" => Some(symbol_text(family, code)),
    "wingdings" => Some(match code { 0x6c => '●', 0x6e => '■', 0x6f => '□', 0x71 => '❑', 0x75 => '◆', 0x76 => '❖', 0xa7 => '▪', 0xa8 => '◻', 0xd8 => '➢', 0xfb => '✗', 0xfc => '✓', 0xfe => '☑', _ => return None }),
    _ => None,
  }
}
/// The room Office's symbol fonts give a line, so it stands as tall as Word makes it.
fn office_metrics(family: &str) -> Option<Metrics> {
  let (ascent, descent) = match family.to_lowercase().as_str() { "symbol" => (2059.0, 450.0), "wingdings" => (1841.0, 432.0), _ => return None };
  Some(Metrics { units_per_em: 2048.0, ascent, descent, typo: None })
}

/// The run's glyphs; what no font on the Mac has a glyph for shows as the font's empty box, and is
/// in the report.
pub fn shape(text: &str, look: &Look, report: Option<&Report>) -> Vec<Item> {
  let Some(found) = font_for(look) else { return Vec::new() };
  if let (false, Some(report)) = (found.exact, report) { report.substitute(&look.family, &found.name); }
  let Look { size, scale, .. } = *look;
  let mut out: Vec<Item> = Vec::with_capacity(text.len());
  for c in text.chars() {
    let mut cp = c as u32;
    let mut shown = c.to_string();
    let mut glyph_size = size;
    if look.caps || look.small_caps {
      let up = shown.to_uppercase();
      // Small caps: lower-case letters as capitals at a smaller size (Word: 0.8 of the size).
      if look.small_caps && up != shown { glyph_size = size * 0.8; }
      shown = up;
      cp = shown.chars().next().map_or(cp, |c| c as u32);
    }
    let base = Item { cp, size, font: Some(found.font.clone()), ..Default::default() };
    if cp == 0xad {
      // A soft hyphen: nothing, unless the line breaks there.
      let gid = found.font.glyph(0x2d);
      out.push(Item { gid, size: glyph_size, hyphen_width: found.font.advance(gid) / found.font.units() * glyph_size * scale, soft_hyphen: true, break_after: Some(true), ..base });
      continue;
    }
    if cp == 0x200b { out.push(Item { break_after: Some(true), zero_width: true, ..base }); continue; }
    let mut face = found.clone();
    let mut drawn = cp; // the character drawn (a look-alike for a symbol code no font here has)
    let mut metrics = None;
    let symbol = (0xf020..=0xf0ff).contains(&cp);
    if !face.font.has(cp) && cp > 0x20 {
      let missing = || if let Some(r) = report { r.missing(&shown, &look.family) };
      if let Some(other) = fonts::same_family_with(&look.family, cp, look.bold, look.italic).or_else(|| fonts::fallback(cp, look.bold, look.italic)) { face = other; }
      else if let Some(alike) = symbol.then(|| symbol_look(&look.family, cp - 0xf000)).flatten() {
        drawn = alike as u32;
        match if face.font.has(drawn) { Some(found.clone()) } else { fonts::fallback(drawn, look.bold, look.italic) } {
          Some(other) => { face = other; metrics = office_metrics(&look.family); }
          None => missing(),
        }
      } else { missing(); }
    }
    let gid = face.font.glyph(drawn);
    let advance = face.font.advance(gid) / face.font.units() * glyph_size * scale + look.spacing;
    let text = if symbol { symbol_text(&look.family, cp - 0xf000).to_string() } else { shown };
    out.push(Item { text, gid, metrics, size: glyph_size, advance, space: is_space(cp), synthetic_bold: face.synthetic_bold, font: Some(face.font), ..base });
  }
  // Pair kerning, within the run, between glyphs of the same font and size.
  if look.kern {
    for i in 1..out.len() {
      let (a, b) = out.split_at_mut(i);
      let (a, b) = (&mut a[i - 1], &b[0]);
      let (Some(fa), Some(fb)) = (&a.font, &b.font) else { continue };
      if !Arc::ptr_eq(fa, fb) || a.size != b.size || a.gid == 0 || b.gid == 0 { continue; }
      a.advance += fa.kern(a.gid, b.gid) / fa.units() * a.size * scale;
    }
  }
  // Where a line may break after each, within the run (`join` decides between runs).
  for i in 0..out.len() {
    if out[i].break_after == Some(true) { continue; }
    out[i].break_after = Some(break_between(out[i].cp, out.get(i + 1).map(|n| n.cp), i.checked_sub(1).map(|p| out[p].cp)));
  }
  out
}

/// Whether a line may break between characters `a` and `b` (`before` is the one before `a`).
pub fn break_between(a: u32, b: Option<u32>, before: Option<u32>) -> bool {
  let Some(b) = b else { return false }; // decided with the next run
  if no_break(a) || no_break(b) || is_space(b) || no_start(b) || no_end(a) { return false; } // spaces stay with what's before them
  if is_space(a) { return true; }
  if hyphen(a) { return matches!(a, 0x2013 | 0x2014) || before.is_some_and(letter_or_digit) && letter_or_digit(b); }
  ideograph(a) || ideograph(b)
}

/// Joins runs' glyphs: the last glyph of one run gets its break decided by the first of the next.
pub fn join(runs: Vec<Vec<Item>>) -> Vec<Item> {
  let mut all: Vec<Item> = Vec::new();
  for run in runs {
    let Some(next) = run.first().map(|g| g.cp) else { continue };
    let before = all.len().checked_sub(2).map(|i| all[i].cp);
    if let Some(last) = all.last_mut() {
      if last.break_after == Some(false) && !last.soft_hyphen && !last.zero_width { last.break_after = Some(break_between(last.cp, Some(next), before)); }
    }
    all.extend(run);
  }
  all
}

/// The vertical metrics of a font at a size, in points, as Word lays a line out: the font's Windows
/// ascent and descent (Office's "single" line is their sum), or its typographic ones if the font
/// asks for them.
pub struct LineMetrics { pub ascent: f64, pub descent: f64 }
pub fn line_metrics(m: &Metrics, size: f64) -> LineMetrics {
  let k = size / m.units_per_em;
  match m.typo {
    Some((ascent, descent, _)) => LineMetrics { ascent: ascent * k, descent: -descent * k },
    None => LineMetrics { ascent: m.ascent * k, descent: m.descent * k },
  }
}
