//! The page layout engine for flowing documents (Word, Markdown, text): a document of sections,
//! paragraphs, tables and pictures, laid out the way Word does it and drawn into a PDF. Everything is
//! in points.
use crate::{font::Metrics, pdf::{Paint, Pdf, Placed, Rect, TextLook}, text::{self, join, line_metrics, shape, Item, Look}, Report};
use std::{cell::Cell, collections::HashMap, rc::Rc};

const EPS: f64 = 0.01;
/// How much of its spaces' width a justified line may give up to fit (Word 2013 and later).
pub const SHRINK: f64 = 0.2;

// --- The document --------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakKind { Line, Page, Column }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align { #[default] Left, Center, Right, Both, Distribute }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabAlign { Left, Center, Right, Decimal, Bar }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rule { #[default] Auto, Exact, AtLeast }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script { Super, Sub }

#[derive(Debug, Clone, Default)]
pub struct Style {
  pub family: Option<String>, pub size: Option<f64>, pub bold: bool, pub italic: bool, pub color: Option<String>,
  /// 'single', 'double', 'thick', 'dotted', 'dash'…, or 'none'.
  pub underline: Option<String>, pub underline_color: Option<String>, pub strike: bool, pub dstrike: bool,
  pub highlight: Option<String>, pub shading: Option<String>, pub caps: bool, pub small_caps: bool, pub script: Option<Script>,
  pub spacing: f64, pub scale: Option<f64>, pub kern: bool, pub kern_from: Option<f64>, pub hidden: bool, pub link: Option<String>,
}
impl Style {
  fn look(&self) -> Look {
    let mut size = self.size.unwrap_or(11.0);
    if self.script.is_some() { size *= 0.65; }
    Look { family: self.family.clone().unwrap_or("Calibri".into()), bold: self.bold, italic: self.italic, size, spacing: self.spacing, kern: self.kern, scale: self.scale.unwrap_or(1.0), caps: self.caps, small_caps: self.small_caps }
  }
}
fn look_of(style: &Option<Rc<Style>>) -> Look { style.as_ref().map(|s| s.look()).unwrap_or_default() }

pub struct Picture { pub data: Rc<Vec<u8>>, pub width: f64, pub height: f64 }
pub enum Inline {
  Text(String, Rc<Style>),
  Tab(Rc<Style>),
  Break(BreakKind),
  Picture(Rc<Picture>, Rc<Style>),
  /// PAGE or NUMPAGES, known when its page is.
  Field(String, Rc<Style>),
  Footnote { id: String, text: String, style: Rc<Style> },
}
impl Inline {
  fn style(&self) -> Option<&Rc<Style>> { match self { Inline::Text(_, s) | Inline::Tab(s) | Inline::Picture(_, s) | Inline::Field(_, s) | Inline::Footnote { style: s, .. } => Some(s), Inline::Break(_) => None } }
}

#[derive(Debug, Clone)]
pub struct Stop { pub pos: f64, pub align: TabAlign, pub leader: Option<String>, pub implicit: bool }
#[derive(Debug, Clone, Default)]
pub struct Border { pub width: Option<f64>, pub color: Option<String>, pub style: Option<String>, pub space: f64 }
impl Border {
  fn width(&self) -> f64 { self.width.unwrap_or(0.5) }
  fn color(&self) -> &str { self.color.as_deref().unwrap_or("#000000") }
}
#[derive(Debug, Clone, Default)]
pub struct Borders { pub top: Option<Border>, pub bottom: Option<Border>, pub left: Option<Border>, pub right: Option<Border>, pub inside_h: Option<Border>, pub inside_v: Option<Border> }
#[derive(Debug, Clone, Copy, Default)]
pub struct Indent { pub left: f64, pub right: f64, pub first_line: f64 }
#[derive(Debug, Clone, Copy, Default)]
pub struct Spacing { pub before: f64, pub after: f64, pub line: Option<f64>, pub rule: Rule, pub contextual: bool }

#[derive(Debug, Clone, Default)]
pub struct Props {
  pub align: Align, pub indent: Indent, pub spacing: Spacing, pub tabs: Vec<Stop>, pub keep_next: bool, pub keep_lines: bool,
  pub no_widow_control: bool, pub page_break_before: bool, pub borders: Option<Borders>, pub shading: Option<String>, pub style_id: Option<String>,
  /// Laid out as Word does it, as Word 2013 and later squeezes justified lines, or as PowerPoint.
  pub word: bool, pub shrink_spaces: bool, pub powerpoint: bool,
}
#[derive(Default)]
pub struct Paragraph {
  pub props: Props, pub content: Vec<Inline>, pub label: Vec<Inline>, pub mark: Option<Rc<Style>>,
  /// It follows a page break, so keeps its space before at the top of its page.
  pub after_break: Cell<bool>,
}
#[derive(Debug, Clone, Copy, Default)]
pub struct Margin { pub top: Option<f64>, pub bottom: Option<f64>, pub left: Option<f64>, pub right: Option<f64> }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merge { Restart, Continue }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VAlign { #[default] Top, Center, Bottom }
pub struct Cell_ { pub span: usize, pub merge: Option<Merge>, pub borders: Borders, pub shading: Option<String>, pub margin: Margin, pub valign: VAlign, pub blocks: Vec<Block> }
impl Default for Cell_ { fn default() -> Self { Cell_ { span: 1, merge: None, borders: Borders::default(), shading: None, margin: Margin::default(), valign: VAlign::Top, blocks: Vec::new() } } }
#[derive(Default)]
pub struct Row { pub height: Option<f64>, pub exact: bool, pub header: bool, pub cells: Vec<Cell_> }
#[derive(Default)]
pub struct Table { pub indent: f64, pub align: Align, pub borders: Borders, pub cell_margin: Margin, pub word: bool, pub space_after: f64, pub grid: Vec<f64>, pub rows: Vec<Row> }
pub enum Block { Paragraph(Paragraph), Table(Table) }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Start { #[default] NextPage, Continuous, EvenPage, OddPage }
#[derive(Debug, Clone, Copy)]
pub struct PageMargin { pub top: f64, pub right: f64, pub bottom: f64, pub left: f64, pub header: f64, pub footer: f64 }
#[derive(Debug, Clone, Copy)]
pub struct Columns { pub count: usize, pub space: f64, pub separator: bool }
impl Default for Columns { fn default() -> Self { Columns { count: 1, space: 36.0, separator: false } } }
#[derive(Default, Clone)]
pub struct Running { pub default: Option<Rc<Vec<Block>>>, pub first: Option<Rc<Vec<Block>>>, pub even: Option<Rc<Vec<Block>>> }
pub struct Section {
  pub width: f64, pub height: f64, pub margin: PageMargin, pub columns: Columns, pub start: Start, pub title_page: bool, pub page_start: Option<i64>,
  pub headers: Running, pub footers: Running, pub blocks: Vec<Block>,
}
impl Default for Section {
  fn default() -> Self {
    Section { width: 595.3, height: 841.9, margin: PageMargin { top: 72.0, right: 72.0, bottom: 72.0, left: 72.0, header: 36.0, footer: 36.0 }, columns: Columns::default(), start: Start::NextPage, title_page: false, page_start: None, headers: Running::default(), footers: Running::default(), blocks: Vec::new() }
  }
}
pub struct Document { pub sections: Vec<Section>, pub footnotes: HashMap<String, Vec<Block>>, pub default_tab: f64, pub even_and_odd: bool, pub title: Option<String>, pub lang: Option<String> }

pub fn render(mut doc: Document, report: &Report) -> (Vec<u8>, usize) {
  if doc.sections.is_empty() { doc.sections.push(Section::default()); }
  let mut pdf = Pdf::default();
  pdf.title = doc.title.clone();
  pdf.lang = doc.lang.clone();
  let pages = paginate(&doc, report);
  let mut pictures = Pictures::default();
  for page in &pages { draw_page(&mut pdf, page, &doc, pages.len(), report, &mut pictures); }
  if pictures.damaged { report.note("A picture is damaged, and isn’t shown."); }
  (pdf.finish(), pages.len())
}

// --- Paragraphs into lines -----------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End { Wrap, End, Break(BreakKind) }
pub struct Line { pub items: Vec<Item>, pub x: f64, pub width: f64, pub end: End, pub height: f64, pub baseline: f64, pub offset: f64, first: bool, used: f64, tab: Option<TabStart>, last_break: Option<usize> }
struct TabStart { index: usize, x: f64, stop: Stop }

#[derive(Clone)]
pub struct Opts<'r> { pub report: Option<&'r Report>, pub page: String, pub pages: String, pub default_tab: f64 }
impl<'r> Opts<'r> { pub fn new(report: &'r Report, default_tab: f64) -> Self { Opts { report: Some(report), page: "1".into(), pages: "1".into(), default_tab } } }

fn widths(items: &[Item]) -> f64 { items.iter().fold(0.0, |w, it| w + it.advance) }

impl Line {
  /// A right, centre or decimal tab places what follows it: the tab's width shrinks as the text
  /// after it grows (it grows leftwards into the tab's space), until the next tab or the line's end.
  fn place_tab(&mut self) {
    let Some(t) = &self.tab else { return };
    let segment = &self.items[(t.index + 1).min(self.items.len())..];
    let whole = widths(segment);
    let before_point = || segment.iter().position(|it| it.text == "." || it.text == ",").map_or(whole, |dot| widths(&segment[..dot]));
    let stop = t.stop.pos - self.x;
    let advance = match t.stop.align {
      TabAlign::Right => (stop - t.x - whole).max(0.0),
      TabAlign::Decimal => (stop - t.x - before_point()).max(0.0),
      TabAlign::Center => (stop - t.x - whole / 2.0).max(0.0),
      _ => 0.0,
    };
    self.used = t.x + advance + whole;
    let index = t.index;
    self.items[index].advance = advance;
  }
  /// The width of its spaces that may squeeze: those between its words, after its last tab.
  fn spaces(&self) -> f64 { self.items.iter().fold(0.0, |w, it| if it.tab { 0.0 } else if it.space { w + it.advance } else { w }) }
}

/// The paragraph's inline content as positioned pieces, broken into lines `width` wide (its own
/// indents inside that).
pub fn layout_paragraph(para: &Paragraph, width: f64, opts: &Opts) -> Vec<Line> {
  let props = &para.props;
  let Indent { left, right, first_line } = props.indent;

  // Items: each glyph (with its run's look), tabs, breaks, pictures.
  let mut runs = Vec::new();
  for item in para.label.iter().chain(&para.content) {
    let mut shaped = |text: &str, style: &Rc<Style>, footnote: Option<&String>| {
      if style.hidden { return; }
      let mut glyphs = shape(text, &style.look(), opts.report);
      for g in &mut glyphs { g.style = Some(style.clone()); g.footnote = footnote.cloned(); }
      runs.push(glyphs);
    };
    match item {
      Inline::Text(text, style) => shaped(text, style, None),
      Inline::Field(name, style) => shaped(match name.as_str() { "PAGE" => &opts.page, "NUMPAGES" => &opts.pages, _ => "" }, style, None),
      Inline::Footnote { id, text, style } => shaped(text, style, Some(id)),
      Inline::Tab(style) => runs.push(vec![Item { tab: true, style: Some(style.clone()), break_after: Some(false), cp: 9, ..Default::default() }]),
      Inline::Break(kind) => runs.push(vec![Item { hard_break: Some(*kind), cp: 10, ..Default::default() }]),
      Inline::Picture(picture, style) => runs.push(vec![Item { picture: Some(picture.clone()), advance: picture.width, break_after: Some(true), cp: 0xfffc, style: Some(style.clone()), ..Default::default() }]),
    }
  }
  let items = join(runs);

  let mark = para.mark.clone().or_else(|| para.content.iter().find_map(|c| c.style().cloned()));
  let mark = look_of(&mark);
  let mut tabs: Vec<&Stop> = props.tabs.iter().collect();
  tabs.sort_by(|a, b| a.pos.total_cmp(&b.pos));
  let squeeze = props.shrink_spaces && matches!(props.align, Align::Both | Align::Distribute);

  let start = |first: bool| {
    let x = left + if first { first_line } else { 0.0 };
    Line { items: Vec::new(), x, width: (width - x - right).max(0.0), used: 0.0, first, tab: None, last_break: None, end: End::End, height: 0.0, baseline: 0.0, offset: 0.0 }
  };
  // The next tab stop past x (from the paragraph's left edge, as Word measures them): a set stop,
  // the hanging indent (an implicit stop), or the next default stop.
  let next_tab = |x: f64, first: bool| {
    if let Some(&t) = tabs.iter().find(|t| t.pos > x + EPS) { return t.clone(); }
    if first && first_line < 0.0 && left > x + EPS { return Stop { pos: left, align: TabAlign::Left, leader: None, implicit: false }; }
    Stop { pos: (x / opts.default_tab + 1.0 + EPS).floor() * opts.default_tab, align: TabAlign::Left, leader: None, implicit: true }
  };

  let mut lines = Vec::new();
  let mut line = start(true);
  let finish = |lines: &mut Vec<Line>, line: &mut Line, end: End| {
    line.place_tab();
    line.tab = None;
    line.end = end;
    lines.push(std::mem::replace(line, start(false)));
  };
  let mut i = 0;
  while i < items.len() {
    let item = &items[i];
    i += 1;
    if let Some(kind) = item.hard_break {
      line.items.push(item.clone());
      finish(&mut lines, &mut line, End::Break(kind));
      continue;
    }
    if item.tab {
      line.place_tab();
      line.tab = None;
      let stop = next_tab(line.x + line.used, line.first);
      let mut tab = Item { stop: Some(stop.clone()), ..item.clone() };
      if stop.align == TabAlign::Left || stop.implicit {
        tab.advance = (stop.pos - line.x - line.used).max(0.0);
        line.used += tab.advance;
      } else { line.tab = Some(TabStart { index: line.items.len(), x: line.used, stop }); }
      line.items.push(tab);
      // A tab past the line's end wraps (Word moves the text after it to the next line).
      if line.used > line.width + EPS && line.items.len() > 1 {
        line.items.pop();
        line.tab = None;
        finish(&mut lines, &mut line, End::Wrap);
        i -= 1;
      }
      continue;
    }
    // Try it on the line: it fits if the line's still within its width (spaces always fit: they hang
    // past the margin; so does a soft hyphen, which takes no room unless the line breaks there).
    line.items.push(item.clone());
    if line.tab.is_some() { line.place_tab(); } else { line.used += item.advance; }
    let fits = item.space || item.soft_hyphen || line.used <= line.width + EPS || (squeeze && line.used <= line.width + SHRINK * line.spaces() + EPS);
    if fits || line.items.len() == 1 {
      if item.break_after == Some(true) { line.last_break = Some(line.items.len() - 1); }
      continue;
    }
    line.items.pop();
    if line.tab.is_some() { line.place_tab(); } else { line.used -= item.advance; }
    // It doesn't fit: break at the last opportunity, or before this item if there was none.
    let at = line.last_break.unwrap_or(line.items.len() - 1);
    let carried = line.items.split_off(at + 1);
    if line.tab.as_ref().is_some_and(|t| t.index > at) { line.tab = None; }
    if line.tab.is_some() { line.place_tab(); } else { line.used = widths(&line.items); }
    if let Some(last) = line.items.last_mut().filter(|l| l.soft_hyphen) {
      last.advance = last.hyphen_width;
      last.text = "-".into();
      last.show_hyphen = true;
    }
    finish(&mut lines, &mut line, End::Wrap);
    for c in carried {
      line.used += c.advance;
      if c.break_after == Some(true) { line.last_break = Some(line.items.len()); }
      line.items.push(c);
    }
    i -= 1;
  }
  finish(&mut lines, &mut line, End::End);
  for l in &mut lines { settle(l, props, &mark, opts); }
  lines
}

/// A line's height, baseline and alignment.
fn settle(l: &mut Line, props: &Props, mark: &Look, opts: &Opts) {
  let spacing = &props.spacing;
  let (mut ascent, mut descent, mut picture) = (0.0f64, 0.0f64, 0.0f64);
  let mut font_single = 0.0f64; // the text's own single line, which a Word multiple is measured from
  let mut consider = |m: &Metrics, size: f64, ascent: &mut f64, descent: &mut f64| {
    let m = line_metrics(m, size);
    *ascent = ascent.max(m.ascent);
    *descent = descent.max(m.descent);
    font_single = font_single.max(m.ascent + m.descent);
  };
  let size_of = |it: &Item| { let s = it.style.as_deref(); s.and_then(|s| s.size).unwrap_or(11.0) * if s.is_some_and(|s| s.script.is_some()) { 0.65 } else { 1.0 } };
  for it in &l.items {
    if let (Some(font), false) = (&it.font, it.zero_width) { consider(it.metrics.as_ref().unwrap_or(&font.metrics), size_of(it), &mut ascent, &mut descent); }
    if let Some(p) = &it.picture { picture = picture.max(p.height); }
  }
  if ascent == 0.0 {
    if let Some(g) = shape(" ", mark, opts.report).first() {
      if let Some(font) = &g.font { consider(&font.metrics, mark.size, &mut ascent, &mut descent); }
      // A line of pictures only: Word gives it no descent (the picture stands on the line's foot).
      if picture != 0.0 && props.word { ascent = 0.0; descent = 0.0; }
    }
  }
  // A picture sits on the baseline, its height all above it.
  ascent = ascent.max(picture);
  let single = ascent + descent;
  let value = spacing.line.unwrap_or(1.0);
  (l.height, l.baseline) = match spacing.rule {
    Rule::Auto if props.powerpoint => {
      // PowerPoint: a line is 1.2 times its largest font size (times its spacing), its descent below
      // the baseline.
      let largest = l.items.iter().filter(|it| it.font.is_some() && !it.zero_width).map(size_of).reduce(f64::max).unwrap_or(mark.size);
      let height = picture.max(1.2 * largest * value);
      (height, height - descent)
    }
    Rule::Auto => {
      // Word adds a multiple's extra as the text's (a picture's height isn't multiplied), and puts it
      // below the text (the baseline stays at the ascent); a multiple under one takes it from the top.
      let height = if props.word { single + font_single * (value - 1.0) } else { single * value };
      (height, if props.word && value >= 1.0 { ascent } else { height - descent })
    }
    Rule::Exact => (value, value - descent * (value / single.max(EPS)).min(1.0)),
    Rule::AtLeast => { let height = single.max(value); (height, height - descent) }
  };

  // Trailing spaces hang past the margin; they don't count for alignment.
  let end = l.items.iter().rposition(|it| !it.space && it.hard_break.is_none()).map_or(0, |i| i + 1);
  let extra = l.width - widths(&l.items[..end]);
  l.offset = match props.align { Align::Center => extra / 2.0, Align::Right => extra, _ => 0.0 };
  let distribute = props.align == Align::Distribute;
  if (distribute || props.align == Align::Both) && ((extra > 0.0 && (matches!(l.end, End::Wrap | End::Break(BreakKind::Line)) || distribute)) || extra < -EPS) {
    // Justified: the extra spread over the spaces after the last tab (or, for a line that fitted by
    // squeezing, taken from them, on any line).
    let from = l.items[..end].iter().rposition(|it| it.tab).map_or(0, |i| i + 1);
    let spaces = l.items[from..end].iter().filter(|it| it.space).count();
    if spaces > 0 { for s in l.items[from..end].iter_mut().filter(|it| it.space) { s.advance += extra / spaces as f64; } }
    else if distribute && end > from + 1 {
      let n = (end - 1 - from) as f64;
      for g in &mut l.items[from..end - 1] { g.advance += extra / n; }
    }
  }
}

// --- Pages ---------------------------------------------------------------------------------------

/// Something laid out, with its place.
pub enum Laid<'d> {
  Line { x: f64, top: f64, line: Rc<Line> },
  Box { x: f64, top: f64, width: f64, height: f64, props: &'d Props, first: bool, last: bool },
  Row { table: &'d Table, row: Rc<LaidRow<'d>>, top: f64 },
}
pub struct LaidRow<'d> { cells: Vec<LaidCell<'d>>, pub height: f64, index: usize, border_top: f64, header: bool }
struct LaidCell<'d> { cell: &'d Cell_, x: f64, width: f64, col: usize, margin: [f64; 4], content: LaidBlocks<'d>, height: f64 }
pub struct LaidBlocks<'d> { pub height: f64, pub items: Vec<Laid<'d>> }

#[derive(Clone, Copy, Default)]
struct Area { left: f64, top: f64, width: f64, bottom: f64 }
struct LaidPage<'d> { section: usize, number: i64, items: Vec<Laid<'d>>, footnotes: Vec<String>, blank: bool, first_of_section: bool, area: Area, column: usize, y: f64, column_top: f64 }
#[derive(Clone, Copy)]
struct ColumnBox { x: f64, width: f64, bottom: f64 }

struct Pager<'d> {
  doc: &'d Document,
  report: &'d Report,
  pages: Vec<LaidPage<'d>>,
  number: i64,
  restart: Option<i64>,
  /// The space after the last paragraph placed, which the next one's space before is measured
  /// against (Word: see `Props::word`), carried from one section to the next.
  previous_after: f64,
}

fn same_style(a: &Block, b: &Props) -> bool { matches!(a, Block::Paragraph(p) if p.props.style_id == b.style_id) }
/// The space after a paragraph: none before one of the same style, when it asks.
fn after_of(props: &Props, next: Option<&Block>) -> f64 { if props.spacing.contextual && next.is_some_and(|n| same_style(n, props)) { 0.0 } else { props.spacing.after } }
/// The space before one: none after one of the same style, when it asks; and Word leaves the larger
/// of the space after the paragraph above and this one's space before, not both.
fn before_of(props: &Props, previous: Option<&Block>, previous_after: f64) -> f64 {
  let before = if props.spacing.contextual && previous.is_some_and(|p| same_style(p, props)) { 0.0 } else { props.spacing.before };
  if props.word { (before - previous_after).max(0.0) } else { before }
}

fn paginate<'d>(doc: &'d Document, report: &'d Report) -> Vec<LaidPage<'d>> {
  let mut p = Pager { doc, report, pages: Vec::new(), number: 0, restart: None, previous_after: 0.0 };
  for (si, section) in doc.sections.iter().enumerate() {
    if section.page_start.is_some() { p.restart = section.page_start; }
    if section.start == Start::Continuous && si > 0 {
      // A continuous section starts below the last one, with its own columns.
      let page = p.page();
      page.section = si;
      page.column = 0;
      let (number, first) = (page.number, page.first_of_section);
      let area = body_area(section, number, first, doc, report);
      let page = p.page();
      page.area = Area { top: page.y, ..area };
      page.column_top = page.y;
    } else {
      p.new_page(si);
      // Starting on an odd or even page adds a blank one when needed.
      let odd = p.page().number % 2 != 0;
      if (section.start == Start::OddPage && !odd) || (section.start == Start::EvenPage && odd) { p.page().blank = true; p.new_page(si); }
      // A new section's page keeps its first paragraph's space before, as a page break does.
      if let Some(Block::Paragraph(first)) = section.blocks.first() { first.after_break.set(true); }
    }
    p.flow(&section.blocks, si);
  }
  p.pages
}

impl<'d> Pager<'d> {
  fn page(&mut self) -> &mut LaidPage<'d> { self.pages.last_mut().expect("a page") }
  fn opts(&self) -> Opts<'d> { Opts::new(self.report, self.doc.default_tab) }

  fn new_page(&mut self, section: usize) {
    self.number = self.restart.take().unwrap_or(self.number + 1);
    let first = !self.pages.iter().any(|p| p.section == section);
    let area = body_area(&self.doc.sections[section], self.number, first, self.doc, self.report);
    self.pages.push(LaidPage { section, number: self.number, items: Vec::new(), footnotes: Vec::new(), blank: false, first_of_section: first, area, column: 0, y: area.top, column_top: area.top });
  }

  fn column_box(&mut self) -> ColumnBox {
    let notes = self.footnote_height();
    let doc = self.doc;
    let page = self.page();
    let cols = doc.sections[page.section].columns;
    let count = cols.count.max(1);
    let width = (page.area.width - cols.space * (count - 1) as f64) / count as f64;
    ColumnBox { x: page.area.left + page.column as f64 * (width + cols.space), width, bottom: page.area.bottom - notes }
  }

  fn next_column(&mut self, section: usize) {
    let count = self.doc.sections[section].columns.count.max(1);
    let page = self.page();
    if page.column < count - 1 { page.column += 1; page.y = page.column_top; } else { self.new_page(section); }
  }

  /// Blocks into the current page and column: paragraphs line by line (keeping lines together, and
  /// with the next paragraph, as asked; no widowed or orphaned single line), tables row by row.
  fn flow(&mut self, blocks: &'d [Block], section: usize) {
    for (b, block) in blocks.iter().enumerate() {
      let para = match block {
        Block::Table(table) => { self.flow_table(table, section); self.previous_after = 0.0; continue; }
        Block::Paragraph(para) => para,
      };
      let props = &para.props;
      if props.page_break_before && !self.page().items.is_empty() { self.new_page(section); }
      let area = self.column_box();
      let opts = self.opts();
      let lines: Vec<Rc<Line>> = layout_paragraph(para, area.width, &opts).into_iter().map(Rc::new).collect();
      let mut before = before_of(props, b.checked_sub(1).map(|i| &blocks[i]), self.previous_after);
      let after = after_of(props, blocks.get(b + 1));
      // Space before is dropped at the top of a page the paragraph flowed onto (not the first page).
      let many = self.pages.len() > 1;
      let page = self.page();
      if page.y <= page.column_top + EPS && many && !para.after_break.get() { before = 0.0; }
      let room = |b: Option<&Option<Border>>| b.and_then(|b| b.as_ref()).map_or(0.0, |b| b.width() + b.space);
      let border_top = room(props.borders.as_ref().map(|b| &b.top));
      let border_bottom = room(props.borders.as_ref().map(|b| &b.bottom));

      // Keep with next: this paragraph and the first lines of the next must share a page.
      let keep_next = props.keep_next && b + 1 < blocks.len();
      let mut next_first = 0.0;
      if let (true, Some(Block::Paragraph(next))) = (keep_next, blocks.get(b + 1)) {
        next_first = next.props.spacing.before + layout_paragraph(next, area.width, &opts).iter().take(2).fold(0.0, |h, l| h + l.height);
      }
      let full = before + border_top + lines.iter().fold(0.0, |h, l| h + l.height) + border_bottom + after;
      let page = self.page();
      if (props.keep_lines || keep_next) && page.y + full + next_first > area.bottom + EPS && page.y > page.column_top + EPS {
        self.next_column(section);
        before = 0.0;
      }
      let mut at = self.page().y + before;
      let mut first = true;
      let mut index = 0;
      while index < lines.len() {
        let current = self.column_box();
        let top = at + if first { border_top } else { 0.0 };
        // Lines that fit here.
        let mut fit = 0;
        let mut y = top;
        while index + fit < lines.len() && y + lines[index + fit].height <= current.bottom + EPS { y += lines[index + fit].height; fit += 1; }
        let page = self.page();
        let at_top = page.y <= page.column_top + EPS;
        if fit == 0 && at_top { fit = 1; } // a line taller than the page still goes somewhere
        if !props.no_widow_control && fit < lines.len() - index && lines.len() >= 2 {
          // Orphan: only the first line here; widow: only the last line on the next page.
          if index == 0 && fit == 1 && !at_top { fit = 0; } else if lines.len() - index - fit == 1 && fit >= 2 { fit -= 1; }
        }
        if fit == 0 {
          self.next_column(section);
          at = self.page().y;
          first = false;
          continue;
        }
        let mut ly = top;
        for line in &lines[index..index + fit] {
          let page = self.page();
          page.items.push(Laid::Line { x: current.x, top: ly, line: line.clone() });
          for id in line.items.iter().filter_map(|g| g.footnote.as_ref()) { if !page.footnotes.contains(id) { page.footnotes.push(id.clone()); } }
          ly += line.height;
        }
        // Shading and borders around this page's part of it.
        if props.shading.is_some() || props.borders.is_some() {
          let space = |b: fn(&Borders) -> &Option<Border>| props.borders.as_ref().and_then(|x| b(x).as_ref()).map_or(0.0, |b| b.space);
          let x = current.x + props.indent.left - space(|b| &b.left);
          let right = current.x + current.width - props.indent.right + space(|b| &b.right);
          let box_top = if first { at } else { top };
          let last = index + fit >= lines.len();
          self.page().items.push(Laid::Box { x, top: box_top, width: right - x, height: ly - box_top, props, first, last });
        }
        index += fit;
        self.page().y = ly;
        first = false;
        if index < lines.len() { self.next_column(section); at = self.page().y; }
        // A page or column break inside the paragraph.
        match lines[index - 1].end {
          End::Break(BreakKind::Page) => {
            self.new_page(section);
            at = self.page().y;
            if let Some(Block::Paragraph(next)) = blocks.get(b + 1) { next.after_break.set(true); }
          }
          End::Break(BreakKind::Column) => { self.next_column(section); at = self.page().y; }
          _ => {}
        }
      }
      self.page().y += border_bottom + after;
      self.previous_after = after;
    }
  }

  fn footnote_height(&self) -> f64 {
    let Some(page) = self.pages.last().filter(|p| !p.footnotes.is_empty()) else { return 0.0 };
    let opts = Opts::new(self.report, 36.0);
    // (12: the separator and its space.)
    page.footnotes.iter().filter_map(|id| self.doc.footnotes.get(id)).flatten().fold(12.0, |h, block| match block {
      Block::Paragraph(p) => h + (layout_paragraph(p, page.area.width, &opts).iter().fold(0.0, |s, l| s + l.height) + p.props.spacing.after),
      Block::Table(_) => h,
    })
  }

  /// Tables: rows placed one after another, each row as tall as its tallest cell; a row that doesn't
  /// fit goes to the next page, header rows repeating.
  fn flow_table(&mut self, table: &'d Table, section: usize) {
    let area = self.column_box();
    let total = table.grid.iter().fold(0.0, |a, b| a + b);
    let x0 = match table.align {
      Align::Center => area.x + (area.width - total) / 2.0,
      Align::Right => area.x + area.width - total,
      _ => area.x + table.indent + word_shift(table),
    };
    let opts = self.opts();
    let rows: Vec<_> = (0..table.rows.len()).map(|r| Rc::new(measure_row(table, r, x0, &opts, true))).collect();
    let headers = rows.iter().take_while(|r| r.header).count();
    for (r, row) in rows.iter().enumerate() {
      let current = self.column_box();
      let page = self.page();
      if page.y + row.height > current.bottom + EPS && page.y > page.column_top + EPS {
        self.next_column(section);
        if r > 0 && r >= headers { for h in &rows[..headers] { self.place_row(table, h); } }
      }
      self.place_row(table, row);
    }
    self.page().y += table.space_after;
  }

  fn place_row(&mut self, table: &'d Table, row: &Rc<LaidRow<'d>>) {
    let page = self.page();
    page.items.push(Laid::Row { table, row: row.clone(), top: page.y });
    page.y += row.height;
  }
}

/// A row's cells laid out from `x0`, and its height. `merged` leaves vertically merged cells out of it.
fn measure_row<'d>(table: &'d Table, index: usize, x0: f64, opts: &Opts, merged: bool) -> LaidRow<'d> {
  let row = &table.rows[index];
  let grid = |range: std::ops::Range<usize>| table.grid.get(range.start.min(table.grid.len())..range.end.min(table.grid.len())).unwrap_or_default().iter().fold(0.0, |a, b| a + b);
  let mut col = 0;
  let mut cells = Vec::new();
  for cell in &row.cells {
    let (x, width) = (x0 + grid(0..col), grid(col..col + cell.span));
    let (own, all) = (&cell.margin, &table.cell_margin);
    let margin = [own.top.or(all.top).unwrap_or(0.0), own.right.or(all.right).unwrap_or(5.4), own.bottom.or(all.bottom).unwrap_or(0.0), own.left.or(all.left).unwrap_or(5.4)];
    let content = layout_blocks(&cell.blocks, (width - margin[3] - margin[1]).max(1.0), opts);
    let height = content.height + margin[0] + margin[2];
    cells.push(LaidCell { cell, x, width, col, margin, content, height });
    col += cell.span;
  }
  let (top, bottom) = row_borders(table, &cells, index);
  let mut height = cells.iter().filter(|c| !merged || c.cell.merge.is_none()).fold(0.0, |h: f64, c| h.max(c.height));
  if row.exact { height = row.height.unwrap_or(height); } else { height = (height + (top + bottom)).max(row.height.unwrap_or(0.0)); }
  LaidRow { cells, height, index, border_top: top, header: row.header }
}

/// Blocks laid out in a box `width` wide, not paginated (a table cell's content, a header), placed
/// from the box's top left.
pub fn layout_blocks<'d>(blocks: &'d [Block], width: f64, opts: &Opts) -> LaidBlocks<'d> {
  let mut items = Vec::new();
  let mut y = 0.0;
  let mut previous_after = 0.0;
  for (i, block) in blocks.iter().enumerate() {
    match block {
      Block::Paragraph(para) => {
        let props = &para.props;
        y += before_of(props, i.checked_sub(1).map(|i| &blocks[i]), previous_after);
        let top = y;
        for line in layout_paragraph(para, width, opts) {
          let height = line.height;
          items.push(Laid::Line { x: 0.0, top: y, line: Rc::new(line) });
          y += height;
        }
        if props.shading.is_some() || props.borders.is_some() {
          let Indent { left, right, .. } = props.indent;
          items.insert(0, Laid::Box { x: left, top, width: width - left - right, height: y - top, props, first: true, last: true });
        }
        previous_after = after_of(props, blocks.get(i + 1));
        y += previous_after;
      }
      Block::Table(table) => {
        for r in 0..table.rows.len() {
          let row = measure_row(table, r, table.indent + word_shift(table), opts, false);
          let height = row.height;
          items.push(Laid::Row { table, row: Rc::new(row), top: y });
          y += height;
        }
        previous_after = 0.0;
      }
    }
  }
  LaidBlocks { height: y, items }
}

/// The body's box on a page of `section`: inside the margins, pushed down by a header taller than the
/// space above the margin (and up by a tall footer), as Word does.
fn body_area(section: &Section, number: i64, first: bool, doc: &Document, report: &Report) -> Area {
  let m = section.margin;
  let width = section.width - m.left - m.right;
  let opts = Opts { page: number.to_string(), pages: "99".into(), ..Opts::new(report, doc.default_tab) };
  let (mut top, mut bottom) = (m.top, section.height - m.bottom);
  let header = running(section, &section.headers, number, first, doc);
  if !header.is_empty() { top = top.max(m.header + layout_blocks(header, width, &opts).height); }
  let footer = running(section, &section.footers, number, first, doc);
  if !footer.is_empty() { bottom = bottom.min(section.height - m.footer - layout_blocks(footer, width, &opts).height); }
  Area { left: m.left, top, width, bottom }
}

/// Which header (or footer) a page shows: the first page's on the section's first page if it has a
/// different first page, the even one on even pages when the document has them, else the default.
fn running<'d>(section: &Section, set: &'d Running, number: i64, first: bool, doc: &Document) -> &'d [Block] {
  let which = if section.title_page && first { &set.first } else if doc.even_and_odd && number % 2 == 0 && set.even.is_some() { &set.even } else { &set.default };
  which.as_ref().map_or(&[], |b| &b[..])
}

// --- Drawing -------------------------------------------------------------------------------------

/// The pictures put in the PDF so far, each once however often it's drawn.
#[derive(Default)]
pub struct Pictures { added: Vec<(Rc<Vec<u8>>, usize)>, pub damaged: bool }
impl Pictures {
  fn get(&mut self, pdf: &mut Pdf, data: &Rc<Vec<u8>>) -> Option<usize> {
    if let Some((_, n)) = self.added.iter().find(|(d, _)| Rc::ptr_eq(d, data)) { return Some(*n); }
    match pdf.add_image(data) {
      Ok(n) => { self.added.push((data.clone(), n)); Some(n) }
      Err(_) => { self.damaged = true; None }
    }
  }
}

fn draw_page(pdf: &mut Pdf, page: &LaidPage, doc: &Document, total: usize, report: &Report, pictures: &mut Pictures) {
  let section = &doc.sections[page.section];
  let out = pdf.add_page(section.width, section.height);
  let opts = Opts { page: page.number.to_string(), pages: total.to_string(), ..Opts::new(report, doc.default_tab) };
  let m = section.margin;
  let inner = section.width - m.left - m.right;

  // Header and footer, with this page's number.
  let header = running(section, &section.headers, page.number, page.first_of_section, doc);
  if !header.is_empty() { draw(pdf, out, &layout_blocks(header, inner, &opts).items, m.left, m.header, pictures); }
  let footer = running(section, &section.footers, page.number, page.first_of_section, doc);
  if !footer.is_empty() {
    let laid = layout_blocks(footer, inner, &opts);
    draw(pdf, out, &laid.items, m.left, section.height - m.footer - laid.height, pictures);
  }
  if page.blank { return; }

  // Underneath first: paragraphs' shading and borders.
  for under in [true, false] {
    for item in page.items.iter().filter(|it| matches!(it, Laid::Box { .. }) == under) { draw(pdf, out, std::slice::from_ref(item), 0.0, 0.0, pictures); }
  }

  let (cols, area) = (section.columns, page.area);
  if cols.separator && cols.count > 1 {
    let width = (area.width - cols.space * (cols.count - 1) as f64) / cols.count as f64;
    for c in 1..cols.count {
      let x = area.left + c as f64 * (width + cols.space) - cols.space / 2.0;
      pdf.line(out, x, area.top, x, page.y, "#000000", 0.5, None);
    }
  }

  // Footnotes, under a short rule at the bottom of the body.
  if !page.footnotes.is_empty() {
    let notes: Vec<_> = page.footnotes.iter().map(|id| layout_blocks(doc.footnotes.get(id).map(Vec::as_slice).unwrap_or_default(), area.width, &opts)).collect();
    let mut y = area.bottom - notes.iter().fold(0.0, |h, n| h + n.height);
    pdf.line(out, area.left, y - 6.0, area.left + 144.0, y - 6.0, "#000000", 0.5, None);
    for laid in &notes { draw(pdf, out, &laid.items, area.left, y, pictures); y += laid.height; }
  }
}

pub fn draw(pdf: &mut Pdf, page: usize, items: &[Laid], dx: f64, dy: f64, pictures: &mut Pictures) {
  for item in items {
    match item {
      Laid::Line { x, top, line } => draw_line(pdf, page, line, x + dx, top + dy, pictures),
      Laid::Box { x, top, width, height, props, first, last } => {
        let (x, top) = (x + dx, top + dy);
        if let Some(s) = &props.shading { pdf.rect(page, x, top, *width, *height, &Paint::fill(s)); }
        let Some(b) = &props.borders else { continue };
        let mut edge = |on: bool, border: &Option<Border>, x1: f64, y1: f64, x2: f64, y2: f64| {
          let Some(b) = border.as_ref().filter(|b| on && b.style.as_deref() != Some("none")) else { return };
          let dash: Option<&[f64]> = match b.style.as_deref() { Some("dotted") => Some(&[1.0, 2.0]), Some("dashed") => Some(&[3.0, 2.0]), _ => None };
          pdf.line(page, x1, y1, x2, y2, b.color(), b.width(), dash);
        };
        edge(*first, &b.top, x, top, x + width, top);
        edge(*last, &b.bottom, x, top + height, x + width, top + height);
        edge(true, &b.left, x, top, x, top + height);
        edge(true, &b.right, x + width, top, x + width, top + height);
      }
      Laid::Row { table, row, top } => draw_row(pdf, page, table, row, dx, top + dy, pictures),
    }
  }
}

/// Consecutive glyphs of one look, drawn as one run with its underline, strike and highlight.
struct Run<'l> { x: f64, glyphs: Vec<&'l Item> }

fn draw_run(pdf: &mut Pdf, page: usize, run: Option<Run>, top: f64, height: f64, baseline: f64) {
  let Some(run) = run else { return };
  let Some(&head) = run.glyphs.first() else { return };
  let plain = Style::default();
  let s = head.style.as_deref().unwrap_or(&plain);
  let (x, size) = (run.x, head.size);
  let own = s.size.unwrap_or(11.0);
  let baseline = baseline + match s.script { Some(Script::Super) => -own * 0.33, Some(Script::Sub) => own * 0.14, None => 0.0 };
  let width = run.glyphs.iter().fold(0.0, |w, g| w + g.advance);
  let color = s.color.as_deref().unwrap_or("#000000");
  if let Some(fill) = s.highlight.as_ref().or(s.shading.as_ref()) { pdf.rect(page, x, top, width, height, &Paint::fill(fill)); }
  if let Some(font) = &head.font {
    let placed: Vec<_> = run.glyphs.iter().map(|g| Placed { gid: g.gid, text: g.text.clone(), advance: g.advance }).collect();
    let bold = head.synthetic_bold;
    pdf.glyphs(page, font, size, x, baseline, &placed, &TextLook { color, render: if bold { 2 } else { 0 }, outline: if bold { size * 0.03 } else { 0.0 }, ..Default::default() });
  }
  let thin = (size * 0.05).max(0.5);
  if let Some(kind) = s.underline.as_deref().filter(|u| *u != "none") {
    let y = baseline + size * 0.12;
    let color = s.underline_color.as_deref().unwrap_or(color);
    let dash = match kind { "dotted" => Some([thin, thin * 2.0]), "dash" => Some([thin * 4.0, thin * 2.0]), _ => None };
    pdf.line(page, x, y, x + width, y, color, if kind == "thick" { thin * 2.0 } else { thin }, dash.as_ref().map(|d| &d[..]));
    if kind == "double" { pdf.line(page, x, y + thin * 2.0, x + width, y + thin * 2.0, color, thin, None); }
  }
  if s.strike || s.dstrike {
    let y = baseline - size * 0.27;
    pdf.line(page, x, y, x + width, y, color, thin, None);
    if s.dstrike { pdf.line(page, x, y - size * 0.08, x + width, y - size * 0.08, color, thin, None); }
  }
  if let Some(url) = &s.link { pdf.link(page, x, top, width, height, url); }
}

fn draw_line(pdf: &mut Pdf, page: usize, line: &Line, x: f64, top: f64, pictures: &mut Pictures) {
  let mut x = x + line.x + line.offset;
  let baseline = top + line.baseline;
  let mut run: Option<Run> = None;
  let mut look: Option<&Item> = None; // what the run is set in
  for g in &line.items {
    if g.hard_break.is_some() { continue; }
    if g.tab {
      draw_run(pdf, page, run.take(), top, line.height, baseline);
      draw_leader(pdf, page, g, x, baseline);
      x += g.advance;
      continue;
    }
    if let Some(p) = &g.picture {
      draw_run(pdf, page, run.take(), top, line.height, baseline);
      if let Some(image) = pictures.get(pdf, &p.data) { pdf.image(page, image, Rect { x, top: baseline - p.height, w: p.width, h: p.height }, None); }
      x += g.advance;
      continue;
    }
    let same = look.is_some_and(|l| {
      let font = match (&l.font, &g.font) { (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b), _ => false };
      let style = match (&l.style, &g.style) { (Some(a), Some(b)) => Rc::ptr_eq(a, b), (None, None) => true, _ => false };
      font && style && l.size == g.size
    });
    if run.is_none() || !same {
      draw_run(pdf, page, run.take(), top, line.height, baseline);
      run = Some(Run { x, glyphs: Vec::new() });
      look = Some(g);
    }
    if !g.zero_width && (!g.soft_hyphen || g.show_hyphen) { if let Some(r) = &mut run { r.glyphs.push(g); } }
    x += g.advance;
  }
  draw_run(pdf, page, run, top, line.height, baseline);
}

/// A tab's leader (dots, dashes or a line) across the space it takes.
fn draw_leader(pdf: &mut Pdf, page: usize, g: &Item, x: f64, baseline: f64) {
  let Some(leader) = g.stop.as_ref().and_then(|s| s.leader.as_deref()).filter(|l| *l != "none" && g.advance > 2.0) else { return };
  let look = look_of(&g.style);
  let color = g.style.as_ref().and_then(|s| s.color.as_deref()).unwrap_or("#000000");
  if matches!(leader, "underscore" | "heavy") { return pdf.line(page, x, baseline + 1.0, x + g.advance, baseline + 1.0, color, if leader == "heavy" { 1.2 } else { 0.5 }, None); }
  let dot = match leader { "hyphen" => "-", "middleDot" => "·", _ => "." };
  let shaped = text::shape(dot, &look, None);
  let Some((glyph, font)) = shaped.first().and_then(|s| Some((s, s.font.as_ref()?))) else { return };
  // As Word draws them: as many as fit, ending just short of what follows the tab (about a quarter of
  // a dot's width, 0.72pt at 11pt), whatever is left over before them.
  let step = glyph.advance;
  if step <= 0.0 { return; }
  let gap = step * 0.26;
  let count = ((g.advance - gap) / step).floor().clamp(0.0, 5000.0); // (a damaged file's tab can be endless)
  let start = x + g.advance - gap - count * step;
  let dots = vec![Placed { gid: glyph.gid, text: dot.into(), advance: step }; count as usize];
  pdf.glyphs(page, font, look.size, start, baseline, &dots, &TextLook { color, ..Default::default() });
}

/// Word sets a table half its left border's width to the right of its indent (its lines and text
/// alike), so the border's outer edge, not its middle, is on the indent.
fn word_shift(table: &Table) -> f64 {
  if !table.word { return 0.0; }
  let own = table.rows.first().and_then(|r| r.cells.first()).and_then(|c| c.borders.left.as_ref());
  shown(own.or(table.borders.left.as_ref())).map_or(0.0, |b| b.width() / 2.0)
}

#[derive(Clone, Copy)]
enum Side { Top, Bottom, Left, Right }
/// A cell's border on each side, as Word picks it: the cell's own, else the table's (its outer edges
/// on the table's edges, its inside lines between cells).
fn cell_border<'t>(table: &'t Table, c: &LaidCell<'t>, r: usize, side: Side) -> Option<&'t Border> {
  let (own, all) = (&c.cell.borders, &table.borders);
  let (own, outer, edge, inside) = match side {
    Side::Top => (&own.top, r == 0, &all.top, &all.inside_h),
    Side::Bottom => (&own.bottom, r + 1 >= table.rows.len(), &all.bottom, &all.inside_h),
    Side::Left => (&own.left, c.col == 0, &all.left, &all.inside_v),
    Side::Right => (&own.right, c.col + c.cell.span >= table.grid.len().max(1), &all.right, &all.inside_v),
  };
  own.as_ref().or(if outer { edge.as_ref() } else { inside.as_ref() })
}
fn shown(border: Option<&Border>) -> Option<&Border> { border.filter(|b| !matches!(b.style.as_deref(), Some("none" | "nil")) && b.width() > 0.0) }

/// The room a row's borders take (Word adds them to its height): the line along its top (the table's
/// top border on the first row, the line between rows after), and the table's bottom border under the
/// last row.
fn row_borders(table: &Table, cells: &[LaidCell], r: usize) -> (f64, f64) {
  let (mut top, mut bottom) = (0.0f64, 0.0f64);
  for c in cells.iter().filter(|c| c.cell.merge != Some(Merge::Continue)) {
    if let Some(b) = shown(cell_border(table, c, r, Side::Top)) { top = top.max(b.width()); }
    if r + 1 == table.rows.len() { if let Some(b) = shown(cell_border(table, c, r, Side::Bottom)) { bottom = bottom.max(b.width()); } }
  }
  (top, bottom)
}

/// A table row: each cell's shading, its content, then its borders.
fn draw_row(pdf: &mut Pdf, page: usize, table: &Table, row: &LaidRow, dx: f64, top: f64, pictures: &mut Pictures) {
  let r = row.index;
  let last = r + 1 == table.rows.len();
  let cells = || row.cells.iter().filter(|c| c.cell.merge != Some(Merge::Continue));
  for c in cells() {
    let x = c.x + dx;
    if let Some(s) = &c.cell.shading { pdf.rect(page, x, top, c.width, row.height, &Paint::fill(s)); }
    let y = match c.cell.valign {
      VAlign::Top => top + row.border_top + c.margin[0],
      VAlign::Center => top + (row.height - c.content.height) / 2.0,
      VAlign::Bottom => top + row.height - c.content.height - c.margin[2],
    };
    draw(pdf, page, &c.content.items, x + c.margin[3], y, pictures);
  }
  for c in cells() {
    let (x, right, foot) = (c.x + dx, c.x + dx + c.width, top + row.height);
    let mut edge = |border: Option<&Border>, x1: f64, y1: f64, x2: f64, y2: f64| if let Some(b) = shown(border) { pdf.line(page, x1, y1, x2, y2, b.color(), b.width(), None); };
    // Each line in the middle of the room it takes: a row draws the line along its top, the last row
    // the bottom one too; each cell its left, the last its right.
    let half = row.border_top / 2.0;
    edge(cell_border(table, c, r, Side::Top), x, top + half, right, top + half);
    if last {
      let b = cell_border(table, c, r, Side::Bottom);
      let half = shown(b).map_or(0.0, |b| b.width() / 2.0);
      edge(b, x, foot - half, right, foot - half);
    }
    edge(cell_border(table, c, r, Side::Left), x, top, x, foot);
    if c.col + c.cell.span >= table.grid.len().max(1) || c.cell.borders.right.is_some() { edge(cell_border(table, c, r, Side::Right), right, top, right, foot); }
  }
}
