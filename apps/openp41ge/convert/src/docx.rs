//! Word documents (.docx, Office Open XML) into the flow engine's model, as Word lays them out:
//! styles with their inheritance and the document's defaults, the theme's fonts and colours,
//! paragraph and character formatting, numbered and bulleted lists, sections (page size, margins,
//! columns, headers and footers), tables (from the column grid Word saves), pictures inline and
//! floating, hyperlinks, fields (page numbers), footnotes. Tracked changes are shown accepted;
//! comments aren't drawn. What isn't shown is reported.
//!
//! Units: Word keeps lengths in twentieths of a point (twips), font sizes in half points, border
//! widths in eighths of a point, and drawings in EMUs (12700 to a point).
use crate::{flow::*, image, js, office::{read_theme, theme_color, Package, Rels, Theme}, xml::{attr, child, children, descendants, elements, num, text_of, Element}, Report};
use std::{cell::{Cell, RefCell}, collections::HashMap, rc::Rc};

const TW: f64 = 1.0 / 20.0; // twips → points
const EMU: f64 = 1.0 / 12700.0; // EMUs → points

type El<'a> = Option<&'a Element>;

/// What the whole document shares.
struct Shared<'a> {
  package: &'a Package, styles: Styles<'a>, numbering: Numbering<'a>, theme: &'a Theme, report: &'a Report,
  shrink_spaces: bool,
  counters: RefCell<HashMap<String, Counter>>,
  tracked_changes: Cell<bool>,
  footnote_order: RefCell<Vec<String>>,
}
/// Where in it is being read: the part's relationships, the footnote, the table's styles.
#[derive(Clone)]
struct Ctx<'a> { doc: &'a Shared<'a>, rels: &'a Rels, footnote: Option<&'a str>, table_para: Vec<&'a Element>, table_run: Vec<&'a Element> }

pub fn to_pdf(bytes: &[u8], title: Option<String>, report: &Report) -> Result<(Vec<u8>, usize), String> { Ok(render(read(bytes, title, report)?, report)) }

fn read(bytes: &[u8], title: Option<String>, report: &Report) -> Result<Document, String> {
  let package = Package::open(bytes)?;
  let main = package.main("word/document.xml")?;
  let document = package.part(&main)?.ok_or("The Word document is damaged: it has no main part.")?;
  let rels = package.rels(&main)?;
  let target = |kind: &str| rels.values().find(|r| r.kind == kind).map(|r| r.target.clone());
  let part = |kind: &str, usual: &str| package.part(&target(kind).unwrap_or(usual.into()));
  let theme = read_theme(part("theme", "word/theme/theme1.xml")?.as_deref());
  let settings = part("settings", "word/settings.xml")?;
  let settings = settings.as_deref();
  let (styles, numbering) = (part("styles", "word/styles.xml")?, part("numbering", "word/numbering.xml")?);
  let styles = read_styles(styles.as_deref());
  let lang = attr(child(styles.default_run, "w:lang"), "w:val").map(String::from);
  // Word 2013 and later (compatibility mode 15) squeeze a justified line's spaces to fit a word more.
  let compat = descendants(settings, "w:compatSetting").into_iter().find(|c| c.attr("w:name") == Some("compatibilityMode"));
  let shared = Shared {
    package: &package, styles, numbering: read_numbering(numbering.as_deref()), theme: &theme, report,
    shrink_spaces: num(compat, "w:val").unwrap_or(0.0) >= 15.0,
    counters: RefCell::default(), tracked_changes: Cell::new(false), footnote_order: RefCell::default(),
  };
  let ctx = Ctx { doc: &shared, rels: &rels, footnote: None, table_para: Vec::new(), table_run: Vec::new() };
  if let Some(comments) = target("comments") {
    if !children(package.part(&comments)?.as_deref(), "w:comment").is_empty() { report.note("The document’s comments aren’t shown in the PDF."); }
  }

  // The body: blocks, with each section ending at a paragraph that carries its sectPr, the last
  // section's at the body's end.
  let body = child(Some(&document), "w:body");
  let mut sections: Vec<Section> = Vec::new();
  let mut blocks = Vec::new();
  for node in elements(body) {
    if node.name == "w:sectPr" { continue; }
    blocks.extend(read_block(node, &ctx)?);
    if let Some(sect) = (node.name == "w:p").then(|| child(child(Some(node), "w:pPr"), "w:sectPr")).flatten() {
      let section = read_section(Some(sect), &ctx, sections.last(), std::mem::take(&mut blocks))?;
      sections.push(section);
    }
  }
  let last = read_section(child(body, "w:sectPr"), &ctx, sections.last(), blocks)?;
  sections.push(last);

  // Footnotes: id → blocks (read after the body, whose references number them).
  let mut footnotes = HashMap::new();
  if let Some(name) = target("footnotes") {
    let (root, rels) = (package.part(&name)?, package.rels(&name)?);
    for note in children(root.as_deref(), "w:footnote") {
      if matches!(note.attr("w:type"), Some("separator" | "continuationSeparator")) { continue; }
      let Some(id) = note.attr("w:id") else { continue };
      let ctx = Ctx { rels: &rels, footnote: Some(id), ..ctx.clone() };
      footnotes.insert(id.to_string(), read_blocks(Some(note), &ctx)?);
    }
  }
  if shared.tracked_changes.get() { report.note("The document has tracked changes: the PDF shows them accepted."); }
  Ok(Document {
    sections, footnotes, title, lang,
    default_tab: num(child(settings, "w:defaultTabStop"), "w:val").unwrap_or(720.0) * TW,
    even_and_odd: child(settings, "w:evenAndOddHeaders").is_some(),
  })
}

/// A toggle's value: on unless it says not.
fn on(el: &Element) -> bool { !matches!(el.attr("w:val"), Some("0" | "false" | "off" | "none")) }

// --- Styles --------------------------------------------------------------------------------------

#[derive(Default)]
struct StyleDef<'a> { id: &'a str, kind: &'a str, based_on: Option<&'a str>, ppr: El<'a>, rpr: El<'a>, tbl_pr: El<'a>, conditional: HashMap<&'a str, Conditional<'a>> }
#[derive(Clone, Copy)]
struct Conditional<'a> { ppr: El<'a>, rpr: El<'a>, tc_pr: El<'a> }
#[derive(Default)]
struct Styles<'a> { by_id: HashMap<&'a str, StyleDef<'a>>, default_run: El<'a>, default_para: El<'a>, para: Option<&'a str>, table: Option<&'a str> }

fn read_styles(root: Option<&Element>) -> Styles<'_> {
  let defaults = child(root, "w:docDefaults");
  let mut out = Styles { default_run: child(child(defaults, "w:rPrDefault"), "w:rPr"), default_para: child(child(defaults, "w:pPrDefault"), "w:pPr"), ..Default::default() };
  for s in children(root, "w:style") {
    let Some(id) = s.attr("w:styleId") else { continue };
    let part = |name| child(Some(s), name);
    let conditional = children(Some(s), "w:tblStylePr").into_iter().filter_map(|c| {
      let part = |name| child(Some(c), name);
      Some((c.attr("w:type")?, Conditional { ppr: part("w:pPr"), rpr: part("w:rPr"), tc_pr: part("w:tcPr") }))
    }).collect();
    let style = StyleDef { id, kind: s.attr("w:type").unwrap_or_default(), based_on: attr(part("w:basedOn"), "w:val"), ppr: part("w:pPr"), rpr: part("w:rPr"), tbl_pr: part("w:tblPr"), conditional };
    if matches!(s.attr("w:default"), Some("1" | "true")) {
      match style.kind { "paragraph" => out.para = Some(id), "table" => out.table = Some(id), _ => {} }
    }
    out.by_id.insert(id, style);
  }
  out
}
impl<'a> Styles<'a> {
  /// A style and every style it's based on, base first.
  fn chain(&self, id: Option<&str>) -> Vec<&StyleDef<'a>> {
    let mut out: Vec<&StyleDef> = Vec::new();
    let mut at = id.and_then(|id| self.by_id.get(id));
    while let Some(style) = at.filter(|s| !out.iter().any(|o| o.id == s.id)) {
      out.push(style);
      at = style.based_on.and_then(|id| self.by_id.get(id));
    }
    out.reverse();
    out
  }
}

/// Run properties: the rPr elements in order of precedence (lowest first) merged into a look.
fn run_props<'a>(parts: impl IntoIterator<Item = El<'a>>, theme: &Theme, base: &Style) -> Style {
  let mut s = base.clone();
  for p in parts.into_iter().flatten().flat_map(Element::elements) {
    let val = p.attr("w:val");
    let on = on(p);
    let number = || val.map_or(f64::NAN, js::number);
    match p.name.as_str() {
      "w:rFonts" => {
        if let Some(themed) = p.attr("w:asciiTheme").or(p.attr("w:hAnsiTheme")) { s.family = Some(if themed.starts_with("major") { &theme.major } else { &theme.minor }.clone()); }
        else if let Some(family) = p.attr("w:ascii").or(p.attr("w:hAnsi")).filter(|f| !f.is_empty()) { s.family = Some(family.into()); }
      }
      "w:b" => s.bold = on,
      "w:i" => s.italic = on,
      "w:caps" => s.caps = on,
      "w:smallCaps" => s.small_caps = on,
      "w:strike" => s.strike = on,
      "w:dstrike" => s.dstrike = on,
      "w:vanish" => s.hidden = on,
      "w:sz" => s.size = Some(number() / 2.0).filter(|n| n.is_finite()).or(s.size),
      "w:color" => s.color = themed(p, theme, "w:themeColor", "w:themeTint", "w:themeShade").or(literal(val)),
      "w:u" => { s.underline = Some(val.unwrap_or("single").into()); s.underline_color = literal(p.attr("w:color")); }
      "w:highlight" => s.highlight = val.and_then(highlight).map(String::from),
      "w:shd" => s.shading = shading(Some(p), theme),
      "w:vertAlign" => s.script = match val { Some("superscript") => Some(Script::Super), Some("subscript") => Some(Script::Sub), _ => None },
      "w:spacing" => s.spacing = Some(number() * TW).filter(|n| n.is_finite()).unwrap_or(0.0),
      "w:w" => s.scale = Some(number() / 100.0).filter(|n| n.is_finite() && *n > 0.0),
      "w:kern" => s.kern_from = Some(number() / 2.0),
      _ => {}
    }
  }
  // Kerning applies at sizes from w:kern up (0 or missing: none), as Word does.
  s.kern = s.kern_from.is_some_and(|k| k > 0.0 && s.size.unwrap_or(11.0) >= k);
  s
}

fn highlight(name: &str) -> Option<&'static str> {
  Some(match name {
    "yellow" => "#ffff00", "green" => "#00ff00", "cyan" => "#00ffff", "magenta" => "#ff00ff", "blue" => "#0000ff", "red" => "#ff0000",
    "darkBlue" => "#000080", "darkCyan" => "#008080", "darkGreen" => "#008000", "darkMagenta" => "#800080", "darkRed" => "#800000", "darkYellow" => "#808000",
    "darkGray" => "#808080", "lightGray" => "#c0c0c0", "black" => "#000000", "white" => "#ffffff", _ => return None,
  })
}
fn literal(value: Option<&str>) -> Option<String> { value.filter(|v| !v.is_empty() && *v != "auto").map(|v| format!("#{v}")) }
fn themed(el: &Element, theme: &Theme, name: &str, tint: &str, shade: &str) -> Option<String> { theme_color(theme, el.attr(name)?, el.attr(tint), el.attr(shade)) }
fn shading(el: El, theme: &Theme) -> Option<String> { themed(el?, theme, "w:themeFill", "w:themeFillTint", "w:themeFillShade").or(literal(el?.attr("w:fill"))) }

/// A border: None where it isn't said, one with no width where it's said there's none.
fn border(el: El, theme: &Theme) -> Option<Border> {
  let el = el?;
  let style = el.attr("w:val").filter(|s| !matches!(*s, "" | "nil" | "none"));
  let Some(style) = style else { return Some(Border { width: Some(0.0), style: Some("none".into()), ..Default::default() }) };
  let color = if el.attr("w:themeColor").is_some() { themed(el, theme, "w:themeColor", "w:themeTint", "w:themeShade") } else { literal(el.attr("w:color")) };
  Some(Border { style: Some(if style == "single" { "solid" } else { style }.into()), width: Some(num(Some(el), "w:sz").unwrap_or(4.0) / 8.0), color, space: num(Some(el), "w:space").unwrap_or(0.0) })
}
/// The sides `el` says anything of, over those in `b`.
fn borders(b: &mut Borders, el: El, theme: &Theme) {
  for side in elements(el) {
    let slot = match side.local() { "top" => &mut b.top, "bottom" => &mut b.bottom, "left" | "start" => &mut b.left, "right" | "end" => &mut b.right, "insideH" => &mut b.inside_h, "insideV" => &mut b.inside_v, _ => continue };
    *slot = border(Some(side), theme);
  }
}
fn margins(m: &mut Margin, el: El) {
  for side in elements(el) {
    let slot = match side.local() { "top" => &mut m.top, "bottom" => &mut m.bottom, "left" | "start" => &mut m.left, "right" | "end" => &mut m.right, _ => continue };
    *slot = Some(num(Some(side), "w:w").unwrap_or(0.0) * TW);
  }
}

/// Paragraph properties merged in precedence order (lowest first), and its numbering.
fn para_props<'a>(parts: impl IntoIterator<Item = El<'a>>, theme: &Theme) -> (Props, Option<&'a str>, usize) {
  let mut p = Props::default();
  let (mut list, mut level) = (None, 0);
  for e in parts.into_iter().flatten().flat_map(Element::elements) {
    let on = on(e);
    let twips = |name: &str| num(Some(e), name).map(|v| v * TW);
    match e.name.as_str() {
      "w:jc" => p.align = match e.attr("w:val") { Some("end" | "right") => Align::Right, Some("center") => Align::Center, Some("both" | "lowKashida" | "mediumKashida" | "highKashida") => Align::Both, Some("distribute" | "thaiDistribute") => Align::Distribute, _ => Align::Left },
      "w:ind" => {
        if let Some(v) = twips("w:left").or(twips("w:start")) { p.indent.left = v; }
        if let Some(v) = twips("w:right").or(twips("w:end")) { p.indent.right = v; }
        if let Some(v) = twips("w:hanging").map(|v| -v).or(twips("w:firstLine")) { p.indent.first_line = v; }
      }
      "w:spacing" => {
        if let Some(v) = twips("w:before") { p.spacing.before = v; }
        if let Some(v) = twips("w:after") { p.spacing.after = v; }
        if e.attr("w:beforeAutospacing") == Some("1") { p.spacing.before = 14.0; }
        if e.attr("w:afterAutospacing") == Some("1") { p.spacing.after = 14.0; }
        if let Some(line) = num(Some(e), "w:line") {
          p.spacing.rule = match e.attr("w:lineRule") { Some("exact") => Rule::Exact, Some("atLeast") => Rule::AtLeast, _ => Rule::Auto };
          p.spacing.line = Some(if p.spacing.rule == Rule::Auto { line / 240.0 } else { line * TW });
        }
      }
      "w:keepNext" => p.keep_next = on,
      "w:keepLines" => p.keep_lines = on,
      "w:widowControl" => p.no_widow_control = !on,
      "w:pageBreakBefore" => p.page_break_before = on,
      "w:contextualSpacing" => p.spacing.contextual = on,
      "w:numPr" => {
        if let Some(l) = num(child(Some(e), "w:ilvl"), "w:val") { level = l as usize; }
        if let Some(id) = attr(child(Some(e), "w:numId"), "w:val") { list = Some(id); }
      }
      "w:tabs" => for t in children(Some(e), "w:tab") {
        let pos = num(Some(t), "w:pos").unwrap_or(0.0) * TW;
        p.tabs.retain(|x| (x.pos - pos).abs() > 0.5);
        let align = match t.attr("w:val") { Some("clear") => continue, Some("end" | "right") => TabAlign::Right, Some("center") => TabAlign::Center, Some("decimal") => TabAlign::Decimal, Some("bar") => TabAlign::Bar, _ => TabAlign::Left };
        p.tabs.push(Stop { pos, align, leader: t.attr("w:leader").map(String::from), implicit: false });
      },
      "w:pBdr" => borders(p.borders.get_or_insert_default(), Some(e), theme),
      "w:shd" => p.shading = shading(Some(e), theme),
      _ => {}
    }
  }
  (p, list, level)
}

// --- Numbering -----------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Level<'a> { start: i64, format: &'a str, text: &'a str, suffix: &'a str, legal: bool, ppr: El<'a>, rpr: El<'a>, overridden: bool }
struct Abstract<'a> { levels: HashMap<usize, Level<'a>>, style_link: Option<&'a str> }
struct List<'a> { base: Option<&'a str>, starts: HashMap<usize, i64> }
struct Numbering<'a> { abstracts: HashMap<&'a str, Abstract<'a>>, lists: HashMap<&'a str, List<'a>> }
struct Counter { values: [Option<i64>; 9], list: String }

fn read_numbering(root: El) -> Numbering {
  let level_number = |el: &Element| num(Some(el), "w:ilvl").map_or(0, |v| v as usize);
  let abstracts = children(root, "w:abstractNum").into_iter().filter_map(|a| {
    let levels = children(Some(a), "w:lvl").into_iter().map(|l| {
      let val = |name| attr(child(Some(l), name), "w:val");
      (level_number(l), Level {
        start: num(child(Some(l), "w:start"), "w:val").unwrap_or(1.0) as i64,
        format: val("w:numFmt").unwrap_or("decimal"), text: val("w:lvlText").unwrap_or(""), suffix: val("w:suff").unwrap_or("tab"),
        legal: child(Some(l), "w:isLgl").is_some(), ppr: child(Some(l), "w:pPr"), rpr: child(Some(l), "w:rPr"), overridden: false,
      })
    }).collect();
    Some((a.attr("w:abstractNumId")?, Abstract { levels, style_link: attr(child(Some(a), "w:numStyleLink"), "w:val") }))
  }).collect();
  let lists = children(root, "w:num").into_iter().filter_map(|n| {
    let starts = children(Some(n), "w:lvlOverride").into_iter().filter_map(|o| Some((level_number(o), num(child(Some(o), "w:startOverride"), "w:val")? as i64))).collect();
    Some((n.attr("w:numId")?, List { base: attr(child(Some(n), "w:abstractNumId"), "w:val"), starts }))
  }).collect();
  Numbering { abstracts, lists }
}

fn level_of<'a>(doc: &'a Shared, list: &str, level: usize) -> Option<Level<'a>> {
  let n = &doc.numbering;
  let found = n.lists.get(list)?;
  let abstract_of = |l: &List| l.base.and_then(|b| n.abstracts.get(b));
  let mut base = abstract_of(found)?;
  // A list style: its own numbering is in the style's numPr.
  if let Some(style) = base.style_link.and_then(|id| doc.styles.by_id.get(id)) {
    let linked = attr(child(child(style.ppr, "w:numPr"), "w:numId"), "w:val").and_then(|id| n.lists.get(id));
    base = linked.and_then(abstract_of).unwrap_or(base);
  }
  let level_found = *base.levels.get(&level)?;
  let start = found.starts.get(&level).copied();
  Some(Level { start: start.unwrap_or(level_found.start), overridden: start.is_some(), ..level_found })
}

fn format_number(n: i64, format: &str) -> String {
  let letters = || if n < 1 { String::new() } else { char::from(b'a' + ((n - 1) % 26) as u8).to_string().repeat(((n - 1) / 26 + 1).min(20) as usize) };
  match format {
    "decimalZero" if n < 10 => format!("0{n}"),
    "lowerLetter" => letters(),
    "upperLetter" => letters().to_uppercase(),
    "lowerRoman" => js::roman(n),
    "upperRoman" => js::roman(n).to_uppercase(),
    "ordinal" => format!("{n}{}", match (n % 100, n % 10) { (11..=13, _) => "th", (_, 1) => "st", (_, 2) => "nd", (_, 3) => "rd", _ => "th" }),
    "none" => String::new(),
    _ => n.to_string(),
  }
}

/// The label for a numbered paragraph, its counters advanced: "2.", "a)", "•".
fn number_label<'a>(doc: &'a Shared, list: &str, at: usize) -> Option<(String, Level<'a>)> {
  let at = at.min(8);
  let level = level_of(doc, list, at)?;
  let key = doc.numbering.lists.get(list).and_then(|l| l.base).unwrap_or(list);
  let mut counters = doc.counters.borrow_mut();
  let counter = counters.entry(key.into()).or_insert_with(|| Counter { values: [None; 9], list: list.into() });
  // A different num instance with a start override restarts the list.
  if counter.list != list {
    counter.list = list.into();
    if level.overridden { counter.values = [None; 9]; }
  }
  counter.values[at] = Some(counter.values[at].map_or(level.start, |v| v + 1));
  // Deeper levels start again.
  counter.values[at + 1..].fill(None);
  for d in 0..at { if counter.values[d].is_none() { counter.values[d] = Some(level_of(doc, list, d).map_or(1, |l| l.start)); } }
  if level.format == "bullet" { return Some((level.text.into(), level)); }
  let mut text = String::new();
  let mut chars = level.text.chars().peekable();
  while let Some(c) = chars.next() {
    let Some(d) = (c == '%').then(|| chars.peek().and_then(|d| d.to_digit(10))).flatten() else { text.push(c); continue };
    chars.next();
    let d = (d as usize).wrapping_sub(1);
    let l = level_of(doc, list, d).unwrap_or(level);
    text += &format_number(counter.values.get(d).copied().flatten().unwrap_or(l.start), if level.legal && d != at { "decimal" } else { l.format });
  }
  Some((text, level))
}

// --- Sections ------------------------------------------------------------------------------------

fn read_section(sect: El, ctx: &Ctx, previous: Option<&Section>, blocks: Vec<Block>) -> Result<Section, String> {
  let (size, margin, cols) = (child(sect, "w:pgSz"), child(sect, "w:pgMar"), child(sect, "w:cols"));
  let m = |name: &str, usual: f64| num(margin, name).unwrap_or(usual);
  let mut section = Section {
    width: num(size, "w:w").unwrap_or(11906.0) * TW,
    height: num(size, "w:h").unwrap_or(16838.0) * TW,
    margin: PageMargin { top: m("w:top", 1440.0).abs() * TW, right: m("w:right", 1440.0) * TW, bottom: m("w:bottom", 1440.0).abs() * TW, left: m("w:left", 1440.0) * TW + m("w:gutter", 0.0) * TW, header: m("w:header", 708.0) * TW, footer: m("w:footer", 708.0) * TW },
    columns: Columns { count: num(cols, "w:num").unwrap_or(1.0) as usize, space: num(cols, "w:space").unwrap_or(720.0) * TW, separator: matches!(attr(cols, "w:sep"), Some("1" | "true")) },
    start: match attr(child(sect, "w:type"), "w:val") { Some("continuous") => Start::Continuous, Some("evenPage") => Start::EvenPage, Some("oddPage") => Start::OddPage, _ => Start::NextPage },
    title_page: child(sect, "w:titlePg").is_some_and(on),
    page_start: num(child(sect, "w:pgNumType"), "w:start").map(|n| n as i64),
    headers: previous.map(|p| p.headers.clone()).unwrap_or_default(),
    footers: previous.map(|p| p.footers.clone()).unwrap_or_default(),
    blocks,
  };
  for (tag, set) in [("w:headerReference", &mut section.headers), ("w:footerReference", &mut section.footers)] {
    for r in children(sect, tag) {
      let Some(target) = r.attr("r:id").and_then(|id| ctx.rels.get(id)).map(|r| &r.target) else { continue };
      let Some(root) = ctx.doc.package.part(target)? else { continue };
      let rels = ctx.doc.package.rels(target)?;
      let blocks = Rc::new(read_blocks(Some(&root), &Ctx { rels: &rels, ..ctx.clone() })?);
      match r.attr("w:type") { Some("first") => set.first = Some(blocks), Some("even") => set.even = Some(blocks), _ => set.default = Some(blocks) }
    }
  }
  Ok(section)
}

// --- Blocks --------------------------------------------------------------------------------------

fn choice(node: &Element) -> El<'_> { child(Some(node), "mc:Choice").or(child(Some(node), "mc:Fallback")) }

fn read_blocks(container: El, ctx: &Ctx) -> Result<Vec<Block>, String> {
  let mut out = Vec::new();
  for node in elements(container) { out.extend(read_block(node, ctx)?); }
  Ok(out)
}

fn read_block(node: &Element, ctx: &Ctx) -> Result<Vec<Block>, String> {
  Ok(match node.name.as_str() {
    "w:p" => vec![Block::Paragraph(read_paragraph(node, ctx)?)],
    "w:tbl" => vec![Block::Table(read_table(node, ctx)?)],
    "w:sdt" => read_blocks(child(Some(node), "w:sdtContent"), ctx)?,
    "w:customXml" | "w:ins" | "w:moveTo" => read_blocks(Some(node), ctx)?,
    "w:del" | "w:moveFrom" => { ctx.doc.tracked_changes.set(true); Vec::new() }
    "mc:AlternateContent" => read_blocks(choice(node), ctx)?,
    _ => Vec::new(),
  })
}

fn read_paragraph(p: &Element, ctx: &Ctx) -> Result<Paragraph, String> {
  let (doc, theme) = (ctx.doc, ctx.doc.theme);
  let ppr = child(Some(p), "w:pPr");
  let style_id = attr(child(ppr, "w:pStyle"), "w:val").or(doc.styles.para);
  let chain = doc.styles.chain(style_id);
  let base = Style { family: Some(theme.minor.clone()), size: Some(10.0), ..Default::default() };
  // The paragraph's look: defaults, its table's style (in a table), its style chain, direct.
  let under = || std::iter::once(doc.styles.default_para).chain(ctx.table_para.iter().map(|e| Some(*e))).chain(chain.iter().map(|s| s.ppr));
  let (mut props, list, level) = para_props(under().chain([ppr]), theme);
  let runs = || std::iter::once(doc.styles.default_run).chain(ctx.table_run.iter().map(|e| Some(*e))).chain(chain.iter().map(|s| s.rpr));
  let run_base = run_props(runs(), theme, &base);
  let own_mark = child(ppr, "w:rPr");

  // Numbering: from the paragraph or its style; its level's indent goes under the paragraph's own.
  let mut label = Vec::new();
  if let Some((text, level)) = list.filter(|l| *l != "0").and_then(|l| number_label(doc, l, level)) {
    props = para_props(under().chain([level.ppr, ppr]), theme).0;
    let parts = std::iter::once(doc.styles.default_run).chain(chain.iter().map(|s| s.rpr)).chain([own_mark, level.rpr]);
    let style = Rc::new(Style { underline: None, ..run_props(parts, theme, &base) });
    label.push(Inline::Text(text, style.clone()));
    match level.suffix { "tab" => label.push(Inline::Tab(style)), "space" => label.push(Inline::Text(" ".into(), style)), _ => {} }
  }
  // Laid out as Word does, and squeezed as Word 2013 and later do.
  props.word = true;
  props.shrink_spaces = doc.shrink_spaces;
  props.style_id = style_id.map(String::from);
  let mut reader = Runs { ctx, base: run_base, fields: Vec::new(), out: Vec::new() };
  reader.read(Some(p), None)?;
  let mark = run_props(runs().chain([own_mark]), theme, &base);
  Ok(Paragraph { props, content: reader.out, label, mark: Some(Rc::new(mark)), ..Default::default() })
}

/// A complex field being read: its instruction, then (once separated) its result, not read where
/// the field is live (a page number).
#[derive(Default)]
struct Field { instr: String, separated: bool, live: bool }
/// PAGE or NUMPAGES, which are live; any other field shows its last result.
fn live(instr: &str) -> Option<String> { instr.split_whitespace().next().map(str::to_uppercase).filter(|k| k == "PAGE" || k == "NUMPAGES") }

/// A paragraph's runs, hyperlinks, fields and the like, into inline items.
struct Runs<'c, 'a> { ctx: &'c Ctx<'a>, base: Style, fields: Vec<Field>, out: Vec<Inline> }

impl Runs<'_, '_> {
  fn read(&mut self, container: El, link: Option<&str>) -> Result<(), String> {
    for node in elements(container) {
      match node.name.as_str() {
        "w:r" => self.run(node, Some(node), link)?,
        "w:hyperlink" => {
          let rel = node.attr("r:id").and_then(|id| self.ctx.rels.get(id)).filter(|r| r.external);
          self.read(Some(node), rel.map(|r| r.target.as_str()))?;
        }
        "w:fldSimple" => match live(node.attr("w:instr").unwrap_or_default()) {
          Some(field) => { let style = self.style(child(Some(node), "w:r"), link); self.out.push(Inline::Field(field, Rc::new(style))); }
          None => self.read(Some(node), link)?,
        },
        "w:ins" | "w:moveTo" | "w:smartTag" | "w:customXml" => self.read(Some(node), link)?,
        "w:sdt" => self.read(child(Some(node), "w:sdtContent"), link)?,
        "w:del" | "w:moveFrom" => self.ctx.doc.tracked_changes.set(true),
        "mc:AlternateContent" => self.read(choice(node), link)?,
        _ => {}
      }
    }
    Ok(())
  }

  fn style(&self, run: El, link: Option<&str>) -> Style {
    let rpr = child(run, "w:rPr");
    let chain = self.ctx.doc.styles.chain(attr(child(rpr, "w:rStyle"), "w:val"));
    let mut style = run_props(chain.iter().map(|s| s.rpr).chain([rpr]), self.ctx.doc.theme, &self.base);
    if let Some(link) = link { style.link = Some(link.into()); }
    style
  }

  /// A run's content; `from` is the run whose look it has (none for an alternate's).
  fn run(&mut self, r: &Element, from: El, link: Option<&str>) -> Result<(), String> {
    let style = Rc::new(self.style(from, link));
    let raised = || Rc::new(Style { script: Some(Script::Super), ..(*style).clone() });
    for node in r.elements() {
      // Complex fields: fldChar begin / instrText / separate / result / end.
      if let Some(field) = self.fields.last_mut() {
        if node.name == "w:instrText" { field.instr += &text_of(Some(node)); continue; }
        if node.name == "w:fldChar" {
          match node.attr("w:fldCharType") {
            Some("separate") => {
              field.separated = true;
              if let Some(kind) = live(&field.instr) { field.live = true; self.out.push(Inline::Field(kind, style.clone())); }
            }
            Some("end") => {
              if let Some(kind) = self.fields.pop().filter(|f| !f.separated).and_then(|f| live(&f.instr)) { self.out.push(Inline::Field(kind, style.clone())); }
            }
            Some("begin") => self.fields.push(Field::default()),
            _ => {}
          }
          continue;
        }
        if !field.separated || field.live { continue; }
      }
      match node.name.as_str() {
        "w:t" => self.out.push(Inline::Text(text_of(Some(node)), style.clone())),
        "w:tab" => self.out.push(Inline::Tab(style.clone())),
        "w:br" => self.out.push(Inline::Break(match node.attr("w:type") { Some("page") => BreakKind::Page, Some("column") => BreakKind::Column, _ => BreakKind::Line })),
        "w:cr" => self.out.push(Inline::Break(BreakKind::Line)),
        "w:noBreakHyphen" => self.out.push(Inline::Text("\u{2011}".into(), style.clone())),
        "w:softHyphen" => self.out.push(Inline::Text("\u{ad}".into(), style.clone())),
        "w:sym" => {
          let code = node.attr("w:char").and_then(js::parse_hex).unwrap_or(0);
          let family = node.attr("w:font").map(String::from).or(style.family.clone());
          if let Some(c) = char::from_u32(if code >= 0xf000 { code - 0xf000 } else { code }) { self.out.push(Inline::Text(c.into(), Rc::new(Style { family, ..(*style).clone() }))); }
        }
        "w:fldChar" if node.attr("w:fldCharType") == Some("begin") => self.fields.push(Field::default()),
        "w:footnoteReference" => {
          let id = node.attr("w:id").unwrap_or_default();
          self.out.push(Inline::Footnote { id: id.into(), text: self.footnote(id), style: raised() });
        }
        "w:footnoteRef" => { let text = self.footnote(self.ctx.footnote.unwrap_or_default()); self.out.push(Inline::Text(text, raised())); }
        "w:drawing" => self.drawing(node, &style)?,
        "w:pict" | "w:object" => self.vml(node, &style)?,
        "mc:AlternateContent" => {
          let before = self.out.len();
          let (first, fallback) = (child(Some(node), "mc:Choice"), child(Some(node), "mc:Fallback"));
          if let Some(c) = first.or(fallback) { self.run(c, None, link)?; }
          if let (true, Some(f), Some(_)) = (self.out.len() == before, fallback, first) { self.run(f, None, link)?; }
        }
        _ => {}
      }
    }
    Ok(())
  }

  /// Footnotes are numbered in the order they're referenced.
  fn footnote(&self, id: &str) -> String {
    let mut order = self.ctx.doc.footnote_order.borrow_mut();
    let at = order.iter().position(|o| o == id).unwrap_or_else(|| { order.push(id.into()); order.len() - 1 });
    (at + 1).to_string()
  }

  fn data(&self, id: Option<&str>) -> Result<Option<Rc<Vec<u8>>>, String> {
    let Some(rel) = id.and_then(|id| self.ctx.rels.get(id)) else { return Ok(None) };
    self.ctx.doc.package.zip.read(&rel.target)
  }

  fn drawing(&mut self, drawing: &Element, style: &Rc<Style>) -> Result<(), String> {
    let inline = child(Some(drawing), "wp:inline");
    let Some(frame) = inline.or(child(Some(drawing), "wp:anchor")) else { return Ok(()) };
    let report = self.ctx.doc.report;
    let has = |name| !descendants(Some(frame), name).is_empty();
    let blip = descendants(Some(frame), "a:blip").into_iter().next();
    let Some(data) = self.data(attr(blip, "r:embed").or(attr(blip, "r:link")))? else {
      if has("c:chart") { report.note("A chart isn’t shown."); }
      else if has("dgm:relIds") { report.note("A SmartArt graphic isn’t shown."); }
      else if has("wps:txbx") || has("wps:wsp") { report.note("A text box or shape isn’t shown."); }
      return Ok(());
    };
    if !image::known(&data) { report.note("A picture in a format that can’t be converted yet isn’t shown."); return Ok(()); }
    // A floating picture: shown where it's anchored, in its paragraph's place, for now inline (its
    // exact place and the text wrapping round it come with floats).
    if inline.is_none() { report.note("A floating picture is shown in line with its paragraph’s text."); }
    let extent = child(Some(frame), "wp:extent");
    let side = |name| num(extent, name).unwrap_or(0.0) * EMU;
    self.out.push(Inline::Picture(Rc::new(Picture { data, width: side("cx"), height: side("cy") }), style.clone()));
    Ok(())
  }

  fn vml(&mut self, node: &Element, style: &Rc<Style>) -> Result<(), String> {
    let first = |name| descendants(Some(node), name).into_iter().next();
    let Some(data) = self.data(attr(first("v:imagedata"), "r:id"))? else { return Ok(()) };
    if !image::known(&data) { self.ctx.doc.report.note("An embedded object isn’t shown."); return Ok(()); }
    let css = attr(first("v:shape"), "style").unwrap_or_default();
    let length = |name: &str| {
      let value = css.split(';').filter_map(|kv| kv.split_once(':')).find(|(k, _)| k.trim() == name).map_or("", |(_, v)| v.trim());
      let unit = value.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-'));
      let n: f64 = value[..value.len() - unit.len()].parse().unwrap_or(0.0);
      match unit { "in" => n * 72.0, "cm" => n * 72.0 / 2.54, "mm" => n * 72.0 / 25.4, "px" => n * 0.75, _ => n }
    };
    self.out.push(Inline::Picture(Rc::new(Picture { data, width: length("width"), height: length("height") }), style.clone()));
    Ok(())
  }
}

// --- Tables --------------------------------------------------------------------------------------

fn read_table(tbl: &Element, ctx: &Ctx) -> Result<Table, String> {
  let (doc, theme) = (ctx.doc, ctx.doc.theme);
  let own = child(Some(tbl), "w:tblPr");
  let chain = doc.styles.chain(attr(child(own, "w:tblStyle"), "w:val").or(doc.styles.table));
  let all: Vec<&Element> = chain.iter().filter_map(|s| s.tbl_pr).chain(own).collect();
  let pick = |name| all.iter().rev().find_map(|e| child(Some(e), name));
  let mut table = Table { word: true, indent: num(pick("w:tblInd"), "w:w").unwrap_or(0.0) * TW, ..Default::default() };
  for e in &all {
    borders(&mut table.borders, child(Some(e), "w:tblBorders"), theme);
    margins(&mut table.cell_margin, child(Some(e), "w:tblCellMar"));
  }
  table.align = match attr(pick("w:jc"), "w:val") { Some("center") => Align::Center, Some("right" | "end") => Align::Right, _ => Align::Left };
  table.grid = children(child(Some(tbl), "w:tblGrid"), "w:gridCol").into_iter().map(|g| num(Some(g), "w:w").unwrap_or(0.0) * TW).collect();

  let look = child(own, "w:tblLook");
  let flag = |name: &str, bit: u32, usual: bool| match (attr(look, name), attr(look, "w:val").and_then(js::parse_hex)) { (Some(v), _) => v == "1", (_, Some(bits)) => bits & bit != 0, _ => usual };
  let (first_row, last_row, first_col, last_col) = (flag("w:firstRow", 0x20, true), flag("w:lastRow", 0x40, false), flag("w:firstColumn", 0x80, true), flag("w:lastColumn", 0x100, false));
  let (h_band, v_band) = (!flag("w:noHBand", 0x200, false), !flag("w:noVBand", 0x400, true));

  let rows = children(Some(tbl), "w:tr");
  for (r, tr) in rows.iter().enumerate() {
    let tr_pr = child(Some(tr), "w:trPr");
    let height = child(tr_pr, "w:trHeight");
    let mut row = Row { height: height.map(|h| num(Some(h), "w:val").unwrap_or(0.0) * TW), exact: attr(height, "w:hRule") == Some("exact"), header: child(tr_pr, "w:tblHeader").is_some_and(on), cells: Vec::new() };
    let mut col = num(child(tr_pr, "w:gridBefore"), "w:val").unwrap_or(0.0) as usize;
    if col > 0 {
      let none = || Some(Border { width: Some(0.0), style: Some("none".into()), ..Default::default() });
      row.cells.push(Cell_ { span: col, borders: Borders { top: none(), bottom: none(), left: none(), right: none(), ..Default::default() }, ..Default::default() });
    }
    for (c, node) in tr.elements().filter(|c| c.name == "w:tc" || c.name == "w:sdt").enumerate() {
      let Some(tc) = (if node.name == "w:sdt" { child(child(Some(node), "w:sdtContent"), "w:tc") } else { Some(node) }) else { continue };
      let tc_pr = child(Some(tc), "w:tcPr");
      let span = num(child(tc_pr, "w:gridSpan"), "w:val").unwrap_or(1.0).max(1.0) as usize;
      // Conditional formatting from the table style: header row, first column, banding.
      let head = first_row && r == 0;
      let conditions = [
        (h_band && !head, if (r + usize::from(first_row)) % 2 == 0 { "band1Horz" } else { "band2Horz" }),
        (v_band, if c % 2 == 0 { "band1Vert" } else { "band2Vert" }),
        (first_col && col == 0, "firstCol"), (last_col && col + span >= table.grid.len(), "lastCol"), (head, "firstRow"), (last_row && r + 1 == rows.len(), "lastRow"),
      ];
      let conditional: Vec<Conditional> = chain.iter().flat_map(|s| conditions.iter().filter(|c| c.0).filter_map(|c| s.conditional.get(c.1).copied())).collect();
      let mut cell = Cell_ { span, ..Default::default() };
      for e in conditional.iter().map(|c| c.tc_pr).chain([tc_pr]) {
        borders(&mut cell.borders, child(e, "w:tcBorders"), theme);
        if let Some(s) = shading(child(e, "w:shd"), theme) { cell.shading = Some(s); }
      }
      margins(&mut cell.margin, child(tc_pr, "w:tcMar"));
      cell.merge = child(tc_pr, "w:vMerge").map(|m| if m.attr("w:val") == Some("restart") { Merge::Restart } else { Merge::Continue });
      cell.valign = match attr(child(tc_pr, "w:vAlign"), "w:val") { Some("center") => VAlign::Center, Some("bottom") => VAlign::Bottom, _ => VAlign::Top };
      // The table style's paragraph and run properties apply to every cell's paragraphs.
      let inside = Ctx {
        table_para: chain.iter().filter_map(|s| s.ppr).chain(conditional.iter().filter_map(|c| c.ppr)).collect(),
        table_run: chain.iter().filter_map(|s| s.rpr).chain(conditional.iter().filter_map(|c| c.rpr)).collect(),
        ..ctx.clone()
      };
      cell.blocks = read_blocks(Some(tc), &inside)?;
      row.cells.push(cell);
      col += span;
    }
    table.rows.push(row);
  }
  Ok(table)
}
