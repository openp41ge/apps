//! Excel workbooks (.xlsx) as Excel prints them: each sheet's print area (or the cells in use) on
//! pages of its paper size, margins and scale (or fitted to so many pages), split across and down in
//! its page order, with its print titles, headers and footers; each cell's value as its number
//! format shows it, in its font, fill, borders and alignment; text running over empty neighbours,
//! numbers too wide shown as ###.
use crate::{flow::Script, font::Font, js, numfmt::{self, Options, Value}, office::{excel_tint, hex, read_theme, rgb, Package, Theme, EXCEL_THEME}, pdf::{fmt, Paint, Pdf, Placed, TextLook}, text::{font_for, line_metrics, shape, Look}, xml::{attr, child, children, num, text_of, Element, Node}, Report};
use std::{cell::RefCell, collections::{BTreeMap, HashMap}, rc::Rc, sync::Arc};

type El<'a> = Option<&'a Element>;

pub fn to_pdf(bytes: &[u8], name: &str, title: Option<String>, locale: &str, report: &Report) -> Result<(Vec<u8>, usize), String> {
  let book = read(bytes, name, locale, report)?;
  let mut pdf = Pdf::default();
  pdf.title = title;
  for sheet in &book.sheets { Printer { sheet, book: &book, report, sizes: Sizes::of(sheet, &book) }.print(&mut pdf); }
  if pdf.page_count() == 0 {
    pdf.add_page(612.0, 792.0);
    report.note("The workbook has nothing to print.");
  }
  let pages = pdf.page_count();
  Ok((pdf.finish(), pages))
}

// --- Reading -------------------------------------------------------------------------------------

struct Book { sheets: Vec<Sheet>, styles: Styles, date1904: bool, name: String, locale: String }
#[derive(Debug, Clone)]
struct CellFont { family: String, size: f64, bold: bool, italic: bool, strike: bool, underline: Option<String>, script: Option<Script>, color: String }
impl CellFont {
  /// As its text is set (superscripts smaller).
  fn look(&self) -> Look { Look { family: self.family.clone(), bold: self.bold, italic: self.italic, size: if self.script.is_some() { self.size * 0.65 } else { self.size }, ..Default::default() } }
}
#[derive(Clone)]
struct Line { style: String, color: String }
#[derive(Default)]
struct Edges { left: Option<Line>, right: Option<Line>, top: Option<Line>, bottom: Option<Line>, diagonal: Option<(Line, bool, bool)> }
struct Format { code: String, font: Rc<CellFont>, fill: Option<String>, border: Option<Rc<Edges>>, horizontal: String, vertical: String, wrap: bool, indent: f64, rotated: bool }
struct Styles { formats: Vec<Format>, normal: Rc<CellFont> }
impl Styles { fn get(&self, i: usize) -> &Format { self.formats.get(i).unwrap_or(&self.formats[0]) } }
#[derive(Clone)]
struct TextRun { text: String, font: Option<Rc<CellFont>> }
#[derive(Clone)]
struct SharedText { text: String, runs: Option<Rc<Vec<TextRun>>> }
struct Cell { r: u32, c: u32, value: Option<Value>, runs: Option<Rc<Vec<TextRun>>>, style: usize }
impl Cell { fn empty(&self) -> bool { match &self.value { None => true, Some(Value::Text(t)) => t.is_empty(), _ => false } } }
struct Row { height: Option<f64>, hidden: bool, style: Option<usize> }
struct Col { min: u32, max: u32, width: Option<f64>, hidden: bool, style: Option<usize> }
#[derive(Debug, Clone, Copy)]
struct Range { r1: u32, c1: u32, r2: u32, c2: u32 }
impl Range { fn holds(&self, r: u32, c: u32) -> bool { r >= self.r1 && r <= self.r2 && c >= self.c1 && c <= self.c2 } }
struct Page { width: f64, height: f64, scale: f64, fit: Option<(f64, f64)>, over_then_down: bool, first_page: Option<i64>, margins: Margins, grid_lines: bool, headings: bool, center_h: bool, center_v: bool, row_breaks: Vec<u32>, col_breaks: Vec<u32> }
struct Margins { left: f64, right: f64, top: f64, bottom: f64, header: f64, footer: f64 }
struct HeaderFooter { different_first: bool, different_odd_even: bool, scale_with_doc: bool, align_with_margins: bool, text: HashMap<String, String> }
struct Sheet {
  name: String, default_col_width: Option<f64>, base_col_width: f64, default_row_height: Option<f64>, custom_height: bool,
  cols: Vec<Col>, rows: HashMap<u32, Row>, cells: BTreeMap<(u32, u32), Cell>, merges: Vec<Range>, links: Vec<(Range, String)>,
  extent: (u32, u32), print_area: Option<Range>, title_rows: Option<(u32, u32)>, title_cols: Option<(u32, u32)>, page: Page, header_footer: Option<HeaderFooter>,
}

/// Excel's own limits: nothing past them is the workbook's.
const MOST_ROWS: u32 = 1_048_576;
const MOST_COLS: u32 = 16_384;
const WIDEST: f64 = 255.0;
const TALLEST: f64 = 409.5;

fn yes(v: Option<&str>) -> bool { matches!(v, Some("1" | "true")) }

fn read(bytes: &[u8], name: &str, locale: &str, report: &Report) -> Result<Book, String> {
  let package = Package::open(bytes)?;
  let main = package.main("xl/workbook.xml")?;
  let workbook = package.part(&main)?.ok_or("The Excel workbook is damaged: it has no workbook part.")?;
  let workbook = Some(&*workbook);
  let rels = package.rels(&main)?;
  let part = |kind: &str| rels.values().find(|r| r.kind == kind).map_or(Ok(None), |r| package.part(&r.target));
  let theme = read_theme(part("theme")?.as_deref());
  let styles = read_styles(part("styles")?.as_deref(), &theme, locale);
  let strings: Vec<SharedText> = children(part("sharedStrings")?.as_deref(), "si").into_iter().map(|si| shared_text(si, &theme)).collect();
  let names = children(child(workbook, "definedNames"), "definedName");
  let mut sheets = Vec::new();
  for (index, entry) in children(child(workbook, "sheets"), "sheet").into_iter().enumerate() {
    if matches!(entry.attr("state"), Some("hidden" | "veryHidden")) { continue; }
    let Some(rel) = entry.attr("r:id").and_then(|id| rels.get(id)) else { continue };
    if rel.kind != "worksheet" {
      if rel.kind == "chartsheet" { report.note("Chart sheets aren’t shown yet."); }
      continue;
    }
    let Some(ws) = package.part(&rel.target)? else { continue };
    let defined = |n: &str| text_of(names.iter().copied().find(|d| d.attr("name") == Some(n) && num(Some(d), "localSheetId") == Some(index as f64)));
    let mut sheet = read_sheet(&ws, &theme, &strings, report);
    sheet.name = entry.attr("name").unwrap_or_default().into();
    sheet.print_area = defined("_xlnm.Print_Area").split(',').find_map(range);
    for r in defined("_xlnm.Print_Titles").split(',').filter_map(range) {
      if r.c2 == u32::MAX { sheet.title_rows = Some((r.r1, r.r2)); } else if r.r2 == u32::MAX { sheet.title_cols = Some((r.c1, r.c2)); }
    }
    let sheet_rels = package.rels(&rel.target)?;
    for h in children(child(Some(&ws), "hyperlinks"), "hyperlink") {
      let target = h.attr("r:id").and_then(|id| sheet_rels.get(id)).filter(|r| r.external);
      if let (Some(target), Some(range)) = (target, range(h.attr("ref").unwrap_or_default())) { sheet.links.push((range, target.target.clone())); }
    }
    sheets.push(sheet);
  }
  Ok(Book { sheets, styles, date1904: yes(attr(child(workbook, "workbookPr"), "date1904")), name: name.into(), locale: locale.into() })
}

/// Excel's legacy palette (indexed colours 0–63; 64 is the system foreground, 65 its background).
const INDEXED: [&str; 66] = ["#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#ff00ff", "#00ffff", "#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#ff00ff", "#00ffff", "#800000", "#008000", "#000080", "#808000", "#800080", "#008080", "#c0c0c0", "#808080", "#9999ff", "#993366", "#ffffcc", "#ccffff", "#660066", "#ff8080", "#0066cc", "#ccccff", "#000080", "#ff00ff", "#ffff00", "#00ffff", "#800080", "#800000", "#008080", "#0000ff", "#00ccff", "#ccffff", "#ccffcc", "#ffff99", "#99ccff", "#ff99cc", "#cc99ff", "#ffcc99", "#3366ff", "#33cccc", "#99cc00", "#ffcc00", "#ff9900", "#ff6600", "#666699", "#969696", "#003366", "#339966", "#003300", "#333300", "#993300", "#993366", "#333399", "#333333", "#000000", "#ffffff"];

/// A colour element (rgb, theme with tint, indexed, auto) as #rrggbb.
fn color(el: El, theme: &Theme) -> Option<String> {
  let at = |name| num(el, name).map(|n| n as usize);
  let found = if let Some(v) = attr(el, "rgb").filter(|v| !v.is_empty()) { Some(format!("#{}", v.get(v.len().saturating_sub(6)..).unwrap_or_default())) }
    else if let Some(i) = at("theme") { EXCEL_THEME.get(i).and_then(|name| theme.colors.get(*name)).cloned() }
    else { at("indexed").and_then(|i| INDEXED.get(i)).map(|s| s.to_string()) };
  found.map(|c| match num(el, "tint") { Some(tint) => excel_tint(&c, tint), None => c })
}

/// A cell's font, or a run's (whose properties name their font `rFont`).
fn read_font(el: El, theme: &Theme) -> CellFont {
  let val = |name| attr(child(el, name), "val");
  let flag = |name| child(el, name).is_some_and(|f| !matches!(f.attr("val"), Some("0" | "false")));
  CellFont {
    family: match val("scheme") { Some("minor") => &theme.minor, Some("major") => &theme.major, _ => val("name").or(val("rFont")).unwrap_or(&theme.minor) }.into(),
    size: num(child(el, "sz"), "val").unwrap_or(11.0),
    bold: flag("b"), italic: flag("i"), strike: flag("strike"),
    underline: child(el, "u").map(|u| u.attr("val").unwrap_or("single").into()),
    script: match val("vertAlign") { Some("superscript") => Some(Script::Super), Some("subscript") => Some(Script::Sub), _ => None },
    color: color(child(el, "color"), theme).unwrap_or("#000000".into()),
  }
}

fn read_fill(f: &Element, theme: &Theme) -> Option<String> {
  let pattern = child(Some(f), "patternFill");
  let kind = pattern.map_or("none", |p| p.attr("patternType").unwrap_or("solid"));
  if kind == "none" { return color(child(children(child(Some(f), "gradientFill"), "stop").into_iter().next(), "color"), theme); }
  let front = color(child(pattern, "fgColor"), theme).unwrap_or("#000000".into());
  if kind == "solid" { return Some(front); }
  // Patterns, drawn as the mix of colours they look like from a distance.
  let back = rgb(&color(child(pattern, "bgColor"), theme).unwrap_or("#ffffff".into()));
  let share = match kind { "gray125" => 0.125, "gray0625" => 0.0625, "lightGray" => 0.25, "darkGray" => 0.75, _ => 0.5 };
  let front = rgb(&front);
  Some(hex([0, 1, 2].map(|i| front[i] * share + back[i] * (1.0 - share))))
}

fn read_styles(root: El, theme: &Theme, locale: &str) -> Styles {
  let list = |parts: &str, name: &str| children(child(root, parts), name);
  let codes: HashMap<u32, &str> = list("numFmts", "numFmt").into_iter().filter_map(|f| Some((num(Some(f), "numFmtId")? as u32, f.attr("formatCode")?))).collect();
  let mut fonts: Vec<Rc<CellFont>> = list("fonts", "font").into_iter().map(|f| Rc::new(read_font(Some(f), theme))).collect();
  if fonts.is_empty() { fonts.push(Rc::new(read_font(None, theme))); }
  let fills: Vec<Option<String>> = list("fills", "fill").into_iter().map(|f| read_fill(f, theme)).collect();
  let borders: Vec<Rc<Edges>> = list("borders", "border").into_iter().map(|b| {
    let side = |name| {
      let s = child(Some(b), name);
      attr(s, "style").filter(|s| !s.is_empty() && *s != "none").map(|style| Line { style: style.into(), color: color(child(s, "color"), theme).unwrap_or("#000000".into()) })
    };
    let (up, down) = (b.attr("diagonalUp") == Some("1"), b.attr("diagonalDown") == Some("1"));
    Rc::new(Edges { left: side("left").or(side("start")), right: side("right").or(side("end")), top: side("top"), bottom: side("bottom"), diagonal: side("diagonal").filter(|_| up || down).map(|l| (l, up, down)) })
  }).collect();
  let mut formats: Vec<Format> = list("cellXfs", "xf").into_iter().map(|xf| {
    let xf = Some(xf);
    let a = child(xf, "alignment");
    let id = |name| num(xf, name).unwrap_or(0.0) as usize;
    let code = id("numFmtId") as u32;
    Format {
      code: codes.get(&code).map(|c| c.to_string()).or(numfmt::builtin(code, locale)).unwrap_or("General".into()),
      font: fonts.get(id("fontId")).unwrap_or(&fonts[0]).clone(),
      fill: fills.get(id("fillId")).cloned().flatten(),
      border: borders.get(id("borderId")).cloned(),
      horizontal: attr(a, "horizontal").unwrap_or("general").into(),
      vertical: attr(a, "vertical").unwrap_or("bottom").into(),
      wrap: yes(attr(a, "wrapText")),
      indent: num(a, "indent").unwrap_or(0.0),
      rotated: num(a, "textRotation").unwrap_or(0.0) != 0.0,
    }
  }).collect();
  if formats.is_empty() { formats.push(Format { code: "General".into(), font: fonts[0].clone(), fill: None, border: None, horizontal: "general".into(), vertical: "bottom".into(), wrap: false, indent: 0.0, rotated: false }); }
  // The Normal style's font sets the column widths' unit (the first cell style, as Excel keeps it).
  let normal = num(list("cellStyleXfs", "xf").into_iter().next(), "fontId").unwrap_or(0.0) as usize;
  Styles { formats, normal: fonts.get(normal).unwrap_or(&fonts[0]).clone() }
}

/// A string item: its text, and its runs if it's rich.
fn shared_text(si: &Element, theme: &Theme) -> SharedText {
  let runs: Vec<TextRun> = children(Some(si), "r").into_iter().map(|r| TextRun { text: plain_text(r), font: child(Some(r), "rPr").map(|p| Rc::new(read_font(Some(p), theme))) }).collect();
  if runs.is_empty() { return SharedText { text: plain_text(si), runs: None }; }
  SharedText { text: runs.iter().map(|r| r.text.as_str()).collect(), runs: Some(Rc::new(runs)) }
}

/// A string item's text: its t elements (not its phonetic guides), Excel's _x000D_ escapes read.
fn plain_text(el: &Element) -> String {
  let mut out = String::new();
  for c in &el.children {
    let Node::El(c) = c else { continue };
    if c.name == "t" { out += &text_of(Some(c)); } else if c.name == "r" { out += &plain_text(c); }
  }
  let mut at = 0;
  while let Some(i) = out[at..].find("_x").map(|i| i + at) {
    at = i + 2;
    let escaped = out.get(i + 2..i + 7).and_then(|s| s.strip_suffix('_')).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
    if let Some(c) = escaped.and_then(js::parse_hex).and_then(char::from_u32) { out.replace_range(i..i + 7, c.encode_utf8(&mut [0; 4])); at = i + c.len_utf8(); }
  }
  out
}

/// "AB12" as its row and column (both from 1).
fn cell_ref(text: &str) -> Option<(u32, u32)> {
  let text = text.replace('$', "");
  let split = text.find(|c: char| !c.is_ascii_alphabetic())?;
  let c = column(&text[..split])?;
  Some((text[split..].parse().ok()?, c))
}
fn column(letters: &str) -> Option<u32> {
  if letters.is_empty() || letters.len() > 4 || !letters.bytes().all(|b| b.is_ascii_alphabetic()) { return None; }
  Some(letters.bytes().fold(0, |c, b| c * 26 + (b.to_ascii_uppercase() - 64) as u32))
}
fn column_name(c: u32) -> String {
  let (mut s, mut k) = (String::new(), c);
  while k > 0 { s.insert(0, char::from(b'A' + ((k - 1) % 26) as u8)); k = (k - 1) / 26; }
  s
}

/// A range "A1:D20" (or a whole column "A:B", or a whole row "1:3").
fn range(text: &str) -> Option<Range> {
  let t = text.replace('$', "");
  let t = t.rsplit('!').next()?.trim();
  let (a, b) = t.split_once(':').unwrap_or((t, t));
  if let (Some(c1), Some(c2)) = (column(a), column(b)) { return Some(Range { r1: 1, c1, r2: u32::MAX, c2 }); }
  if let (Ok(r1), Ok(r2)) = (a.parse(), b.parse()) { return Some(Range { r1, c1: 1, r2, c2: u32::MAX }); }
  let (p, q) = (cell_ref(a)?, cell_ref(b)?);
  Some(Range { r1: p.0.min(q.0), c1: p.1.min(q.1), r2: p.0.max(q.0), c2: p.1.max(q.1) })
}

fn read_sheet(ws: &Element, theme: &Theme, strings: &[SharedText], report: &Report) -> Sheet {
  let ws = Some(ws);
  let usual = child(ws, "sheetFormatPr");
  let index = |el: &Element, name| num(Some(el), name).map(|n| n as usize);
  let cols = children(child(ws, "cols"), "col").into_iter().filter_map(|c| Some(Col { min: index(c, "min")? as u32, max: index(c, "max")? as u32, width: num(Some(c), "width"), hidden: yes(c.attr("hidden")), style: index(c, "style") })).collect();
  let mut rows = HashMap::new();
  let mut cells = BTreeMap::new();
  let (mut max_r, mut max_c) = (0, 0);
  for row in children(child(ws, "sheetData"), "row") {
    let r = index(row, "r").map_or(max_r + 1, |r| r as u32);
    if r > MOST_ROWS { break; }
    rows.insert(r, Row { height: num(Some(row), "ht"), hidden: yes(row.attr("hidden")), style: index(row, "s").filter(|_| row.attr("customFormat") == Some("1")) });
    max_r = max_r.max(r);
    let mut col = 0;
    for c in children(Some(row), "c") {
      let Some((r, at)) = c.attr("r").map_or(Some((r, col + 1)), cell_ref).filter(|(r, c)| *r <= MOST_ROWS && *c <= MOST_COLS) else { continue };
      col = at;
      let raw = child(Some(c), "v").map(|v| text_of(Some(v)));
      let mut runs = None;
      let value = match c.attr("t").unwrap_or("n") {
        "s" => { let item = raw.as_deref().and_then(|i| strings.get(i.trim().parse::<usize>().ok()?)).cloned(); runs = item.as_ref().and_then(|i| i.runs.clone()); Some(Value::Text(item.map(|i| i.text).unwrap_or_default())) }
        "inlineStr" => { let item = child(Some(c), "is").map(|is| shared_text(is, theme)); runs = item.as_ref().and_then(|i| i.runs.clone()); Some(Value::Text(item.map(|i| i.text).unwrap_or_default())) }
        "str" => Some(Value::Text(raw.clone().unwrap_or_default())),
        "b" => Some(Value::Bool(yes(raw.as_deref()))),
        "e" => Some(Value::Error(raw.clone().unwrap_or("#N/A".into()))),
        "d" => raw.as_deref().and_then(iso_to_serial).map(Value::Number),
        _ => raw.as_deref().filter(|v| !v.is_empty()).map(|v| { let n = js::number(v); if n.is_finite() { Value::Number(n) } else { Value::Text(v.into()) } }),
      };
      if raw.is_none() && child(Some(c), "f").is_some() { report.note("Some formulas had no saved result, so their cells are empty."); }
      cells.insert((r, at), Cell { r, c: at, value, runs, style: index(c, "s").unwrap_or(0) });
      max_c = max_c.max(at);
      max_r = max_r.max(r);
    }
  }
  if child(ws, "drawing").is_some() { report.note("Charts, pictures and shapes on sheets aren’t shown yet."); }
  if child(ws, "conditionalFormatting").is_some() { report.note("Conditional formatting isn’t shown yet: cells show their own formatting."); }

  let (setup, margins, options) = (child(ws, "pageSetup"), child(ws, "pageMargins"), child(ws, "printOptions"));
  let margin = |name, usual: f64| num(margins, name).unwrap_or(usual) * 72.0;
  let set = |name, usual: f64| num(setup, name).unwrap_or(usual);
  let (width, height) = paper(setup);
  let breaks = |name| children(child(ws, name), "brk").into_iter().filter_map(|b| index(b, "id")).filter(|n| *n > 0).map(|n| n as u32).collect();
  let hf = child(ws, "headerFooter");
  Sheet {
    name: String::new(), print_area: None, title_rows: None, title_cols: None, links: Vec::new(),
    default_col_width: num(usual, "defaultColWidth"), base_col_width: num(usual, "baseColWidth").unwrap_or(8.0), default_row_height: num(usual, "defaultRowHeight"), custom_height: yes(attr(usual, "customHeight")),
    cols, rows, cells, extent: (max_r, max_c),
    merges: children(child(ws, "mergeCells"), "mergeCell").into_iter().filter_map(|m| range(m.attr("ref")?)).collect(),
    page: Page {
      width, height, scale: set("scale", 100.0),
      fit: yes(attr(child(child(ws, "sheetPr"), "pageSetUpPr"), "fitToPage")).then(|| (set("fitToWidth", 1.0), set("fitToHeight", 1.0))),
      over_then_down: attr(setup, "pageOrder") == Some("overThenDown"),
      first_page: yes(attr(setup, "useFirstPageNumber")).then(|| set("firstPageNumber", 1.0) as i64),
      margins: Margins { left: margin("left", 0.7), right: margin("right", 0.7), top: margin("top", 0.75), bottom: margin("bottom", 0.75), header: margin("header", 0.3), footer: margin("footer", 0.3) },
      grid_lines: yes(attr(options, "gridLines")), headings: yes(attr(options, "headings")), center_h: yes(attr(options, "horizontalCentered")), center_v: yes(attr(options, "verticalCentered")),
      row_breaks: breaks("rowBreaks"), col_breaks: breaks("colBreaks"),
    },
    header_footer: hf.map(|h| HeaderFooter {
      different_first: yes(h.attr("differentFirst")), different_odd_even: yes(h.attr("differentOddEven")),
      scale_with_doc: h.attr("scaleWithDoc").is_none_or(|v| yes(Some(v))), align_with_margins: h.attr("alignWithMargins").is_none_or(|v| yes(Some(v))),
      text: h.elements().map(|e| (e.name.clone(), text_of(Some(e)))).collect(),
    }),
  }
}

/// An ISO date (a cell of type d) as a serial number.
fn iso_to_serial(iso: &str) -> Option<f64> {
  let (date, time) = iso.split_once('T').unwrap_or((iso, ""));
  let mut d = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
  let day = js::days(d.next()??, d.next().flatten().unwrap_or(1), d.next().flatten().unwrap_or(1));
  let (clock, zone) = time.find(['Z', '+', '-']).map_or((time, ""), |i| time.split_at(i));
  let seconds = |t: &str| t.split(':').zip([3600.0, 60.0, 1.0]).map(|(p, k)| p.parse::<f64>().unwrap_or(0.0) * k).sum::<f64>();
  let offset = match zone.chars().next() { Some('+') => -seconds(&zone[1..]), Some('-') => seconds(&zone[1..]), _ => 0.0 };
  Some((day + 25569) as f64 + (seconds(clock) + offset) / 86400.0)
}

// --- Measuring -----------------------------------------------------------------------------------

/// The paper (points) by Excel's number for it, or its own size, the way round it's printed.
fn paper(setup: El) -> (f64, f64) {
  let (w, h) = match num(setup, "paperSize").unwrap_or(1.0) as u32 {
    3 => (792.0, 1224.0), 4 => (1224.0, 792.0), 5 => (612.0, 1008.0), 6 => (396.0, 612.0), 7 => (522.0, 756.0),
    8 => (841.89, 1190.55), 9 | 10 => (595.28, 841.89), 11 => (419.53, 595.28), 12 => (728.5, 1031.81), 13 => (515.91, 728.5),
    14 => (612.0, 936.0), 15 => (609.45, 779.53), 17 => (792.0, 1224.0), 19 => (279.0, 639.0), 20 => (297.0, 684.0), 34 => (498.9, 708.66),
    25 => (1224.0, 1584.0), 26 => (1584.0, 2448.0), 66 => (1190.55, 1683.78), 70 => (297.64, 419.53), _ => (612.0, 792.0),
  };
  let own = |name| {
    let v = attr(setup, name)?;
    let unit = v.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let n: f64 = v[..v.len() - unit.len()].parse().ok()?;
    Some(n * match unit { "" | "mm" => 72.0 / 25.4, "cm" => 72.0 / 2.54, "in" => 72.0, "pt" => 1.0, "pc" | "pi" => 12.0, _ => return None })
  };
  let (w, h) = (own("paperWidth").unwrap_or(w), own("paperHeight").unwrap_or(h));
  if attr(setup, "orientation") == Some("landscape") { (w.max(h), w.min(h)) } else { (w.min(h), w.max(h)) }
}

// Excel for Mac lays a sheet out on a grid of 72 to the inch, so its pixel is a point (Windows
// Excel's is three quarters of one): column widths from the widest digit at that size, each glyph's
// advance a whole pixel, every position rounded to one. (Measured from Excel for Mac's own PDFs.)

/// The widest digit of a font at its size, in whole pixels: Excel's unit for column widths.
fn max_digit_width(font: &CellFont) -> f64 {
  let Some(found) = font_for(&font.look()) else { return 6.0 };
  let widest = (48..58).map(|d| found.font.advance(found.font.glyph(d))).fold(0.0, f64::max);
  js::round(widest / found.font.units() * font.size)
}
/// A font's line (its ascent and descent) at its size, at `dpi`.
fn font_line(font: &CellFont, dpi: f64) -> f64 {
  let size = font.size * dpi / 72.0;
  font_for(&font.look()).map_or(size * 1.22, |f| { let m = line_metrics(&f.font.metrics, size); m.ascent + m.descent })
}
/// The height Windows Excel gives a row for a font (points): its line in whole pixels, plus two.
fn windows_row_height(font: &CellFont) -> f64 { (js::round(font_line(font, 96.0)) + 2.0) * 0.75 }
/// A line of text on Excel for Mac's grid: the font's line, in whole pixels.
fn mac_line(font: &CellFont) -> f64 { (font_line(font, 72.0) - 1e-9).ceil() }
fn ascent_of(font: &CellFont) -> f64 { font_for(&font.look()).map_or(font.size * 0.8, |f| line_metrics(&f.font.metrics, font.size).ascent) }
fn font_descent(font: &CellFont) -> f64 { font_for(&font.look()).map_or(0.0, |f| line_metrics(&f.font.metrics, font.size).descent) }
/// How far text stands above a cell's foot: its font's descent, in whole pixels.
fn descent_of(font: &CellFont) -> f64 { js::round(font_descent(font)) }

/// The room Excel for Mac leaves between a cell's edges and its text.
const PAD_LEFT: f64 = 3.0;
const PAD_RIGHT: f64 = 2.0;
/// Positions on the grid: halves round up.
fn snap(v: f64) -> f64 { (v + 0.5 + 1e-9).floor() }

/// A glyph of a cell's text; `set` is the font of its own it has (a rich text's run), and its colour.
#[derive(Clone)]
struct Glyph { gid: u32, text: String, advance: f64, size: f64, space: bool, font: Arc<Font>, set: Option<(Rc<CellFont>, Option<String>)> }
/// A run's glyphs with whole-pixel advances, as Excel for Mac sets them.
fn shape_grid(text: &str, look: &Look, report: Option<&Report>) -> Vec<Glyph> {
  shape(text, look, report).into_iter().filter_map(|g| Some(Glyph { gid: g.gid, text: g.text, advance: js::round(g.advance), size: g.size, space: g.space, font: g.font?, set: None })).collect()
}
fn width_of(glyphs: &[Glyph]) -> f64 { glyphs.iter().map(|g| g.advance).sum() }

/// A wrapped cell's lines: its text broken at spaces (and at its own line breaks) to `width`.
fn wrap_text(text: &str, font: &CellFont, width: f64) -> Vec<Vec<Glyph>> {
  let mut lines = Vec::new();
  for para in text.split('\n') {
    let mut line: Vec<Glyph> = Vec::new();
    let mut used = 0.0;
    let mut last_space = None;
    for g in shape_grid(para.strip_suffix('\r').unwrap_or(para), &font.look(), None) {
      let space = g.space;
      used += g.advance;
      line.push(g);
      if space { last_space = Some(line.len() - 1); }
      if used > width && line.len() > 1 && !space {
        let carried = line.split_off(last_space.map_or(line.len() - 1, |s| s + 1));
        lines.push(std::mem::replace(&mut line, carried));
        used = width_of(&line);
        last_space = line.iter().position(|g| g.space);
      }
    }
    lines.push(line);
  }
  lines
}

/// A sheet's column widths and row heights, on the grid.
struct Sizes<'s> { sheet: &'s Sheet, styles: &'s Styles, digit: f64, ratio: f64, widths: RefCell<HashMap<u32, f64>>, heights: RefCell<HashMap<u32, f64>> }
impl<'s> Sizes<'s> {
  fn of(sheet: &'s Sheet, book: &'s Book) -> Self {
    let normal = &book.styles.normal;
    // Row heights are kept in points as Windows Excel sizes them; Excel for Mac scales them by its
    // own default row against Windows' (14 to 15 for Calibri 11), to whole pixels.
    Sizes { sheet, styles: &book.styles, digit: max_digit_width(normal), ratio: mac_line(normal) / windows_row_height(normal), widths: RefCell::default(), heights: RefCell::default() }
  }
  fn col(&self, c: u32) -> Option<&'s Col> { self.sheet.cols.iter().find(|x| c >= x.min && c <= x.max) }
  fn width(&self, c: u32) -> f64 {
    *self.widths.borrow_mut().entry(c).or_insert_with(|| {
      let pixels = |w: f64| ((256.0 * w + (128.0 / self.digit).trunc()) / 256.0 * self.digit).trunc();
      match self.col(c) {
        Some(Col { hidden: true, .. }) => 0.0,
        Some(Col { width: Some(w), .. }) => pixels(w.clamp(0.0, WIDEST)),
        _ => self.sheet.default_col_width.map_or(self.sheet.base_col_width.clamp(0.0, WIDEST) * self.digit + 5.0, |w| pixels(w.clamp(0.0, WIDEST))),
      }
    })
  }
  fn height(&self, r: u32) -> f64 {
    if let Some(h) = self.heights.borrow().get(&r) { return *h; }
    let grid = |points: f64| (points.clamp(0.0, TALLEST) * self.ratio + 1e-6).floor();
    let h = match self.sheet.rows.get(&r) {
      Some(Row { hidden: true, .. }) => 0.0,
      Some(Row { height: Some(h), .. }) => grid(*h),
      _ => {
        // A row Excel didn't size: as tall as its tallest font (scaled as above), and its wrapped text.
        let mut h = self.sheet.default_row_height.map_or_else(|| mac_line(&self.styles.normal), grid);
        if !self.sheet.custom_height {
          for cell in self.sheet.row(r).filter(|c| !c.empty()) {
            let format = self.styles.get(cell.style);
            for font in fonts_of(cell, format) { h = h.max(grid(windows_row_height(&font))); }
            if let (true, Some(Value::Text(text))) = (format.wrap, &cell.value) {
              h = h.max(wrap_text(text, &format.font, self.width(cell.c) - PAD_LEFT - PAD_RIGHT).len() as f64 * mac_line(&format.font) + 1.0);
            }
          }
        }
        h
      }
    };
    self.heights.borrow_mut().insert(r, h);
    h
  }
}
fn fonts_of(cell: &Cell, format: &Format) -> Vec<Rc<CellFont>> {
  cell.runs.as_ref().map_or_else(|| vec![format.font.clone()], |runs| runs.iter().map(|r| r.font.as_ref().unwrap_or(&format.font).clone()).collect())
}
impl Sheet {
  fn row(&self, r: u32) -> impl Iterator<Item = &Cell> { self.cells.range((r, 0)..=(r, u32::MAX)).map(|(_, c)| c) }
  fn merge(&self, r: u32, c: u32) -> Option<&Range> { self.merges.iter().find(|g| g.holds(r, c)) }
  fn empty(&self, r: u32, c: u32) -> bool { self.cells.get(&(r, c)).is_none_or(Cell::empty) && self.merge(r, c).is_none() }
}

// --- Printing ------------------------------------------------------------------------------------

struct Printer<'b> { sheet: &'b Sheet, book: &'b Book, report: &'b Report, sizes: Sizes<'b> }
/// A page's rows and columns, and where each starts.
struct Grid<'g> { rows: &'g [u32], cols: &'g [u32], x0: f64, y0: f64, xs: HashMap<u32, f64>, ys: HashMap<u32, f64>, right: f64, bottom: f64, heading_w: f64, heading_h: f64, page_right: f64, scale: f64 }
struct Box_ { x: f64, y: f64, w: f64, h: f64 }

/// Splits rows (or columns) into pages: as many as fit in `room`, breaking early at a manual break
/// (after the row or column it names), at least one a page.
fn bands(items: &[u32], size: impl Fn(u32) -> f64, room: f64, breaks: &[u32], first_extra: f64) -> Vec<Vec<u32>> {
  let mut out: Vec<Vec<u32>> = Vec::new();
  let mut current = Vec::new();
  let mut used = 0.0;
  for &it in items {
    let s = size(it);
    // The first page's print titles are among its own rows, so it has their room as well.
    if !current.is_empty() && used + s > room + if out.is_empty() { first_extra } else { 0.0 } + 0.01 { out.push(std::mem::take(&mut current)); used = 0.0; }
    current.push(it);
    used += s;
    if breaks.contains(&it) { out.push(std::mem::take(&mut current)); used = 0.0; }
  }
  if !current.is_empty() { out.push(current); }
  out
}

impl Printer<'_> {
  /// What a sheet prints: its print area, or from its first cell to the last with something to show
  /// (a value, a fill, borders).
  fn range(&self) -> Option<Range> {
    let sheet = self.sheet;
    if let Some(a) = sheet.print_area { return Some(Range { r2: a.r2.min(sheet.extent.0.max(1)), c2: a.c2.min(sheet.extent.1.max(1)), ..a }); }
    let (mut r2, mut c2) = (0, 0);
    for cell in sheet.cells.values() {
      let f = self.book.styles.get(cell.style);
      if cell.empty() && f.fill.is_none() && !f.border.as_ref().is_some_and(|b| [&b.left, &b.right, &b.top, &b.bottom].into_iter().any(Option::is_some)) { continue; }
      r2 = r2.max(cell.r);
      c2 = c2.max(cell.c);
    }
    for m in &sheet.merges { if sheet.cells.contains_key(&(m.r1, m.c1)) { r2 = r2.max(m.r2.min(sheet.extent.0)); c2 = c2.max(m.c2.min(sheet.extent.1)); } }
    (r2 > 0).then_some(Range { r1: 1, c1: 1, r2, c2 })
  }

  fn print(&self, pdf: &mut Pdf) {
    let (sheet, page) = (self.sheet, &self.sheet.page);
    let (width, height) = (|c| self.sizes.width(c), |r| self.sizes.height(r));
    let Some(range) = self.range() else { return };
    let m = &page.margins;
    let area = (page.width - m.left - m.right, page.height - m.top - m.bottom);
    let rows: Vec<u32> = (range.r1..=range.r2).filter(|r| height(*r) > 0.0).collect();
    let cols: Vec<u32> = (range.c1..=range.c2).filter(|c| width(*c) > 0.0).collect();
    if rows.is_empty() || cols.is_empty() { return; }
    let among = |list: &[u32], span: Option<(u32, u32)>| -> Vec<u32> { span.map(|(a, b)| list.iter().copied().filter(|r| (a..=b).contains(r)).collect()).unwrap_or_default() };
    let (title_rows, title_cols) = (among(&rows, sheet.title_rows), among(&cols, sheet.title_cols));
    let normal = &self.book.styles.normal;
    let (heading_w, heading_h) = if page.headings { (range.r2.to_string().len().max(3) as f64 * max_digit_width(normal) + 8.0, mac_line(normal)) } else { (0.0, 0.0) };
    let (across, down) = (|l: &[u32]| l.iter().map(|c| width(*c)).sum::<f64>(), |l: &[u32]| l.iter().map(|r| height(*r)).sum::<f64>());
    let (title_w, title_h) = (across(&title_cols), down(&title_rows));

    // The scale: as set, or the largest that fits the sheet on so many pages across and down.
    let col_bands = |scale: f64, breaks: &[u32]| bands(&cols, width, area.0 / scale - heading_w - title_w, breaks, title_w);
    let row_bands = |scale: f64, breaks: &[u32]| bands(&rows, height, area.1 / scale - heading_h - title_h, breaks, title_h);
    let mut scale = (page.scale / 100.0).clamp(0.1, 4.0);
    if let Some((wide, tall)) = page.fit {
      let mut s = 1.0f64;
      if wide > 0.0 { s = s.min(area.0 * wide / (across(&cols) + heading_w)); }
      if tall > 0.0 { s = s.min(area.1 * tall / (down(&rows) + heading_h)); }
      scale = ((s * 100.0 + 1e-9).floor() / 100.0).max(0.1);
      // Fitted across several pages, a page may not hold its share exactly: shrink until it does.
      for _ in 0..90 {
        if (wide <= 0.0 || col_bands(scale, &[]).len() as f64 <= wide) && (tall <= 0.0 || row_bands(scale, &[]).len() as f64 <= tall) { break; }
        scale = (scale - 0.01).max(0.1);
      }
    }
    let breaks = |b: &'_ [u32]| if page.fit.is_some() { Vec::new() } else { b.to_vec() };
    let (cb, rb) = (col_bands(scale, &breaks(&page.col_breaks)), row_bands(scale, &breaks(&page.row_breaks)));
    let order: Vec<(&Vec<u32>, &Vec<u32>)> = if page.over_then_down { rb.iter().flat_map(|r| cb.iter().map(move |c| (r, c))).collect() } else { cb.iter().flat_map(|c| rb.iter().map(move |r| (r, c))).collect() };

    let first = page.first_page.unwrap_or(1);
    for (i, (rb, cb)) in order.iter().enumerate() {
      let out = pdf.add_page(page.width, page.height);
      if i == 0 { pdf.bookmark(&sheet.name, out, 0.0, 0); }
      let with = |titles: &[u32], band: &[u32]| -> Vec<u32> { titles.iter().filter(|r| !band.contains(r) && **r < band[0]).chain(band).copied().collect() };
      let (rows, cols) = (with(&title_rows, rb), with(&title_cols, cb));
      // Everything is laid out at the sheet's own size, from the page's top left, and scaled into
      // place; the grid starts at the margins rounded down.
      let (mut x0, mut y0) = (m.left / scale, m.top / scale);
      if page.center_h { x0 += (area.0 / scale - (across(&cols) + heading_w)) / 2.0; }
      if page.center_v { y0 += (area.1 / scale - (down(&rows) + heading_h)) / 2.0; }
      let (x0, y0) = ((x0 + 1e-6).floor(), (y0 + 1e-6).floor());
      let place = |list: &[u32], from: f64, size: &dyn Fn(u32) -> f64| { let mut at = from; let map = list.iter().map(|&k| { let here = at; at += size(k); (k, here) }).collect::<HashMap<_, _>>(); (map, at) };
      let (xs, right) = place(&cols, x0 + heading_w, &width);
      let (ys, bottom) = place(&rows, y0 + heading_h, &height);
      pdf.raw(out, format!("q {} 0 0 {} 0 {} cm", fmt(scale), fmt(scale), fmt(page.height - scale * page.height)));
      self.cells(pdf, out, &Grid { rows: &rows, cols: &cols, x0, y0, xs, ys, right, bottom, heading_w, heading_h, page_right: x0 + area.0 / scale, scale });
      pdf.unclip(out);
      self.header_footer(pdf, out, first + i as i64, first + order.len() as i64 - 1, i == 0, scale);
    }
  }

  /// A cell's format: its own, else its row's, else its column's.
  fn format_at(&self, r: u32, c: u32) -> Option<&Format> {
    let formats = &self.book.styles;
    if let Some(cell) = self.sheet.cells.get(&(r, c)) { return Some(formats.get(cell.style)); }
    let style = self.sheet.rows.get(&r).and_then(|r| r.style).or_else(|| self.sizes.col(c).and_then(|c| c.style))?;
    formats.formats.get(style)
  }

  fn cells(&self, pdf: &mut Pdf, out: usize, g: &Grid) {
    let sheet = self.sheet;
    let (width, height) = (|c| self.sizes.width(c), |r| self.sizes.height(r));
    for r in g.rows { for c in g.cols {
      if let Some(fill) = self.format_at(*r, *c).and_then(|f| f.fill.as_ref()) { pdf.rect(out, g.xs[c], g.ys[r], width(*c), height(*r), &Paint::fill(fill)); }
    } }
    // Gridlines (when the sheet prints them): a pixel's line after each edge (below it, or to its
    // right), as Excel for Mac draws them.
    if sheet.page.grid_lines {
      let (left, top) = (g.x0 + g.heading_w, g.y0 + g.heading_h);
      for y in g.rows.iter().map(|r| g.ys[r]).chain([g.bottom]) { pdf.rect(out, left, y, g.right + 1.0 - g.x0 - g.heading_w, 1.0, &Paint::fill("#000000")); }
      for x in g.cols.iter().map(|c| g.xs[c]).chain([g.right]) { pdf.rect(out, x, top, 1.0, g.bottom + 1.0 - g.y0 - g.heading_h, &Paint::fill("#000000")); }
    }
    if sheet.page.headings { self.headings(pdf, out, g); }

    for r in g.rows.iter().copied() {
      // The largest descent of the row's bottom-aligned, single-line text (the baseline they share).
      let mut row_descent: Option<f64> = None;
      for (k, c) in g.cols.iter().copied().enumerate() {
        let merge = sheet.merge(r, c);
        if let Some(m) = merge.filter(|m| (m.r1, m.c1) != (r, c)) {
          // The merged area's text is drawn by its first cell, or here if that's on another page.
          let first_here = g.ys.contains_key(&m.r1) && g.xs.contains_key(&m.c1);
          if first_here || g.rows.iter().find(|x| **x >= m.r1) != Some(&r) || g.cols.iter().find(|x| **x >= m.c1) != Some(&c) { continue; }
        }
        let Some(cell) = sheet.cells.get(&merge.map_or((r, c), |m| (m.r1, m.c1))).filter(|c| !c.empty()) else { continue };
        let format = self.book.styles.get(cell.style);
        let area = match merge {
          // A merged area's box on this page (its parts that are here).
          Some(m) => Box_ { x: g.xs[&c], y: g.ys[&r], w: g.cols.iter().filter(|c| (m.c1..=m.c2).contains(c)).map(|c| width(*c)).sum(), h: g.rows.iter().filter(|r| (m.r1..=m.r2).contains(r)).map(|r| height(*r)).sum() },
          None => Box_ { x: g.xs[&c], y: g.ys[&r], w: width(c), h: height(r) },
        };
        // Room to run over: empty cells beside it on this page.
        let mut spill = (area.x, area.x + area.w);
        if merge.is_none() && !format.wrap && matches!(cell.value, Some(Value::Text(_))) {
          let free = g.cols[k + 1..].iter().take_while(|c| sheet.empty(r, **c)).count();
          if let Some(last) = g.cols[k + 1..k + 1 + free].last() { spill.1 = g.xs[last] + width(*last); }
          // Past the last column printed (when the cells beyond are empty), on to the page's edge.
          if k + 1 + free == g.cols.len() && (g.cols[g.cols.len() - 1] + 1..=sheet.extent.1).all(|c| sheet.empty(r, c)) { spill.1 = spill.1.max(g.page_right); }
          if let Some(first) = g.cols[..k].iter().rev().take_while(|c| sheet.empty(r, **c)).last() { spill.0 = g.xs[first]; }
        }
        let descent = if merge.is_some() { 0.0 } else { *row_descent.get_or_insert_with(|| self.row_descent(r)) };
        self.value(pdf, out, cell, format, &area, spill, descent);
        if let Some((_, url)) = sheet.links.iter().find(|(h, _)| h.holds(cell.r, cell.c)) { pdf.link(out, g.scale * area.x, g.scale * area.y, g.scale * area.w, g.scale * area.h, url); }
      }
    }
    self.borders(pdf, out, g);
  }

  fn row_descent(&self, r: u32) -> f64 {
    let mut d = 0.0f64;
    for cell in self.sheet.row(r).filter(|c| !c.empty() && self.sheet.merge(r, c.c).is_none()) {
      let f = self.book.styles.get(cell.style);
      if f.vertical != "bottom" || (f.wrap && matches!(cell.value, Some(Value::Text(_)))) { continue; }
      for font in fonts_of(cell, f) { d = d.max(descent_of(&font)); }
    }
    d
  }

  /// Borders, over everything: each cell's own, and its neighbours' facing ones, the heavier of two.
  fn borders(&self, pdf: &mut Pdf, out: usize, g: &Grid) {
    type Edge<'l> = (&'l Line, f64, f64, f64, f64);
    let mut edges: Vec<Edge> = Vec::new();
    let mut at: HashMap<(bool, u32, u32), usize> = HashMap::new();
    for r in g.rows.iter().copied() {
      for c in g.cols.iter().copied() {
        let Some(b) = self.format_at(r, c).and_then(|f| f.border.as_ref()) else { continue };
        let m = self.sheet.merge(r, c);
        let (x1, y1) = (g.xs[&c], g.ys[&r]);
        let (x2, y2) = (x1 + self.sizes.width(c), y1 + self.sizes.height(r));
        // Inside a merged area, only its outer edges.
        for (line, outer, key, x1, y1, x2, y2) in [
          (&b.top, m.is_none_or(|m| r == m.r1), (true, r, c), x1, y1, x2, y1),
          (&b.bottom, m.is_none_or(|m| r == m.r2), (true, r + 1, c), x1, y2, x2, y2),
          (&b.left, m.is_none_or(|m| c == m.c1), (false, r, c), x1, y1, x1, y2),
          (&b.right, m.is_none_or(|m| c == m.c2), (false, r, c + 1), x2, y1, x2, y2),
        ] {
          let Some(line) = line.as_ref().filter(|_| outer) else { continue };
          match at.get(&key) {
            Some(&i) => if weight(line) >= weight(edges[i].0) { edges[i] = (line, x1, y1, x2, y2); },
            None => { at.insert(key, edges.len()); edges.push((line, x1, y1, x2, y2)); }
          }
        }
        if let Some((line, up, down)) = &b.diagonal {
          if *down { draw_border(pdf, out, line, x1, y1, x2, y2); }
          if *up { draw_border(pdf, out, line, x1, y2, x2, y1); }
        }
      }
    }
    for (line, x1, y1, x2, y2) in edges { draw_border(pdf, out, line, x1, y1, x2, y2); }
  }

  fn headings(&self, pdf: &mut Pdf, out: usize, g: &Grid) {
    let normal = &self.book.styles.normal;
    let look = Look { family: normal.family.clone(), size: normal.size, ..Default::default() };
    let rule = |pdf: &mut Pdf, x1, y1, x2, y2| pdf.line(out, x1, y1, x2, y2, "#000000", 0.25, None);
    for c in g.cols {
      let glyphs = shape_grid(&column_name(*c), &look, None);
      draw_text(pdf, out, &glyphs, snap(g.xs[c] + (self.sizes.width(*c) - width_of(&glyphs)) / 2.0), g.y0 + g.heading_h - 3.0, "#000000", None);
      rule(pdf, g.xs[c], g.y0, g.xs[c], g.y0 + g.heading_h);
    }
    for r in g.rows {
      let glyphs = shape_grid(&r.to_string(), &look, None);
      draw_text(pdf, out, &glyphs, snap(g.x0 + (g.heading_w - width_of(&glyphs)) / 2.0), g.ys[r] + self.sizes.height(*r) - 3.0, "#000000", None);
      rule(pdf, g.x0, g.ys[r], g.x0 + g.heading_w, g.ys[r]);
    }
    rule(pdf, g.x0, g.y0 + g.heading_h, g.right, g.y0 + g.heading_h);
    rule(pdf, g.x0 + g.heading_w, g.y0, g.x0 + g.heading_w, g.bottom);
    pdf.rect(out, g.x0, g.y0, g.right - g.x0, g.bottom - g.y0, &Paint::stroke("#000000", 0.25));
  }

  // --- Cells ---

  #[allow(clippy::too_many_arguments)]
  fn value(&self, pdf: &mut Pdf, out: usize, cell: &Cell, format: &Format, area: &Box_, spill: (f64, f64), row_descent: f64) {
    let Some(value) = &cell.value else { return };
    let is_number = matches!(value, Value::Number(_));
    let font = &format.font;
    let look = font.look();
    let horizontal = match format.horizontal.as_str() {
      "general" => match value { Value::Number(_) => "right", Value::Text(_) => "left", _ => "center" },
      "center" | "centerContinuous" => "center",
      "right" => "right",
      _ => "left",
    };
    let inner = area.w - PAD_LEFT - PAD_RIGHT;
    let indent = format.indent * self.sizes.digit;
    if format.rotated { self.report.note("Rotated text in cells is shown level."); }

    // The text, by the number format, in the colour the format sets if it does.
    let fits = |text: &str| width_of(&shape_grid(text, &look, None)) <= inner - indent + 0.01;
    let (parts, set) = numfmt::format(value, &format.code, Options { date1904: self.book.date1904, fits: if is_number { Some(&fits) } else { None } });
    let color = set.unwrap_or(&font.color);
    let middle = matches!(format.vertical.as_str(), "center" | "distributed" | "justify");

    if format.wrap && !is_number {
      let mut lines = wrap_text(&parts.iter().map(|p| p.text.as_str()).collect::<String>(), font, inner - indent);
      let line_h = mac_line(font);
      let block = lines.len() as f64 * line_h;
      let top = if format.vertical == "top" { area.y } else if middle { area.y + (area.h - block) / 2.0 } else { area.y + area.h - block };
      let ascent = ascent_of(font);
      pdf.clip(out, area.x, area.y, area.w, area.h);
      for (i, line) in lines.iter_mut().enumerate() {
        while line.last().is_some_and(|g| g.space) { line.pop(); }
        let w = width_of(line);
        // Wrapped lines keep a pixel more clear on the right than a single line does.
        let x = match horizontal { "right" => area.x + area.w - PAD_RIGHT - 1.0 - indent - w, "center" => (area.x + PAD_LEFT + area.x + area.w - PAD_RIGHT - 1.0 - w) / 2.0, _ => area.x + PAD_LEFT + indent };
        draw_text(pdf, out, line, snap(x), snap(top + i as f64 * line_h + 1.0 + ascent), color, Some(font));
      }
      pdf.unclip(out);
      return;
    }

    // One line: hidden parts take room, a fill repeats to fill the cell.
    let rich = cell.runs.as_ref().filter(|_| parts.len() == 1);
    let mut pieces: Vec<(Vec<Glyph>, bool)> = Vec::new(); // each with whether it's hidden
    let mut fill = None;
    for p in &parts {
      if p.fill { fill.get_or_insert(pieces.len()); }
      let glyphs = match rich {
        Some(runs) => runs.iter().flat_map(|run| {
          let own = run.font.as_ref().unwrap_or(font);
          shape_grid(&run.text, &own.look(), Some(self.report)).into_iter().map(|g| Glyph { set: Some((own.clone(), Some(own.color.clone()))), ..g })
        }).collect(),
        None => shape_grid(&p.text, &look, Some(self.report)),
      };
      pieces.push((glyphs, p.hidden));
    }
    let text_width: f64 = pieces.iter().enumerate().filter(|(i, _)| !parts[*i].fill).map(|(_, p)| width_of(&p.0)).sum();
    if is_number && text_width > inner - indent + 0.01 && !format.code.trim().eq_ignore_ascii_case("general") {
      // A number too wide for its cell: #s across it.
      let hash = shape_grid("#", &look, None);
      let count = (inner / hash.first().map_or(5.0, |h| h.advance.max(1.0))).floor().max(1.0);
      pieces = vec![(hash.into_iter().cycle().take(count as usize).collect(), false)];
    } else if let Some(at) = fill {
      let unit = width_of(&pieces[at].0).max(1.0);
      let count = ((inner - indent - text_width).max(0.0) / unit).floor() as usize * pieces[at].0.len();
      pieces[at].0 = std::mem::take(&mut pieces[at].0).into_iter().cycle().take(count).collect();
    }
    let total: f64 = pieces.iter().map(|p| width_of(&p.0)).sum();
    let x = snap(match horizontal { "right" => area.x + area.w - PAD_RIGHT - indent - total, "center" => (area.x + PAD_LEFT + area.x + area.w - PAD_RIGHT - total) / 2.0, _ => area.x + PAD_LEFT + indent });
    // Bottom-aligned text in a row shares one baseline: the row's largest descent above its foot.
    let own = rich.into_iter().flat_map(|r| r.iter()).filter_map(|r| r.font.as_deref()).map(font_descent).fold(font_descent(font), f64::max);
    let descent = js::round(own).max(row_descent);
    let ascent = ascent_of(font);
    let baseline = snap(if format.vertical == "top" { area.y + 1.0 + ascent } else if middle { area.y + (area.h + ascent - descent) / 2.0 } else { area.y + area.h - descent });
    // Text that doesn't fit runs over empty neighbours, and is cut off at the first that isn't.
    pdf.clip(out, area.x.min(spill.0), area.y, (area.x + area.w).max(spill.1) - area.x.min(spill.0), area.h);
    let mut at = x;
    for (glyphs, hidden) in &pieces {
      if !hidden { draw_text(pdf, out, glyphs, at, baseline, color, Some(font)); }
      at += width_of(glyphs);
    }
    pdf.unclip(out);
  }

  // --- Headers and footers ---

  fn header_footer(&self, pdf: &mut Pdf, out: usize, number: i64, total: i64, first: bool, scale: f64) {
    let Some(hf) = &self.sheet.header_footer else { return };
    let page = &self.sheet.page;
    let which = if first && hf.different_first { "first" } else if hf.different_odd_even && number % 2 == 0 { "even" } else { "odd" };
    let k = if hf.scale_with_doc { scale } else { 1.0 };
    let (left, right) = if hf.align_with_margins { (page.margins.left, page.width - page.margins.right) } else { (0.7 * 72.0, page.width - 0.7 * 72.0) };
    let normal = &self.book.styles.normal;
    for place in ["Header", "Footer"] {
      let Some(text) = hf.text.get(&format!("{which}{place}")).filter(|t| !t.is_empty()) else { continue };
      let sections = self.sections(text, number, total, k);
      for (align, runs) in sections.iter().enumerate().filter(|(_, r)| !r.is_empty()) {
        // Each line as tall as its biggest font's line on the grid; a header from its margin down, a
        // footer from its margin up.
        let mut lines: Vec<Vec<(&str, &Rc<CellFont>)>> = vec![Vec::new()];
        for (text, font) in runs {
          for (i, part) in text.split('\n').enumerate() {
            if i > 0 { lines.push(Vec::new()); }
            let part = part.strip_suffix('\r').unwrap_or(part);
            if !part.is_empty() { lines.last_mut().expect("a line").push((part, font)); }
          }
        }
        let scaled = CellFont { size: normal.size * k, ..(**normal).clone() };
        let heights: Vec<f64> = lines.iter().map(|l| l.iter().map(|r| mac_line(r.1)).reduce(f64::max).unwrap_or_else(|| mac_line(&scaled))).collect();
        let mut top = if place == "Header" { page.margins.header } else { page.height - page.margins.footer - heights.iter().sum::<f64>() };
        for (line, height) in lines.iter().zip(heights) {
          let glyphs: Vec<Glyph> = line.iter().flat_map(|(text, font)| shape_grid(text, &font.look(), Some(self.report)).into_iter().map(|g| Glyph { set: Some(((*font).clone(), Some(font.color.clone()))), ..g })).collect();
          let w = width_of(&glyphs);
          let x = match align { 0 => left.ceil(), 1 => ((left + right - w) / 2.0).floor(), _ => snap(right - w) };
          let ascent = line.iter().map(|r| ascent_of(r.1)).fold(0.0, f64::max);
          draw_text(pdf, out, &glyphs, x, snap(top + height - 1.0 - (height - ascent) + if place == "Header" { 1.0 } else { 0.0 }), "#000000", None);
          top += height;
        }
      }
    }
  }

  /// A header's left, centre and right: &L, &C and &R, with &P (page), &N (pages), &D, &T, &F, &A
  /// (sheet), &"font,style", &nn (size), &B, &I, &U, &S, &K (colour), &&. Sizes times `k`.
  fn sections(&self, text: &str, number: i64, total: i64, k: f64) -> [Vec<(String, Rc<CellFont>)>; 3] {
    let mut out: [Vec<(String, Rc<CellFont>)>; 3] = Default::default();
    let normal = &self.book.styles.normal;
    let mut font = CellFont { family: normal.family.clone(), size: normal.size * k, bold: false, italic: false, strike: false, underline: None, script: None, color: "#000000".into() };
    let mut side = 1;
    let mut rest = text;
    while !rest.is_empty() {
      let Some(after) = rest.strip_prefix('&') else {
        let end = rest.find('&').unwrap_or(rest.len());
        out[side].push((rest[..end].into(), Rc::new(font.clone())));
        rest = &rest[end..];
        continue;
      };
      let Some(code) = after.chars().next() else { break };
      rest = &after[code.len_utf8()..];
      let mut push = |text: String| if !text.is_empty() { out[side].push((text, Rc::new(font.clone()))) };
      match code {
        '&' => push("&".into()),
        'P' => push(number.to_string()),
        'N' => push(total.to_string()),
        'A' => push(self.sheet.name.clone()),
        'F' => push(self.book.name.clone()),
        'D' | 'T' => {
          let code = if code == 'D' { numfmt::short_date(&self.book.locale) } else { "hh:mm" };
          push(numfmt::format(&Value::Number(now()), code, Options::default()).0.into_iter().map(|p| p.text).collect());
        }
        'L' => side = 0,
        'C' => side = 1,
        'R' => side = 2,
        '"' => {
          let (name, after) = rest.split_once('"').unwrap_or((rest, ""));
          let (family, style) = name.split_once(',').unwrap_or((name, ""));
          if !matches!(family, "" | "-") { font.family = family.into(); }
          let style = style.to_lowercase();
          font.bold = style.contains("bold");
          font.italic = style.contains("italic") || style.contains("oblique");
          rest = after;
        }
        '0'..='9' => {
          let n = after.bytes().take_while(u8::is_ascii_digit).count();
          font.size = after[..n].parse().unwrap_or(normal.size) * k;
          rest = &after[n..];
        }
        'K' => if let Some(value) = rest.get(..6) {
          font.color = if value.bytes().all(|b| b.is_ascii_hexdigit()) { format!("#{value}") } else { "#000000".into() };
          rest = &rest[6..];
        },
        'B' => font.bold = !font.bold,
        'I' => font.italic = !font.italic,
        'U' | 'E' => font.underline = if font.underline.is_some() { None } else { Some("single".into()) },
        'S' => font.strike = !font.strike,
        _ => {}
      }
    }
    out
  }
}

/// This Mac's date and time now, as a serial number.
fn now() -> f64 {
  #[repr(C)]
  struct Tm { sec: i32, min: i32, hour: i32, mday: i32, mon: i32, year: i32, wday: i32, yday: i32, isdst: i32, gmtoff: i64, zone: *const u8 }
  extern "C" { fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm; }
  let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
  let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 0, mon: 0, year: 0, wday: 0, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
  // SAFETY: both pointers are to values of the C library's own layout, alive for the call.
  unsafe { localtime_r(&seconds, &mut tm) };
  (seconds + tm.gmtoff) as f64 / 86400.0 + 25569.0
}

fn weight(line: &Line) -> u8 {
  match line.style.as_str() { "hair" => 1, "dotted" => 2, "dashDotDot" => 3, "dashDot" => 4, "dashed" => 5, "mediumDashDotDot" => 7, "slantDashDot" => 8, "mediumDashDot" => 9, "mediumDashed" => 10, "medium" => 11, "thick" => 12, "double" => 13, _ => 6 }
}

/// A border along a cell's edge, in Excel for Mac's whole pixels (each a point), as it draws them:
/// thin, the pixel after the edge (below it, or to its right); medium two, and thick three, spread
/// either side of it; double, the pixels before and after it; dashes and dots as runs of pixels.
fn draw_border(pdf: &mut Pdf, out: usize, line: &Line, x1: f64, y1: f64, x2: f64, y2: f64) {
  let offsets: &[f64] = match line.style.as_str() { "medium" | "mediumDashed" | "mediumDashDot" | "mediumDashDotDot" | "slantDashDot" => &[-1.0, 0.0], "thick" => &[-1.0, 0.0, 1.0], "double" => &[-1.0, 1.0], _ => &[0.0] };
  let dash: &[f64] = match line.style.as_str() {
    "hair" | "dotted" => &[1.0, 1.0], "dashed" => &[3.0, 1.0], "dashDot" => &[8.0, 3.0, 3.0, 3.0], "dashDotDot" => &[8.0, 3.0, 3.0, 3.0, 3.0, 3.0],
    "mediumDashed" => &[9.0, 3.0], "mediumDashDot" => &[9.0, 3.0, 3.0, 3.0], "mediumDashDotDot" => &[9.0, 3.0, 3.0, 3.0, 3.0, 3.0], "slantDashDot" => &[10.0, 2.0, 4.0, 2.0], _ => &[],
  };
  // Diagonals are lines.
  if x1 != x2 && y1 != y2 { return pdf.line(out, x1, y1, x2, y2, &line.color, offsets.len() as f64, Some(dash).filter(|d| !d.is_empty())); }
  let horizontal = y1 == y2;
  let length = if horizontal { x2 - x1 } else { y2 - y1 } + 1.0;
  let mut segments = Vec::new();
  if dash.is_empty() { segments.push((0.0, length)); }
  let mut at = 0.0;
  for (i, run) in dash.iter().cycle().enumerate() {
    if at >= length { break; }
    if i % 2 == 0 { segments.push((at, run.min(length - at))); }
    at += run;
  }
  for k in offsets { for (from, len) in &segments {
    if horizontal { pdf.rect(out, x1 + from, y1 + k, *len, 1.0, &Paint::fill(&line.color)); } else { pdf.rect(out, x1 + k, y1 + from, 1.0, *len, &Paint::fill(&line.color)); }
  } }
}

/// Glyphs on a baseline, in runs of the same font and colour, with the font's underline and
/// strikethrough. `font` is the font of glyphs with none of their own.
fn draw_text(pdf: &mut Pdf, out: usize, glyphs: &[Glyph], x: f64, baseline: f64, color: &str, font: Option<&Rc<CellFont>>) {
  let mut x = x;
  let same = |a: &Glyph, b: &Glyph| Arc::ptr_eq(&a.font, &b.font) && a.size == b.size && match (&a.set, &b.set) { (Some(a), Some(b)) => Rc::ptr_eq(&a.0, &b.0) && a.1 == b.1, (None, None) => true, _ => false };
  for run in glyphs.chunk_by(same) {
    let first = &run[0];
    let f = first.set.as_ref().map(|s| &s.0).or(font);
    let color = first.set.as_ref().and_then(|s| s.1.as_deref()).unwrap_or(color);
    let width = width_of(run);
    let size = f.map_or(first.size, |f| f.size);
    let rise = match f.and_then(|f| f.script) { Some(Script::Super) => size * 0.33, Some(Script::Sub) => -size * 0.14, None => 0.0 };
    let placed: Vec<Placed> = run.iter().map(|g| Placed { gid: g.gid, text: g.text.clone(), advance: g.advance }).collect();
    pdf.glyphs(out, &first.font, first.size, x, baseline - rise, &placed, &TextLook { color, ..Default::default() });
    let thin = (size / 18.0).max(0.5);
    let mut rule = |y: f64| pdf.line(out, x, y, x + width, y, color, thin, None);
    if let Some(kind) = f.and_then(|f| f.underline.as_deref()).filter(|u| *u != "none") {
      rule(baseline + size * 0.12);
      if kind.starts_with("double") { rule(baseline + size * 0.12 + 2.0 * thin); }
    }
    if f.is_some_and(|f| f.strike) { rule(baseline - size * 0.28); }
    x += width;
  }
}
