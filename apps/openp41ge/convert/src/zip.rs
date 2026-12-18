//! Zip files, as Word, Excel and PowerPoint documents are (Office Open XML is a zip of XML parts),
//! read from their central directory. Only what those need: stored and deflated entries, no
//! encryption, no zip64.
use std::{cell::RefCell, collections::HashMap, io::Read, rc::Rc};

const EOCD: u32 = 0x06054b50;
const CENTRAL: u32 = 0x02014b50;
const LOCAL: u32 = 0x04034b50;
/// The most one entry may unpack to, so a small file can't fill the Mac's memory.
const MOST: u64 = 1 << 30;

struct Entry { method: u16, compressed: usize, local: usize }

pub struct Zip {
  data: Vec<u8>,
  entries: HashMap<String, Entry>,
  cache: RefCell<HashMap<String, Rc<Vec<u8>>>>,
}

fn u16le(b: &[u8], at: usize) -> Option<u16> { Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?)) }
fn u32le(b: &[u8], at: usize) -> Option<u32> { Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?)) }

const DAMAGED: &str = "The zip file is damaged.";

impl Zip {
  pub fn read_from(data: &[u8]) -> Result<Zip, String> {
    let least = data.len().saturating_sub(22 + 0xffff);
    let end = (least..=data.len().saturating_sub(22)).rev().find(|&i| u32le(data, i) == Some(EOCD)).ok_or("Not a zip file.")?;
    let mut entries = HashMap::new();
    let mut walk = || -> Option<Result<(), String>> {
      let count = u16le(data, end + 10)?;
      let mut at = u32le(data, end + 16)? as usize;
      for _ in 0..count {
        if u32le(data, at)? != CENTRAL { return None; }
        let flags = u16le(data, at + 8)?;
        let (name_length, extra, comment) = (u16le(data, at + 28)? as usize, u16le(data, at + 30)? as usize, u16le(data, at + 32)? as usize);
        let name = data.get(at + 46..at + 46 + name_length)?;
        let name = if flags & 0x800 != 0 { String::from_utf8_lossy(name).into_owned() } else { name.iter().map(|&b| b as char).collect() };
        if flags & 1 != 0 { return Some(Err("The file is password protected.".into())); }
        entries.insert(name, Entry { method: u16le(data, at + 10)?, compressed: u32le(data, at + 20)? as usize, local: u32le(data, at + 42)? as usize });
        at += 46 + name_length + extra + comment;
      }
      Some(Ok(()))
    };
    walk().ok_or(DAMAGED)??;
    Ok(Zip { data: data.to_vec(), entries, cache: RefCell::default() })
  }

  /// An entry's bytes, unpacked when first asked for; None if there's no such entry.
  pub fn read(&self, name: &str) -> Result<Option<Rc<Vec<u8>>>, String> {
    let Some(entry) = self.entries.get(name) else { return Ok(None) };
    if let Some(data) = self.cache.borrow().get(name) { return Ok(Some(data.clone())); }
    let raw = (|| {
      if u32le(&self.data, entry.local)? != LOCAL { return None; }
      let start = entry.local + 30 + u16le(&self.data, entry.local + 26)? as usize + u16le(&self.data, entry.local + 28)? as usize;
      self.data.get(start..start.checked_add(entry.compressed)?)
    })().ok_or(DAMAGED)?;
    let data = match entry.method {
      0 => raw.to_vec(),
      8 => {
        let mut out = Vec::new();
        flate2::read::DeflateDecoder::new(raw).take(MOST + 1).read_to_end(&mut out).map_err(|_| DAMAGED)?;
        if out.len() as u64 > MOST { return Err(format!("{name} in the file is too big.")); }
        out
      }
      m => return Err(format!("An unsupported kind of compression ({m}) in {name}.")),
    };
    let data = Rc::new(data);
    self.cache.borrow_mut().insert(name.into(), data.clone());
    Ok(Some(data))
  }
}
