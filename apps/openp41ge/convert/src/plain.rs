//! Plain text, Markdown and pictures as documents.
//!
//! Plain text is set as LibreOffice opens it: every line as it is, in a fixed-width font (Liberation
//! Mono, 10 points), on the paper size usual where the Mac is (Letter in the US and Canada, A4
//! elsewhere), with 2 cm margins.
//!
//! Markdown (CommonMark's common parts and GitHub's tables): headings, paragraphs, emphasis, code,
//! links, lists, quotes, rules and tables, set in a plain document style.
use crate::{flow::*, pdf::{Pdf, Rect}, Report};
use std::{collections::HashMap, rc::Rc};

const CM: f64 = 72.0 / 2.54;

/// A picture as a PDF: one page the picture's own size (at 96 pixels to the inch, as Office and
/// LibreOffice place a picture with no size of its own), the picture filling it.
pub fn image_to_pdf(data: &[u8]) -> Result<(Vec<u8>, usize), String> {
  let mut pdf = Pdf::default();
  let image = pdf.add_image(data)?;
  let (w, h) = pdf.image_size(image);
  let (w, h) = (w * 72.0 / 96.0, h * 72.0 / 96.0);
  let page = pdf.add_page(w, h);
  pdf.image(page, image, Rect { x: 0.0, top: 0.0, w, h }, None);
  Ok((pdf.finish(), 1))
}

fn paper(locale: &str) -> (f64, f64) {
  let region = locale.split(['-', '_', '.']).nth(1).unwrap_or_default().to_uppercase();
  if ["US", "CA", "MX", "PH", "CL", "CO", "VE"].contains(&region.as_str()) { (612.0, 792.0) } else { (595.3, 841.9) }
}

fn document(blocks: Vec<Block>, default_tab: f64, title: Option<String>, locale: &str) -> Document {
  let (width, height) = paper(locale);
  let margin = PageMargin { top: 2.0 * CM, right: 2.0 * CM, bottom: 2.0 * CM, left: 2.0 * CM, header: 1.25 * CM, footer: 1.25 * CM };
  Document { sections: vec![Section { width, height, margin, blocks, ..Default::default() }], footnotes: HashMap::new(), default_tab, even_and_odd: false, title, lang: None }
}

fn newlines(text: &str) -> String { text.replace("\r\n", "\n").replace('\r', "\n") }

pub fn text_to_pdf(text: &str, title: Option<String>, locale: &str, report: &Report) -> Result<(Vec<u8>, usize), String> {
  let style = Rc::new(Style { family: Some("Liberation Mono".into()), size: Some(10.0), ..Default::default() });
  let text = newlines(text);
  let blocks = text.strip_suffix('\n').unwrap_or(&text).split('\n').map(|line| {
    let mut content = Vec::new();
    for (i, part) in line.split('\t').enumerate() {
      if i > 0 { content.push(Inline::Tab(style.clone())); }
      if !part.is_empty() { content.push(Inline::Text(part.into(), style.clone())); }
    }
    Block::Paragraph(Paragraph { content, mark: Some(style.clone()), ..Default::default() })
  }).collect();
  Ok(render(document(blocks, 7.2 * 6.0, title, locale), report))
}

// --- Markdown ------------------------------------------------------------------------------------

fn body() -> Style { Style { family: Some("Liberation Sans".into()), size: Some(11.0), color: Some("#1d1d1f".into()), ..Default::default() } }
fn code() -> Style { Style { family: Some("Liberation Mono".into()), size: Some(9.5), color: Some("#1d1d1f".into()), ..Default::default() } }
const HEADINGS: [f64; 6] = [24.0, 18.0, 15.0, 13.0, 11.5, 11.0];
fn spacing(before: f64, after: f64, line: f64) -> Spacing { Spacing { before, after, line: Some(line), ..Default::default() } }
fn para(content: Vec<Inline>, props: Props, mark: Style) -> Paragraph { Paragraph { content, props, mark: Some(Rc::new(mark)), ..Default::default() } }
fn line(width: f64, color: &str, space: f64) -> Option<Border> { Some(Border { width: Some(width), color: Some(color.into()), style: None, space }) }

pub fn markdown_to_pdf(source: &str, title: Option<String>, locale: &str, report: &Report) -> Result<(Vec<u8>, usize), String> {
  let source = newlines(source);
  let lines: Vec<&str> = source.split('\n').collect();
  let blocks = blocks(&lines, 0, paper(locale).0).into_iter().map(|(b, _)| b).collect();
  Ok(render(document(blocks, 36.0, title, locale), report))
}

fn blank(line: &str) -> bool { line.trim().is_empty() }
fn leading(line: &str) -> usize { line.chars().take_while(|c| c.is_whitespace()).count() }
/// The line past up to three spaces, where a block's own marker must be.
fn opened(line: &str) -> Option<&str> { (leading(line) <= 3).then(|| line.trim_start()) }
fn unindented(line: &str, most: usize) -> &str { line.char_indices().find(|(i, c)| *i >= most || !c.is_whitespace()).map_or("", |(i, _)| &line[i..]) }

fn fence(line: &str) -> Option<&str> {
  let t = opened(line)?;
  let c = t.chars().next().filter(|c| matches!(c, '`' | '~'))?;
  let n = t.chars().take_while(|x| *x == c).count();
  (n >= 3).then(|| &t[..n])
}
fn heading(line: &str) -> Option<(usize, &str)> {
  let t = opened(line)?;
  let level = t.bytes().take_while(|b| *b == b'#').count();
  let rest = &t[level..];
  ((1..=6).contains(&level) && rest.starts_with(char::is_whitespace)).then(|| (level, rest.trim().trim_end_matches('#').trim_end()))
}
fn rule(line: &str) -> bool {
  let Some(t) = opened(line) else { return false };
  let Some(c) = t.chars().next().filter(|c| "-*_".contains(*c)) else { return false };
  t.chars().all(|x| x == c || x.is_whitespace()) && t.matches(c).count() >= 3
}
fn cells(line: &str) -> Vec<&str> {
  let t = line.trim();
  let t = t.strip_prefix('|').unwrap_or(t);
  t.strip_suffix('|').unwrap_or(t).split('|').map(str::trim).collect()
}
fn table_rule(line: &str) -> bool {
  !blank(line) && cells(line).iter().all(|c| { let c = c.strip_prefix(':').unwrap_or(c); let c = c.strip_suffix(':').unwrap_or(c); c.len() >= 2 && c.bytes().all(|b| b == b'-') })
}
struct ListItem<'a> { indent: usize, number: Option<u64>, rest: &'a str }
fn list_item(line: &str) -> Option<ListItem<'_>> {
  let indent = leading(line);
  let t = line.trim_start();
  let digits = t.bytes().take_while(u8::is_ascii_digit).count();
  let (number, rest) = if (1..=9).contains(&digits) { (t[..digits].parse().ok(), t[digits..].strip_prefix(['.', ')'])?) } else { (None, t.strip_prefix(['-', '*', '+'])?) };
  rest.starts_with(char::is_whitespace).then(|| ListItem { indent, number, rest: rest.trim_start() })
}
fn quote(line: &str) -> Option<&str> { opened(line)?.strip_prefix('>').map(|r| r.strip_prefix(char::is_whitespace).unwrap_or(r)) }

/// The blocks of some lines, each with whether it's a list's (already indented).
fn blocks(lines: &[&str], depth: usize, page_width: f64) -> Vec<(Block, bool)> {
  let mut out: Vec<(Block, bool)> = Vec::new();
  let push = |out: &mut Vec<(Block, bool)>, p: Paragraph| out.push((Block::Paragraph(p), false));
  let mut i = 0;
  while i < lines.len() {
    let text = lines[i];
    if blank(text) { i += 1; continue; }
    if let Some(mark) = fence(text) {
      i += 1;
      let from = i;
      while i < lines.len() && !lines[i].trim().starts_with(mark) { i += 1; }
      let inside = &lines[from..i];
      i += 1;
      for (k, l) in inside.iter().enumerate() {
        let props = Props { spacing: spacing(if k == 0 { 4.0 } else { 0.0 }, if k + 1 == inside.len() { 10.0 } else { 0.0 }, 1.15), shading: Some("#f3f3f6".into()), indent: Indent { left: 6.0, right: 6.0, first_line: 0.0 }, ..Default::default() };
        push(&mut out, para(if l.is_empty() { Vec::new() } else { vec![Inline::Text(l.to_string(), Rc::new(code()))] }, props, code()));
      }
    } else if let Some((level, title)) = heading(text) {
      let style = Style { size: Some(HEADINGS[level - 1]), bold: true, ..body() };
      push(&mut out, para(inline(title, &style), Props { spacing: spacing(if level <= 2 { 16.0 } else { 12.0 }, 6.0, 1.15), keep_next: true, ..Default::default() }, style));
      i += 1;
    } else if rule(text) {
      push(&mut out, para(Vec::new(), Props { borders: Some(Borders { bottom: line(0.75, "#c4c4cb", 0.0), ..Default::default() }), spacing: spacing(6.0, 12.0, 1.0), ..Default::default() }, Style { size: Some(4.0), ..body() }));
      i += 1;
    } else if text.contains('|') && lines.get(i + 1).is_some_and(|l| table_rule(l)) {
      let header = cells(text);
      let aligns: Vec<Align> = cells(lines[i + 1]).iter().map(|c| match (c.starts_with(':'), c.ends_with(':')) { (true, true) => Align::Center, (false, true) => Align::Right, _ => Align::Left }).collect();
      i += 2;
      let cols = header.len();
      let row = |cells: &[&str], head: bool| Row {
        header: head,
        cells: (0..cols).map(|c| {
          let style = Style { bold: head, ..body() };
          let props = Props { align: aligns.get(c).copied().unwrap_or_default(), spacing: spacing(0.0, 0.0, 1.15), ..Default::default() };
          Cell_ { shading: head.then(|| "#f3f3f6".into()), margin: Margin { top: Some(3.0), bottom: Some(3.0), left: Some(5.0), right: Some(5.0) }, blocks: vec![Block::Paragraph(para(inline(cells.get(c).unwrap_or(&""), &style), props, body()))], ..Default::default() }
        }).collect(),
        ..Default::default()
      };
      let mut rows = vec![row(&header, true)];
      while i < lines.len() && lines[i].contains('|') && !blank(lines[i]) { rows.push(row(&cells(lines[i]), false)); i += 1; }
      let border = || line(0.5, "#c4c4cb", 0.0);
      let width = page_width - 4.0 * CM;
      out.push((Block::Table(Table { borders: Borders { top: border(), bottom: border(), left: border(), right: border(), inside_h: border(), inside_v: border() }, space_after: 10.0, grid: vec![width / cols as f64; cols], rows, ..Default::default() }), false));
    } else if quote(text).is_some() {
      let mut inside = Vec::new();
      while let Some(l) = lines.get(i).and_then(|l| quote(l)) { inside.push(l); i += 1; }
      for (mut b, listed) in blocks(&inside, depth + 1, page_width) {
        if let Block::Paragraph(p) = &mut b {
          p.props.indent.left += 14.0;
          p.props.borders = Some(Borders { left: line(3.0, "#d1d1d6", 8.0), ..Default::default() });
          for c in &mut p.content { if let Inline::Text(_, s) | Inline::Tab(s) = c { *s = Rc::new(Style { color: Some("#6e6e73".into()), ..(**s).clone() }); } }
        }
        out.push((b, listed));
      }
    } else if let Some(ListItem { indent: base, number, .. }) = list_item(text) {
      // Bullets or numbers, items continuing on indented lines, nested lists inside.
      let mut number = number.unwrap_or(1);
      while let Some(item) = lines.get(i).and_then(|l| list_item(l)).filter(|m| m.indent == base) {
        let mut inside = vec![item.rest];
        i += 1;
        while i < lines.len() && !blank(lines[i]) && !list_item(lines[i]).is_some_and(|m| m.indent <= base) { inside.push(unindented(lines[i], base + 4)); i += 1; }
        let left = 18.0 * (depth + 1) as f64;
        let marker = if item.number.is_some() { number += 1; format!("{}.", number - 1) } else { ["•", "◦", "▪"][depth % 3].into() };
        for (k, (mut b, listed)) in blocks(&inside, depth + 1, page_width).into_iter().enumerate() {
          if let (Block::Paragraph(p), false) = (&mut b, listed) {
            p.props.indent = Indent { left, first_line: if k == 0 { -14.0 } else { 0.0 }, right: 0.0 };
            p.props.spacing = spacing(0.0, 3.0, 1.2);
            p.props.tabs = vec![Stop { pos: left, align: TabAlign::Left, leader: None, implicit: false }];
            let style = Rc::new(body());
            if k == 0 { p.label = vec![Inline::Text(marker.clone(), style.clone()), Inline::Tab(style)]; }
            out.push((b, true));
          } else { out.push((b, listed)); }
        }
        while i < lines.len() && blank(lines[i]) && lines.get(i + 1).and_then(|l| list_item(l)).is_some_and(|m| m.indent == base) { i += 1; }
      }
      if let (Some((Block::Paragraph(p), _)), 0) = (out.last_mut(), depth) { p.props.spacing.after = 8.0; }
    } else {
      // A paragraph: lines until a blank one or another block starts.
      let from = i;
      i += 1;
      while i < lines.len() && !blank(lines[i]) && heading(lines[i]).is_none() && quote(lines[i]).is_none() && fence(lines[i]).is_none() && !rule(lines[i]) && list_item(lines[i]).is_none() { i += 1; }
      push(&mut out, para(inline(&lines[from..i].join("\n"), &body()), Props { spacing: spacing(0.0, 8.0, 1.2), ..Default::default() }, body()));
    }
  }
  out
}

/// Emphasis, strong, code, links and line breaks in a paragraph's text.
fn inline(text: &str, base: &Style) -> Vec<Inline> {
  let shared = Rc::new(base.clone());
  let mut out = Vec::new();
  let mut plain = String::new();
  let mut at = 0;
  // What's between a marker and the next one like it, on one line and not empty.
  let between = |from: usize, marker: &str| {
    let inside = &text[from..];
    let first = inside.chars().next().filter(|c| *c != '\n')?.len_utf8();
    let end = first + inside[first..].find(marker)?;
    (!inside[..end].contains('\n')).then(|| &inside[..end])
  };
  while at < text.len() {
    let rest = &text[at..];
    let mut found: Option<(usize, Vec<Inline>)> = None;
    if let Some(m) = ["**", "__"].into_iter().find(|m| rest.starts_with(m)) {
      found = between(at + 2, m).map(|s| (s.len() + 4, inline(s, &Style { bold: true, ..base.clone() })));
    }
    if found.is_none() {
      found = match rest.as_bytes()[0] {
        c @ (b'*' | b'_') if !rest[1..].starts_with(char::is_whitespace) => between(at + 1, if c == b'*' { "*" } else { "_" }).map(|s| (s.len() + 2, inline(s, &Style { italic: true, ..base.clone() }))),
        b'`' => rest[1..].find('`').filter(|n| *n > 0).map(|n| (n + 2, vec![Inline::Text(rest[1..1 + n].into(), Rc::new(Style { size: base.size.map(|s| s * 0.9), shading: Some("#f3f3f6".into()), ..code() }))])),
        b'[' => link(rest).map(|(n, shown, url)| (n, inline(shown, &Style { color: Some("#2f6fde".into()), underline: Some("single".into()), link: Some(url.into()), ..base.clone() }))),
        b' ' | b'\\' => {
          let n = if rest.starts_with('\\') { 1 } else { rest.bytes().take_while(|b| *b == b' ').count() };
          (rest[n..].starts_with('\n') && (n >= 2 || rest.starts_with('\\'))).then(|| (n + 1, vec![Inline::Break(BreakKind::Line)]))
        }
        b'\n' => Some((1, vec![Inline::Text(" ".into(), shared.clone())])),
        _ => None,
      };
    }
    match found {
      Some((n, items)) => {
        if !plain.is_empty() { out.push(Inline::Text(std::mem::take(&mut plain), shared.clone())); }
        out.extend(items);
        at += n;
      }
      None => { let c = rest.chars().next().unwrap_or(' '); plain.push(c); at += c.len_utf8(); }
    }
  }
  if !plain.is_empty() { out.push(Inline::Text(plain, shared)); }
  out
}

/// `[words](address "title")` at the text's start: how long it is, its words and its address.
fn link(text: &str) -> Option<(usize, &str, &str)> {
  let close = text.find(']').filter(|n| *n > 1)?;
  let rest = text[close + 1..].strip_prefix('(')?;
  let end = rest.find(|c: char| c == ')' || c.is_whitespace()).filter(|n| *n > 0)?;
  let mut after = &rest[end..];
  if let Some(title) = after.trim_start().strip_prefix('"').filter(|_| !after.starts_with(')')) { after = &title[title.find('"')? + 1..]; }
  after.starts_with(')').then(|| (text.len() - after.len() + 1, &text[1..close], &rest[..end]))
}
