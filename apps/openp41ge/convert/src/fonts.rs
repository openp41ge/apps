//! Finding fonts by the names documents use ("Calibri Light", "Aptos", "Times New Roman"): every
//! font in the Mac's font folders, Office's own (inside Word, Excel and PowerPoint, when they're
//! installed), and the stand-ins openp41ge ships, with the same measurements as Office's commonest
//! fonts, so lines and pages break the same when those aren't on the Mac. Only each file's names
//! and style are read to index it; a font is read whole when a document uses it.
use crate::font::{u16be, u32be, utf16be, Font};
use std::{cell::RefCell, collections::HashMap, fs, io::{Read, Seek, SeekFrom}, path::PathBuf, sync::{Arc, OnceLock}};

/// The stand-ins, by file name; the app gives their bytes (`use_bundled`).
const BUNDLED: [&str; 20] = [
  "Caladea-Bold.ttf", "Caladea-BoldItalic.ttf", "Caladea-Italic.ttf", "Caladea-Regular.ttf",
  "Carlito-Bold.ttf", "Carlito-BoldItalic.ttf", "Carlito-Italic.ttf", "Carlito-Regular.ttf",
  "LiberationMono-Bold.ttf", "LiberationMono-BoldItalic.ttf", "LiberationMono-Italic.ttf", "LiberationMono-Regular.ttf",
  "LiberationSans-Bold.ttf", "LiberationSans-BoldItalic.ttf", "LiberationSans-Italic.ttf", "LiberationSans-Regular.ttf",
  "LiberationSerif-Bold.ttf", "LiberationSerif-BoldItalic.ttf", "LiberationSerif-Italic.ttf", "LiberationSerif-Regular.ttf",
];
type Give = Box<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;
static GIVE: OnceLock<Give> = OnceLock::new();

/// Says where the stand-ins' bytes come from (the app's own files), once, before any conversion.
pub fn use_bundled(give: impl Fn(&str) -> Option<Vec<u8>> + Send + Sync + 'static) { let _ = GIVE.set(Box::new(give)); }

/// What stands in for a font that isn't there: the same measurements first (so the text breaks the
/// same), then the nearest in look. Word and LibreOffice substitute much the same way.
fn substitutes(family: &str) -> &'static [&'static str] {
  match family {
    "calibri" | "calibri light" => &["Carlito"],
    "cambria" | "cambria math" => &["Caladea"],
    "arial" => &["Liberation Sans", "Helvetica", "Arimo"],
    "helvetica" => &["Arial", "Liberation Sans"],
    "times new roman" => &["Liberation Serif", "Times", "Tinos"],
    "times" => &["Times New Roman", "Liberation Serif"],
    "courier new" => &["Liberation Mono", "Courier", "Cousine"],
    "courier" => &["Courier New", "Liberation Mono"],
    "arial narrow" => &["Liberation Sans Narrow"],
    "aptos" => &["Aptos Display", "Carlito"],
    "aptos display" => &["Aptos", "Carlito"],
    "segoe ui" => &["Helvetica Neue", "Arial"],
    "tahoma" => &["Verdana", "DejaVu Sans"],
    "century gothic" => &["Avenir", "Futura"],
    "garamond" => &["Garamond Premier Pro", "EB Garamond", "Times New Roman"],
    _ => &[],
  }
}

/// Whether `by` has exactly the measurements of `font`: text set in it breaks and sits where it
/// would in the original.
pub fn same_measurements(font: &str, by: &str) -> bool {
  matches!((font.to_lowercase().as_str(), by), ("calibri", "Carlito") | ("cambria", "Caladea") | ("arial", "Liberation Sans") | ("times new roman", "Liberation Serif") | ("courier new", "Liberation Mono"))
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Source { Bundled(&'static str), File(PathBuf) }
#[derive(Debug, Clone)]
struct Face { source: Source, face: usize, family: Option<String>, typo_family: Option<String>, full: Option<String>, weight: u16, italic: bool }

fn folders() -> Vec<PathBuf> {
  let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Fonts"));
  ["/System/Library/Fonts", "/System/Library/Fonts/Supplemental", "/Library/Fonts"].into_iter().map(PathBuf::from).chain(home)
    .chain(["Microsoft Word", "Microsoft Excel", "Microsoft PowerPoint", "Microsoft Outlook"].into_iter().map(|app| format!("/Applications/{app}.app/Contents/Resources/DFonts").into()))
    .chain(["/usr/share/fonts".into()]).collect()
}

/// A font file's faces, from its table directory and name, OS/2 and head tables only.
fn describe(source: Source, read: &mut dyn FnMut(usize, usize) -> Option<Vec<u8>>) -> Option<Vec<Face>> {
  let start = read(0, 12)?;
  let bases = match &start[..4] {
    b"ttcf" => { let n = u32be(&start, 8)? as usize; let o = read(12, 4 * n)?; (0..n).filter_map(|i| u32be(&o, 4 * i)).collect() }
    b"\0\x01\0\0" | b"OTTO" | b"true" => vec![0],
    _ => return None,
  };
  bases.into_iter().enumerate().map(|(face, base)| {
    let n = u16be(&read(base as usize, 12)?, 4)? as usize;
    let dir = read(base as usize + 12, 16 * n)?;
    let mut table = |tag: &[u8; 4], most: usize| {
      let rec = (0..n).map(|i| 16 * i).find(|&r| &dir[r..r + 4] == tag)?;
      read(u32be(&dir, rec + 8)? as usize, (u32be(&dir, rec + 12)? as usize).min(most))
    };
    let mut out = Face { source: source.clone(), face, family: None, typo_family: None, full: None, weight: 400, italic: false };
    if let Some(t) = table(b"name", 1 << 20) {
      let strings = u16be(&t, 4)? as usize;
      for i in 0..u16be(&t, 2)? as usize {
        let r = |n: usize| u16be(&t, 6 + 12 * i + n);
        let (platform, id) = (r(0)?, r(6)?);
        let slot = match id { 1 => &mut out.family, 4 => &mut out.full, 16 => &mut out.typo_family, _ => continue };
        let at = strings + r(10)? as usize;
        let bytes = t.get(at..at + r(8)? as usize)?;
        let english = platform != 3 || r(4)? == 0x409;
        if slot.is_none() || (english && platform == 3) { *slot = Some(if platform == 1 { bytes.iter().map(|&c| c as char).collect() } else { utf16be(bytes) }); }
      }
    }
    if let Some(t) = table(b"OS/2", 64) { out.weight = u16be(&t, 4)?; out.italic = u16be(&t, 62)? & 1 != 0; }
    if let Some(t) = table(b"head", 54) {
      let style = u16be(&t, 44)?;
      if style & 2 != 0 { out.italic = true; }
      if style & 1 != 0 && out.weight < 600 { out.weight = 700; }
    }
    Some(out)
  }).collect()
}

/// Every face, by its family as Word names it ("Calibri Light"), its typographic family and its
/// full name, in lower case.
fn index() -> &'static HashMap<String, Vec<Arc<Face>>> {
  static INDEX: OnceLock<HashMap<String, Vec<Arc<Face>>>> = OnceLock::new();
  INDEX.get_or_init(|| {
    let mut map: HashMap<String, Vec<Arc<Face>>> = HashMap::new();
    let mut add = |faces: Option<Vec<Face>>| for face in faces.into_iter().flatten().map(Arc::new) {
      for key in [&face.family, &face.typo_family, &face.full].into_iter().flatten().filter(|k| !k.is_empty()) {
        let list = map.entry(key.to_lowercase()).or_default();
        if !list.iter().any(|f| Arc::ptr_eq(f, &face)) { list.push(face.clone()); }
      }
    };
    for name in BUNDLED {
      let Some(data) = GIVE.get().and_then(|give| give(name)) else { continue };
      add(describe(Source::Bundled(name), &mut |at, n| data.get(at..(at + n).min(data.len())).map(<[u8]>::to_vec)));
    }
    if std::env::var("OPENP41GE_BUNDLED_FONTS").as_deref() == Ok("1") { return map; }
    for folder in folders() {
      let mut files: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| ["ttf", "otf", "ttc"].iter().any(|x| e.eq_ignore_ascii_case(x))) && p.is_file()).collect();
      files.sort();
      for path in files {
        let Ok(mut file) = fs::File::open(&path) else { continue };
        add(describe(Source::File(path), &mut |at, n| {
          let mut out = vec![0; n];
          file.seek(SeekFrom::Start(at as u64)).ok()?;
          file.read_exact(&mut out).ok()?;
          Some(out)
        }));
      }
    }
    map
  })
}

/// A font found for a document: the one it named (`exact`) or one standing in for it.
#[derive(Clone)]
pub struct Found { pub font: Arc<Font>, pub name: String, pub exact: bool, pub synthetic_bold: bool }

thread_local! {
  /// Fonts read whole, for the conversion under way (some are tens of megabytes).
  static LOADED: RefCell<HashMap<(Source, usize), Option<Arc<Font>>>> = RefCell::default();
}
/// Lets the fonts read for a conversion go.
pub fn forget() { LOADED.with_borrow_mut(HashMap::clear); }

fn load(face: &Face) -> Option<Arc<Font>> {
  let key = (face.source.clone(), face.face);
  if let Some(font) = LOADED.with_borrow(|l| l.get(&key).cloned()) { return font; }
  let data = match &face.source { Source::Bundled(name) => GIVE.get().and_then(|give| give(name)), Source::File(path) => fs::read(path).ok() };
  let font = data.and_then(|d| Font::parse(d, face.face)).map(Arc::new);
  LOADED.with_borrow_mut(|l| l.insert(key, font.clone()));
  font
}

/// The face of `family` nearest to bold and italic as asked: an exact style first, else the nearest
/// weight with the right slant; from its stand-ins if the family isn't here.
pub fn find(family: &str, bold: bool, italic: bool) -> Option<Found> {
  let lower = family.to_lowercase();
  let wanted = if bold { 700 } else { 400 };
  for name in std::iter::once(family).chain(substitutes(&lower).iter().copied()) {
    let key = name.to_lowercase();
    let Some(faces) = index().get(&key) else { continue };
    let is = |f: &Option<String>| f.as_ref().is_some_and(|f| f.to_lowercase() == key);
    // Faces whose family is exactly this name (by Word's name or the typographic one).
    let own: Vec<_> = faces.iter().filter(|f| is(&f.family) || is(&f.typo_family)).collect();
    let pool = if own.is_empty() { faces.iter().collect() } else { own };
    let mut pool = pool;
    pool.sort_by_key(|f| (f.weight as i32 - wanted).abs() + if f.italic == italic { 0 } else { 1000 } + i32::from(!is(&f.family)));
    if let Some((best, font)) = pool.iter().find_map(|f| Some((f, load(f)?))) {
      return Some(Found { font, name: name.into(), exact: name == family, synthetic_bold: bold && best.weight < 600 });
    }
  }
  None
}

/// Another font file of the same family that has a glyph for `code_point`: Office's own Symbol and
/// Wingdings (inside Word) have Word's symbol codes (U+F0xx), which the Mac's Symbol doesn't.
pub fn same_family_with(family: &str, code_point: u32, bold: bool, italic: bool) -> Option<Found> {
  let wanted = if bold { 700 } else { 400 };
  let mut faces: Vec<_> = index().get(&family.to_lowercase())?.iter().collect();
  faces.sort_by_key(|f| (f.weight as i32 - wanted).abs() + if f.italic == italic { 0 } else { 1000 });
  faces.into_iter().find_map(|f| {
    let font = load(f).filter(|font| font.has(code_point))?;
    Some(Found { font, name: family.into(), exact: true, synthetic_bold: bold && f.weight < 600 })
  })
}

/// A font with a glyph for `code_point`, for text the document's font doesn't cover (symbols, other
/// scripts): the usual fallbacks, in order.
pub fn fallback(code_point: u32, bold: bool, italic: bool) -> Option<Found> {
  ["Arial Unicode MS", "Helvetica Neue", "Apple Symbols", "Menlo", "Hiragino Sans", "PingFang SC", "Apple SD Gothic Neo", "Geeza Pro", "Kohinoor Devanagari", "Apple Color Emoji", "Liberation Sans", "Arial"]
    .into_iter().find_map(|family| find(family, bold, italic).filter(|f| f.exact && f.font.has(code_point)))
}
