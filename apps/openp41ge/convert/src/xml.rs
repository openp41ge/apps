//! A small XML reader for Office's parts: elements with their attributes and children, text kept
//! exactly (spaces matter in a document's runs). Names keep their prefixes ("w:p"), as Office's
//! prefixes are fixed in practice.
use crate::js;

#[derive(Debug, Default, Clone)]
pub struct Element { pub name: String, pub attrs: Vec<(String, String)>, pub children: Vec<Node> }
#[derive(Debug, Clone)]
pub enum Node { El(Element), Text(String) }

impl Element {
  pub fn attr(&self, name: &str) -> Option<&str> { self.attrs.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v.as_str()) }
  /// The name without its prefix.
  pub fn local(&self) -> &str { &self.name[self.name.find(':').map_or(0, |i| i + 1)..] }
  pub fn elements(&self) -> impl Iterator<Item = &Element> { self.children.iter().filter_map(|c| if let Node::El(e) = c { Some(e) } else { None }) }
}

fn decode(text: &str) -> String {
  if !text.contains('&') { return text.into(); }
  let mut out = String::with_capacity(text.len());
  let mut rest = text;
  while let Some(at) = rest.find('&') {
    out.push_str(&rest[..at]);
    rest = &rest[at..];
    let end = rest.find(';').filter(|&e| e > 1 && e < 12);
    let shown = end.and_then(|e| {
      let code = &rest[1..e];
      if let Some(hex) = code.strip_prefix("#x") { return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32); }
      if let Some(n) = code.strip_prefix('#') { return n.parse().ok().and_then(char::from_u32); }
      match code { "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''), _ => None }
    });
    match shown {
      Some(c) => { out.push(c); rest = &rest[end.unwrap() + 1..]; }
      None => { out.push('&'); rest = &rest[1..]; }
    }
  }
  out.push_str(rest);
  out
}

/// The document's root element.
pub fn parse(source: &[u8]) -> Option<Element> {
  let text = String::from_utf8_lossy(source);
  let b = text.as_bytes();
  let find = |what: &str, from: usize| text.get(from..).and_then(|t| t.find(what)).map(|i| i + from);
  let white = |i: usize| b.get(i).is_some_and(|c| c.is_ascii_whitespace());
  let mut stack = vec![Element { name: "#document".into(), ..Default::default() }];
  fn push(stack: &mut [Element], node: Node) { stack.last_mut().unwrap().children.push(node); }
  fn close(stack: &mut Vec<Element>) {
    if stack.len() > 1 { let e = stack.pop().unwrap(); push(stack, Node::El(e)); }
  }
  let mut at = 0;
  while at < b.len() {
    let Some(open) = find("<", at) else { push(&mut stack, Node::Text(decode(&text[at..]))); break };
    if open > at { push(&mut stack, Node::Text(decode(&text[at..open]))); }
    let rest = &text[open..];
    let past = |end: &str| find(end, open).map(|i| i + end.len()).unwrap_or(b.len());
    if rest.starts_with("<?") { at = past("?>"); }
    else if rest.starts_with("<!--") { at = past("-->"); }
    else if rest.starts_with("<![CDATA[") {
      at = past("]]>");
      let end = find("]]>", open).unwrap_or(b.len());
      push(&mut stack, Node::Text(text[open + 9..end].into()));
    }
    else if rest.starts_with("<!") { at = past(">"); }
    else if rest.starts_with("</") { close(&mut stack); at = past(">"); }
    else {
      // A start tag: its name, then attributes up to `>` or `/>`, quotes respected.
      let mut i = open + 1;
      while i < b.len() && !white(i) && b[i] != b'/' && b[i] != b'>' { i += 1; }
      let mut element = Element { name: text[open + 1..i].into(), ..Default::default() };
      let mut self_closing = false;
      loop {
        while white(i) { i += 1; }
        if i >= b.len() { break; }
        if b[i] == b'>' { i += 1; break; }
        if b[i] == b'/' {
          i += 1;
          if b.get(i) == Some(&b'>') { self_closing = true; i += 1; break; }
          continue;
        }
        let from = i;
        while i < b.len() && !white(i) && !matches!(b[i], b'=' | b'/' | b'>') { i += 1; }
        let name = &text[from..i];
        while white(i) { i += 1; }
        if b.get(i) == Some(&b'=') {
          i += 1;
          while white(i) { i += 1; }
          let Some(quote @ (b'"' | b'\'')) = b.get(i) else { continue };
          let end = b[i + 1..].iter().position(|c| c == quote).map_or(b.len(), |n| n + i + 1);
          element.attrs.push((name.into(), decode(&text[i + 1..end])));
          i = (end + 1).min(b.len());
        } else if !name.is_empty() { element.attrs.push((name.into(), String::new())); }
      }
      if self_closing { push(&mut stack, Node::El(element)); } else { stack.push(element); }
      at = i;
    }
  }
  while stack.len() > 1 { close(&mut stack); }
  stack.pop()?.children.into_iter().find_map(|c| if let Node::El(e) = c { Some(e) } else { None })
}

/// The first child element named `name`.
pub fn child<'a>(el: Option<&'a Element>, name: &str) -> Option<&'a Element> { el?.elements().find(|c| c.name == name) }
/// Every child element named `name`.
pub fn children<'a>(el: Option<&'a Element>, name: &str) -> Vec<&'a Element> { el.map(|e| e.elements().filter(|c| c.name == name).collect()).unwrap_or_default() }
/// Every child element.
pub fn elements(el: Option<&Element>) -> Vec<&Element> { el.map(|e| e.elements().collect()).unwrap_or_default() }
/// Every element named `name` anywhere under `el`, in document order.
pub fn descendants<'a>(el: Option<&'a Element>, name: &str) -> Vec<&'a Element> {
  fn walk<'a>(el: &'a Element, name: &str, out: &mut Vec<&'a Element>) {
    for c in el.elements() {
      if c.name == name { out.push(c); }
      walk(c, name, out);
    }
  }
  let mut out = Vec::new();
  if let Some(el) = el { walk(el, name, &mut out); }
  out
}
/// The text of an element and everything in it.
pub fn text_of(el: Option<&Element>) -> String {
  el.map(|e| e.children.iter().map(|c| match c { Node::Text(t) => t.clone(), Node::El(e) => text_of(Some(e)) }).collect()).unwrap_or_default()
}
pub fn attr<'a>(el: Option<&'a Element>, name: &str) -> Option<&'a str> { el?.attr(name) }
/// An attribute as a number, if it is one.
pub fn num(el: Option<&Element>, name: &str) -> Option<f64> {
  let value = attr(el, name).filter(|v| !v.is_empty())?;
  Some(js::number(value)).filter(|n| n.is_finite())
}
