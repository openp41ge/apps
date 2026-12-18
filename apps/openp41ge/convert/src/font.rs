//! TrueType and OpenType fonts (.ttf, .otf, and .ttc collections): what laying text out and
//! embedding it in a PDF needs. Glyphs for characters (cmap), their advances (hmtx), pair kerning
//! (the kern table, and GPOS pair adjustments, which most modern fonts use instead), the vertical
//! metrics, names and style, and a subset of a TrueType-outline font holding only the glyphs used.
//! Fonts with CFF outlines are embedded whole.
use crate::js;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub fn u16be(b: &[u8], at: usize) -> Option<u16> { Some(u16::from_be_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?)) }
pub fn u32be(b: &[u8], at: usize) -> Option<u32> { Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?)) }
fn i16be(b: &[u8], at: usize) -> Option<i16> { u16be(b, at).map(|v| v as i16) }
pub fn utf16be(b: &[u8]) -> String { char::decode_utf16(b.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]))).map(|c| c.unwrap_or('\u{fffd}')).collect() }

/// The measurements a line's height is worked out from, in font units.
#[derive(Debug, Clone, Default)]
pub struct Metrics {
  pub units_per_em: f64,
  /// As Windows lays lines out (win ascent and descent), which Word follows.
  pub ascent: f64,
  pub descent: f64,
  /// The typographic ascent, descent and gap, for a font that asks for them (USE_TYPO_METRICS).
  pub typo: Option<(f64, f64, f64)>,
}

pub struct Font {
  pub data: Vec<u8>,
  /// Where this font's header is (not 0 in a collection).
  pub base: usize,
  pub tables: Vec<(String, usize, usize)>,
  pub metrics: Metrics,
  pub bbox: [f64; 4],
  pub family: Option<String>,
  pub postscript: Option<String>,
  pub bold: bool,
  pub italic: bool,
  pub italic_angle: f64,
  pub fixed_pitch: bool,
  pub cff: bool,
  pub cap_height: f64,
  num_glyphs: usize,
  long_loca: bool,
  advances: Vec<u16>,
  cmap: HashMap<u32, u32>,
  kerning: HashMap<u32, i16>,
}

impl Font {
  pub fn units(&self) -> f64 { self.metrics.units_per_em }
  pub fn glyph(&self, code_point: u32) -> u32 { self.cmap.get(&code_point).copied().unwrap_or(0) }
  pub fn has(&self, code_point: u32) -> bool { self.cmap.contains_key(&code_point) }
  pub fn advance(&self, gid: u32) -> f64 { self.advances.get(gid as usize).copied().unwrap_or(0) as f64 }
  pub fn kern(&self, left: u32, right: u32) -> f64 { self.kerning.get(&(left << 16 | right & 0xffff)).copied().unwrap_or(0) as f64 }
  fn table(&self, tag: &str) -> Option<(usize, usize)> { find(&self.tables, tag) }

  pub fn parse(data: Vec<u8>, index: usize) -> Option<Font> {
    let b = &data[..];
    let base = if b.starts_with(b"ttcf") {
      if index >= u32be(b, 8)? as usize { return None; }
      u32be(b, 12 + 4 * index)? as usize
    } else { 0 };
    let mut tables = Vec::new();
    for i in 0..u16be(b, base + 4)? as usize {
      let at = base + 12 + 16 * i;
      tables.push((b.get(at..at + 4)?.iter().map(|&c| c as char).collect(), u32be(b, at + 8)? as usize, u32be(b, at + 12)? as usize));
    }
    let at = |tag| find(&tables, tag).map(|t| t.0);
    let i = |o: usize| i16be(b, o).map(f64::from);
    let head = at("head")?;
    let units_per_em = u16be(b, head + 18)? as f64;
    let mac_style = u16be(b, head + 44)?;
    let hhea = at("hhea")?;
    let metrics_count = u16be(b, hhea + 34)? as usize;
    let num_glyphs = u16be(b, at("maxp")? + 4)? as usize;

    // Advances: the last one repeats for glyphs past the count.
    let hmtx = at("hmtx")?;
    let mut last = 0;
    let advances = (0..num_glyphs).map(|g| { if g < metrics_count { last = u16be(b, hmtx + 4 * g).unwrap_or(last); } last }).collect();

    let hhea_metrics = (i(hhea + 4)?, i(hhea + 6)?, i(hhea + 8)?);
    let mut metrics = Metrics { units_per_em, ascent: hhea_metrics.0, descent: -hhea_metrics.1, typo: None };
    let (mut weight, mut selection, mut cap_height) = (400, 0, None);
    if let Some((o, length)) = find(&tables, "OS/2") {
      weight = u16be(b, o + 4)?;
      selection = u16be(b, o + 62)?;
      metrics.ascent = u16be(b, o + 74)? as f64;
      metrics.descent = u16be(b, o + 76)? as f64;
      if selection & 0x80 != 0 { metrics.typo = Some((i(o + 68)?, i(o + 70)?, i(o + 72)?)); }
      if u16be(b, o)? >= 2 && length >= 90 { cap_height = i(o + 88); }
    }
    let post = at("post");
    let italic_angle = post.and_then(|p| u32be(b, p + 4)).map_or(0.0, |v| v as i32 as f64 / 65536.0);
    let fixed_pitch = post.and_then(|p| u32be(b, p + 12)).is_some_and(|v| v != 0);

    let names = at("name").map(|n| read_names(b, n)).unwrap_or_default();
    let named = |id: u16| names.get(&id).map(|(_, v)| v.clone());
    // A subset made for a PDF has no character map: its glyphs are reached by number.
    let mut cmap = HashMap::new();
    if let Some(c) = at("cmap") { read_cmap(b, c, &mut cmap)?; }
    let mut kerning = HashMap::new();
    if let Some(k) = at("kern") { read_kern(b, k, &mut kerning); }
    // A table that can't be read gives no more kerning, rather than no font.
    if let Some(g) = at("GPOS") { read_gpos(b, g, &mut kerning); }

    Some(Font {
      bbox: [i(head + 36)?, i(head + 38)?, i(head + 40)?, i(head + 42)?],
      family: named(16).or(named(1)),
      postscript: named(6),
      bold: weight >= 600 || mac_style & 1 != 0,
      italic: mac_style & 2 != 0 || selection & 1 != 0 || italic_angle != 0.0,
      italic_angle, fixed_pitch,
      cff: at("CFF ").is_some() || at("CFF2").is_some(),
      cap_height: cap_height.unwrap_or(js::round(units_per_em * 0.7)),
      long_loca: i16be(b, head + 50)? != 0,
      base, metrics, num_glyphs, advances, cmap, kerning,
      tables,
      data,
    })
  }

  /// A TrueType-outline font holding only the glyphs in `used` (and glyph 0, and the parts of any
  /// composite glyph), the rest left empty so every glyph keeps its number (the PDF maps characters
  /// to glyphs by number). Hinting tables are kept, for crisp text on screens.
  pub fn subset(&self, used: impl IntoIterator<Item = u32>) -> Option<Vec<u8>> {
    let b = &self.data[..];
    let (loca, glyf) = (self.table("loca")?.0, self.table("glyf")?.0);
    let offset_of = |gid: usize| if self.long_loca { u32be(b, loca + 4 * gid).map(|v| v as usize) } else { u16be(b, loca + 2 * gid).map(|v| v as usize * 2) };
    let mut keep: BTreeSet<u32> = used.into_iter().chain([0]).collect();
    // Composite glyphs pull in their components.
    let mut queue: Vec<u32> = keep.iter().copied().collect();
    while let Some(gid) = queue.pop() {
      if gid as usize >= self.num_glyphs { continue; }
      let (start, end) = (offset_of(gid as usize)?, offset_of(gid as usize + 1)?);
      if end <= start { continue; }
      let mut at = glyf + start;
      if i16be(b, at)? >= 0 { continue; }
      at += 10;
      loop {
        let flags = u16be(b, at)?;
        let component = u16be(b, at + 2)? as u32;
        if keep.insert(component) { queue.push(component); }
        at += 4 + if flags & 1 != 0 { 4 } else { 2 };
        if flags & 8 != 0 { at += 2; } else if flags & 0x40 != 0 { at += 4; } else if flags & 0x80 != 0 { at += 8; }
        if flags & 0x20 == 0 { break; }
      }
    }
    let mut glyphs = Vec::new();
    let mut new_loca = Vec::with_capacity(4 * (self.num_glyphs + 1));
    for gid in 0..self.num_glyphs {
      new_loca.extend((glyphs.len() as u32).to_be_bytes());
      if !keep.contains(&(gid as u32)) { continue; }
      let (start, end) = (offset_of(gid)?, offset_of(gid + 1)?);
      if end <= start { continue; }
      glyphs.extend_from_slice(b.get(glyf + start..glyf + end)?);
      pad(&mut glyphs);
    }
    new_loca.extend((glyphs.len() as u32).to_be_bytes());
    let copy = |tag: &str| self.table(tag).and_then(|(o, n)| b.get(o..o + n)).map(<[u8]>::to_vec);
    let mut head = copy("head")?;
    head.get_mut(8..12)?.fill(0); // checkSumAdjustment, set below
    head.get_mut(50..52)?.copy_from_slice(&[0, 1]); // long loca
    let mut out = BTreeMap::from([("head", head), ("hhea", copy("hhea")?), ("hmtx", copy("hmtx")?), ("maxp", copy("maxp")?), ("loca", new_loca), ("glyf", glyphs)]);
    for tag in ["cvt ", "fpgm", "prep", "OS/2", "post"] { if let Some(t) = copy(tag) { out.insert(tag, t); } }
    if let Some(post) = out.get_mut("post") {
      // Only the post table's header: glyph names aren't needed and the table can be large.
      post.truncate(32);
      post.get_mut(..4)?.copy_from_slice(&[0, 3, 0, 0]);
    }
    write_sfnt(out)
  }

  /// A collection's one font as a file of its own: its tables, from the collection.
  pub fn extracted(&self) -> Vec<u8> {
    let b = &self.data[..];
    let mut offset = 12 + 16 * self.tables.len();
    let mut header = b[self.base..self.base + 12].to_vec();
    let mut bodies = Vec::new();
    for (tag, from, length) in &self.tables {
      header.extend(tag.chars().map(|c| c as u8));
      for v in [0, offset as u32, *length as u32] { header.extend(v.to_be_bytes()); }
      let before = bodies.len();
      bodies.extend_from_slice(b.get(*from..from + length).unwrap_or_default());
      pad(&mut bodies);
      offset += bodies.len() - before;
    }
    header.extend(bodies);
    header
  }
}

fn find(tables: &[(String, usize, usize)], tag: &str) -> Option<(usize, usize)> { tables.iter().find(|t| t.0 == tag).map(|t| (t.1, t.2)) }
fn pad(data: &mut Vec<u8>) { while data.len() % 4 != 0 { data.push(0); } }

/// Names by id, with how much each is to be preferred: Windows' English first.
fn read_names(b: &[u8], at: usize) -> HashMap<u16, (u8, String)> {
  let mut found: HashMap<u16, (u8, String)> = HashMap::new();
  let count = u16be(b, at + 2).unwrap_or(0) as usize;
  let strings = at + u16be(b, at + 4).unwrap_or(0) as usize;
  for i in 0..count {
    let r = |n: usize| u16be(b, at + 6 + 12 * i + n);
    let (Some(platform), Some(encoding), Some(language), Some(id), Some(length), Some(offset)) = (r(0), r(2), r(4), r(6), r(8), r(10)) else { break };
    if ![1, 6, 16].contains(&id) { continue; }
    let start = strings + offset as usize;
    let Some(bytes) = b.get(start..start + length as usize) else { continue };
    let (value, rank) = match (platform, encoding) {
      (3, 1 | 10) => (utf16be(bytes), if language == 0x409 { 3 } else { 2 }),
      (0, _) => (utf16be(bytes), 2),
      (1, 0) => (bytes.iter().map(|&c| c as char).collect(), 1),
      _ => continue,
    };
    if rank > found.get(&id).map_or(0, |f| f.0) { found.insert(id, (rank, value)); }
  }
  found
}

/// The character → glyph map: a full Unicode table (format 12) if there is one, else the BMP's
/// (format 4), else a symbol font's (3,0), whose characters sit at U+F000 and up.
fn read_cmap(b: &[u8], at: usize, map: &mut HashMap<u32, u32>) -> Option<()> {
  let mut best: Option<(u8, usize, bool)> = None;
  for i in 0..u16be(b, at + 2)? as usize {
    let rec = at + 4 + 8 * i;
    let (platform, encoding, o) = (u16be(b, rec)?, u16be(b, rec + 2)?, at + u32be(b, rec + 4)? as usize);
    let rank = match (u16be(b, o)?, platform, encoding) {
      (12, 3, 10) | (12, 0, _) => 5,
      (4, 3, 1) => 4,
      (4, 0, _) => 3,
      (4, 3, 0) => 2,
      (0 | 6, _, _) => 1,
      _ => 0,
    };
    if rank > best.map_or(0, |b| b.0) { best = Some((rank, o, platform == 3 && encoding == 0)); }
  }
  let Some((_, o, symbol)) = best else { return Some(()) };
  match u16be(b, o)? {
    4 => {
      let seg = u16be(b, o + 6)? as usize;
      let (ends, starts) = (o + 14, o + 16 + seg);
      let (deltas, ranges) = (starts + seg, starts + 2 * seg);
      for s in 0..seg / 2 {
        let (start, end) = (u16be(b, starts + 2 * s)? as u32, u16be(b, ends + 2 * s)? as u32);
        let delta = u16be(b, deltas + 2 * s)?;
        let range = u16be(b, ranges + 2 * s)? as usize;
        for c in start..=end {
          if c == 0xffff { break; }
          let g = if range == 0 { (c as u16).wrapping_add(delta) } else {
            match u16be(b, ranges + 2 * s + range + 2 * (c - start) as usize)? { 0 => 0, g => g.wrapping_add(delta) }
          };
          if g != 0 { map.insert(c, g as u32); }
        }
      }
      // A symbol font: its characters are at U+F000+; plain codes reach them too, as Word's do.
      if symbol {
        for c in 0..=0xff { if let (Some(&g), false) = (map.get(&(0xf000 + c)), map.contains_key(&c)) { map.insert(c, g); } }
      }
    }
    12 => for i in 0..u32be(b, o + 12)? as usize {
      let g = o + 16 + 12 * i;
      let (start, end, first) = (u32be(b, g)?, u32be(b, g + 4)?.min(0x10ffff), u32be(b, g + 8)?);
      for c in start..=end { map.insert(c, first.wrapping_add(c - start)); }
    },
    0 => for c in 0..256 { let g = *b.get(o + 6 + c)?; if g != 0 { map.insert(c as u32, g as u32); } },
    6 => {
      let first = u16be(b, o + 6)? as u32;
      for i in 0..u16be(b, o + 8)? as u32 { let g = u16be(b, o + 10 + 2 * i as usize)?; if g != 0 { map.insert(first + i, g as u32); } }
    }
    _ => {}
  }
  Some(())
}

/// The kern table's format 0 pairs, keyed left << 16 | right.
fn read_kern(b: &[u8], o: usize, pairs: &mut HashMap<u32, i16>) -> Option<()> {
  if u16be(b, o)? != 0 { return None; }
  let mut at = o + 4;
  for _ in 0..u16be(b, o + 2)? {
    let (length, coverage) = (u16be(b, at + 2)? as usize, u16be(b, at + 4)?);
    if coverage >> 8 == 0 && coverage & 1 != 0 && coverage & 4 == 0 {
      for p in 0..u16be(b, at + 6)? as usize { let rec = at + 14 + 6 * p; pairs.insert(u32be(b, rec)?, i16be(b, rec + 4)?); }
    }
    at += length;
  }
  Some(())
}

/// GPOS's horizontal pair adjustments for every lookup a 'kern' feature names (any script: Word and
/// LibreOffice apply kerning alike), formats 1 and 2, through extension lookups too.
fn read_gpos(b: &[u8], g: usize, pairs: &mut HashMap<u32, i16>) -> Option<()> {
  let features = g + u16be(b, g + 6)? as usize;
  let list = g + u16be(b, g + 8)? as usize;
  let mut lookups = Vec::new();
  for f in 0..u16be(b, features)? as usize {
    let rec = features + 2 + 6 * f;
    if b.get(rec..rec + 4)? != b"kern" { continue; }
    let feature = features + u16be(b, rec + 4)? as usize;
    for i in 0..u16be(b, feature + 2)? as usize { let l = u16be(b, feature + 4 + 2 * i)?; if !lookups.contains(&l) { lookups.push(l); } }
  }
  for index in lookups {
    let lookup = list + u16be(b, list + 2 + 2 * index as usize)? as usize;
    let kind = u16be(b, lookup)?;
    for s in 0..u16be(b, lookup + 4)? as usize {
      let mut sub = lookup + u16be(b, lookup + 6 + 2 * s)? as usize;
      let mut sub_kind = kind;
      if kind == 9 { sub_kind = u16be(b, sub + 2)?; sub += u32be(b, sub + 4)? as usize; }
      if sub_kind == 2 { read_pairs(b, sub, pairs)?; }
    }
  }
  Some(())
}

/// The x advance in a value record (bit 4 of its format), if it has one.
fn x_advance(b: &[u8], at: usize, format: u16) -> Option<i16> {
  if format & 4 == 0 { return Some(0); }
  i16be(b, at + 2 * (format & 3).count_ones() as usize)
}

fn coverage(b: &[u8], at: usize) -> Option<Vec<u32>> {
  let n = u16be(b, at + 2)? as usize;
  let mut out = Vec::new();
  match u16be(b, at)? {
    1 => for i in 0..n { out.push(u16be(b, at + 4 + 2 * i)? as u32); },
    2 => for i in 0..n { let rec = at + 4 + 6 * i; out.extend(u16be(b, rec)? as u32..=u16be(b, rec + 2)? as u32); },
    _ => {}
  }
  Some(out)
}

fn classes(b: &[u8], at: usize) -> Option<Vec<(u32, u16)>> {
  let mut out = Vec::new();
  match u16be(b, at)? {
    1 => { let start = u16be(b, at + 2)? as u32; for i in 0..u16be(b, at + 4)? as usize { out.push((start + i as u32, u16be(b, at + 6 + 2 * i)?)); } }
    2 => for i in 0..u16be(b, at + 2)? as usize {
      let rec = at + 4 + 6 * i;
      let class = u16be(b, rec + 4)?;
      out.extend((u16be(b, rec)? as u32..=u16be(b, rec + 2)? as u32).map(|g| (g, class)));
    },
    _ => {}
  }
  Some(out)
}

fn read_pairs(b: &[u8], at: usize, pairs: &mut HashMap<u32, i16>) -> Option<()> {
  let o = |n: usize| u16be(b, at + n).map(|v| v as usize);
  let covered = coverage(b, at + o(2)?)?;
  let (vf1, vf2) = (u16be(b, at + 4)?, u16be(b, at + 6)?);
  let size = 2 * ((vf1 & 0xff).count_ones() + (vf2 & 0xff).count_ones()) as usize;
  match u16be(b, at)? {
    1 => for (i, &first) in covered.iter().enumerate().take(o(8)?) {
      let set = at + o(10 + 2 * i)?;
      for p in 0..u16be(b, set)? as usize {
        let rec = set + 2 + p * (2 + size);
        let value = x_advance(b, rec + 2, vf1)?;
        if value != 0 { pairs.entry(first << 16 | u16be(b, rec)? as u32).or_insert(value); }
      }
    },
    2 => {
      let first_class: HashMap<u32, u16> = classes(b, at + o(8)?)?.into_iter().collect();
      let (count1, count2) = (o(12)?, o(14)?);
      // Glyphs in each second class (class 0 is "every other glyph": too many to list, and kerning
      // against it is rare, so it's left out).
      let mut second_class: HashMap<u16, Vec<u32>> = HashMap::new();
      for (g, class) in classes(b, at + o(10)?)? { second_class.entry(class).or_default().push(g); }
      for first in covered {
        let c1 = first_class.get(&first).copied().unwrap_or(0) as usize;
        if c1 >= count1 { continue; }
        for c2 in 1..count2 {
          let value = x_advance(b, at + 16 + (c1 * count2 + c2) * size, vf1)?;
          if value == 0 { continue; }
          for second in second_class.get(&(c2 as u16)).into_iter().flatten() { pairs.entry(first << 16 | second).or_insert(value); }
        }
      }
    }
    _ => {}
  }
  Some(())
}

fn checksum(data: &[u8]) -> u32 {
  data.chunks(4).fold(0u32, |sum, c| { let mut w = [0; 4]; w[..c.len()].copy_from_slice(c); sum.wrapping_add(u32::from_be_bytes(w)) })
}

fn write_sfnt(tables: BTreeMap<&str, Vec<u8>>) -> Option<Vec<u8>> {
  let n = tables.len() as u16;
  let log = n.ilog2() as u16;
  let power = 1u16 << log;
  let mut out = vec![0, 1, 0, 0];
  for v in [n, power * 16, log, n * 16 - power * 16] { out.extend(v.to_be_bytes()); }
  let mut offset = 12 + 16 * n as usize;
  let mut head_at = 0;
  let mut bodies = Vec::new();
  for (tag, data) in tables {
    if tag == "head" { head_at = offset; }
    out.extend(tag.bytes());
    for v in [checksum(&data), offset as u32, data.len() as u32] { out.extend(v.to_be_bytes()); }
    let before = bodies.len();
    bodies.extend(data);
    pad(&mut bodies);
    offset += bodies.len() - before;
  }
  out.extend(bodies);
  let adjust = 0xb1b0afbau32.wrapping_sub(checksum(&out));
  out.get_mut(head_at + 8..head_at + 12)?.copy_from_slice(&adjust.to_be_bytes());
  Some(out)
}
