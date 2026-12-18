//! Pictures, ready for a PDF: a JPEG goes in as it is (its size and colours read from its header);
//! a PNG is decoded to pixels, its colour and its transparency apart (a PDF keeps them as an image
//! and its soft mask), every bit depth, palette and interlacing PNG allows.
use crate::js;
use std::io::Read;

pub enum Pixels {
  Jpeg { components: u8, adobe: bool, data: Vec<u8> },
  Raw { colors: u8, pixels: Vec<u8>, alpha: Option<Vec<u8>> },
}
pub struct Info { pub width: u32, pub height: u32, pub pixels: Pixels }

/// The most pixels a PNG may have (a 1 GB picture is a mistake, or an attack).
const MOST_PIXELS: u64 = 250_000_000;

fn u16be(b: &[u8], at: usize) -> Option<u16> { Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?)) }
fn u32be(b: &[u8], at: usize) -> Option<u32> { Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?)) }

/// Whether it's a kind of picture that can be put in.
pub fn known(data: &[u8]) -> bool { data.starts_with(&[0xff, 0xd8]) || data.starts_with(&[0x89, b'P', b'N', b'G']) }

pub fn info(data: &[u8]) -> Result<Info, String> {
  if data.starts_with(&[0xff, 0xd8]) { return jpeg(data).ok_or("The JPEG picture is damaged.".into()); }
  if data.starts_with(&[0x89, b'P', b'N', b'G']) { return png(data).ok_or("The PNG picture is damaged.".into()); }
  if data.starts_with(b"GIF") { return Err("GIF pictures can’t be converted yet.".into()); }
  Err("Not a JPEG or PNG picture.".into())
}

fn jpeg(data: &[u8]) -> Option<Info> {
  let mut at = 2;
  let mut adobe = false;
  while at < data.len() {
    if data[at] != 0xff { at += 1; continue; }
    let marker = *data.get(at + 1)?;
    if marker == 0xff { at += 1; continue; }
    if matches!(marker, 0xd8 | 0x01 | 0xd0..=0xd7) { at += 2; continue; }
    let length = u16be(data, at + 2)? as usize;
    if marker == 0xee && data.get(at + 4..at + 9) == Some(b"Adobe") { adobe = true; }
    // Start of frame (any kind but the arithmetic-coded and differential ones a PDF can't take).
    if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
      let (height, width) = (u16be(data, at + 5)? as u32, u16be(data, at + 7)? as u32);
      return Some(Info { width, height, pixels: Pixels::Jpeg { components: *data.get(at + 9)?, adobe, data: data.to_vec() } });
    }
    at += 2 + length;
  }
  None
}

fn png(data: &[u8]) -> Option<Info> {
  let mut at = 8;
  let mut header = None;
  let (mut palette, mut transparency): (Option<&[u8]>, Option<&[u8]>) = (None, None);
  let mut idat = Vec::new();
  while at + 8 <= data.len() {
    let length = u32be(data, at)? as usize;
    let body = data.get(at + 8..(at + 8).checked_add(length)?.min(data.len()))?;
    match &data[at + 4..at + 8] {
      b"IHDR" => header = Some((u32be(body, 0)?, u32be(body, 4)?, *body.get(8)?, *body.get(9)?, *body.get(12)?)),
      b"PLTE" => palette = Some(body),
      b"tRNS" => transparency = Some(body),
      b"IDAT" => idat.extend_from_slice(body),
      b"IEND" => break,
      _ => {}
    }
    at = at.checked_add(12 + length)?;
  }
  let (width, height, depth, color, interlace) = header?;
  if width == 0 || height == 0 || width as u64 * height as u64 > MOST_PIXELS || !matches!(depth, 1 | 2 | 4 | 8 | 16) { return None; }
  let (w, h, depth) = (width as usize, height as usize, depth as usize);
  let channels = match color { 0 | 3 => 1, 2 => 3, 4 => 2, 6 => 4, _ => return None };
  let mut raw = Vec::new();
  flate2::read::ZlibDecoder::new(&idat[..]).take((w as u64 * channels as u64 * 2 + 8) * (h as u64 + 8) * 2).read_to_end(&mut raw).ok()?;
  let bits = channels * depth;
  let bpp = (bits >> 3).max(1);
  // Each pass of the image (one without interlacing; Adam7's seven with it), unfiltered.
  let passes: &[[usize; 4]] = if interlace != 0 { &[[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]] } else { &[[0, 0, 1, 1]] };
  let mut samples = vec![0u16; w * h * channels];
  let mut offset = 0;
  for &[x0, y0, dx, dy] in passes {
    let (pw, ph) = (w.saturating_sub(x0).div_ceil(dx), h.saturating_sub(y0).div_ceil(dy));
    if pw == 0 || ph == 0 { continue; }
    let stride = (pw * bits).div_ceil(8);
    let mut previous = vec![0u8; stride];
    for y in 0..ph {
      let filter = *raw.get(offset)?;
      let mut line = raw.get(offset + 1..offset + 1 + stride)?.to_vec();
      offset += 1 + stride;
      for i in 0..stride {
        let a = if i >= bpp { line[i - bpp] as i32 } else { 0 };
        let b = previous[i] as i32;
        let c = if i >= bpp { previous[i - bpp] as i32 } else { 0 };
        let add = match filter {
          1 => a,
          2 => b,
          3 => (a + b) >> 1,
          4 => {
            let p = a + b - c;
            let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
            if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
          }
          _ => 0,
        };
        line[i] = (line[i] as i32 + add) as u8;
      }
      for x in 0..pw {
        for ch in 0..channels {
          let index = x * channels + ch;
          let sample = match depth {
            8 => line[index] as u16,
            16 => u16be(&line, index * 2)?,
            _ => {
              let bit = index * depth;
              (line[bit >> 3] as u16 >> (8 - depth - (bit & 7))) & ((1 << depth) - 1)
            }
          };
          samples[((y0 + y * dy) * w + (x0 + x * dx)) * channels + ch] = sample;
        }
      }
      previous = line;
    }
  }
  // To 8-bit colour (gray or RGB) and an 8-bit alpha, if there's any transparency.
  let max = ((1u32 << depth) - 1) as f64;
  let to8 = |v: u16| match depth { 8 => v as u8, 16 => (v >> 8) as u8, _ => js::round(v as f64 * 255.0 / max) as u8 };
  let gray = color == 0 || color == 4;
  let colors = if gray { 1 } else { 3 };
  let mut pixels = vec![0u8; w * h * colors];
  let mut alpha = (color == 4 || color == 6 || transparency.is_some()).then(|| vec![255u8; w * h]);
  let key = |i: usize| transparency.and_then(|t| u16be(t, i * 2));
  for p in 0..w * h {
    let s = &samples[p * channels..(p + 1) * channels];
    let mut clear = None;
    if color == 3 {
      let index = s[0] as usize;
      if let Some(rgb) = palette?.get(index * 3..index * 3 + 3) { pixels[p * 3..p * 3 + 3].copy_from_slice(rgb); }
      clear = transparency.and_then(|t| t.get(index)).copied();
    } else if gray {
      pixels[p] = to8(s[0]);
      if color == 4 { clear = Some(to8(s[1])); } else if key(0) == Some(s[0]) { clear = Some(0); }
    } else {
      for c in 0..3 { pixels[p * 3 + c] = to8(s[c]); }
      if color == 6 { clear = Some(to8(s[3])); } else if (0..3).all(|c| key(c) == Some(s[c])) { clear = Some(0); }
    }
    if let (Some(alpha), Some(v)) = (alpha.as_mut(), clear) { alpha[p] = v; }
  }
  let alpha = alpha.filter(|a| a.iter().any(|&v| v != 255));
  Some(Info { width, height, pixels: Pixels::Raw { colors: colors as u8, pixels, alpha } })
}
