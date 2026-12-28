//! The languages that aren't programs: JSON, YAML, TOML, HTML (and XML), CSS, Markdown and
//! Dockerfiles, each lexed its own way. Code inside them (HTML's scripts and styles, Markdown's
//! fenced code, a Dockerfile's RUN lines) is lexed as its own language.

use crate::lang::Lang;
use crate::{Kind, Token};

pub fn lex(lang: Lang, text: &str) -> Vec<Token> {
  let mut out = Vec::with_capacity(text.len() / 4);
  match lang {
    Lang::Json => json(text, 0, &mut out),
    Lang::Yaml => yaml(text, &mut out),
    Lang::Toml => toml(text, &mut out),
    Lang::Html => html(text, &mut out),
    Lang::Css => css(text, 0, &mut out),
    Lang::Markdown => markdown(text, &mut out),
    Lang::Dockerfile => dockerfile(text, &mut out),
    _ => {}
  }
  out.sort_by_key(|t| t.start);
  out
}

fn push(out: &mut Vec<Token>, start: usize, end: usize, kind: Kind) { if end > start { out.push(Token { start, end, kind, binding: None }); } }
/// Another language's tokens for a stretch of this file.
fn embed(lang: Lang, text: &str, from: usize, to: usize, out: &mut Vec<Token>) {
  let inner = if lang.is_markup() { lex(lang, &text[from..to]) } else { crate::lex::lex(lang, &text[from..to]) };
  out.extend(inner.into_iter().map(|t| Token { start: t.start + from, end: t.end + from, ..t }));
}
fn word_end(s: &str, from: usize, ok: impl Fn(char) -> bool) -> usize { s[from..].find(|c: char| !ok(c)).map_or(s.len(), |n| from + n) }
/// A quoted string from `at` (its quote), escapes and all: where it ends.
fn string_end(s: &str, at: usize, escapes: bool) -> usize {
  let b = s.as_bytes();
  let q = b[at];
  let mut i = at + 1;
  while i < b.len() {
    if escapes && b[i] == b'\\' { i += 2; continue; }
    if b[i] == q { return i + 1; }
    if b[i] == b'\n' && q != b'`' { return i; }
    i += 1;
  }
  b.len()
}
fn scalar_kind(v: &str) -> Kind {
  let v = v.trim();
  if matches!(v, "true" | "false" | "null" | "~" | "yes" | "no" | "on" | "off" | "True" | "False" | "Null" | "NULL" | "TRUE" | "FALSE") { Kind::Constant }
  else if !v.is_empty() && (v.parse::<f64>().is_ok() || (v.starts_with("0x") && v.len() > 2) || v.chars().next().is_some_and(|c| c.is_ascii_digit()) && v.chars().all(|c| c.is_ascii_digit() || "-:.TZ+_".contains(c))) { Kind::Number }
  else { Kind::String }
}

fn json(s: &str, base: usize, out: &mut Vec<Token>) {
  let b = s.as_bytes();
  let mut i = 0;
  while i < b.len() {
    let c = b[i];
    if c.is_ascii_whitespace() { i += 1; continue; }
    if s[i..].starts_with("//") { let e = s[i..].find('\n').map_or(s.len(), |n| i + n); push(out, base + i, base + e, Kind::Comment); i = e; continue; }
    if s[i..].starts_with("/*") { let e = s[i + 2..].find("*/").map_or(s.len(), |n| i + n + 4); push(out, base + i, base + e, Kind::Comment); i = e; continue; }
    if c == b'"' || c == b'\'' {
      let e = string_end(s, i, true);
      // (A key, if a : follows.)
      let key = s[e..].trim_start().starts_with(':');
      push(out, base + i, base + e, if key { Kind::Property } else { Kind::String });
      i = e.max(i + 1);
      continue;
    }
    if c == b'-' || c.is_ascii_digit() { let e = word_end(s, i + 1, |c| c.is_ascii_alphanumeric() || "+-.".contains(c)); push(out, base + i, base + e, Kind::Number); i = e; continue; }
    if c.is_ascii_alphabetic() { let e = word_end(s, i, |c| c.is_ascii_alphanumeric() || c == '_'); push(out, base + i, base + e, if matches!(&s[i..e], "true" | "false" | "null") { Kind::Constant } else { Kind::Property }); i = e; continue; }
    let n = s[i..].chars().next().map_or(1, char::len_utf8);
    push(out, base + i, base + i + n, Kind::Punctuation);
    i += n;
  }
}

fn yaml(s: &str, out: &mut Vec<Token>) {
  let mut at = 0;
  let mut block: Option<usize> = None; // a block scalar's indent: its lines are a string
  for line in s.split_inclusive('\n') {
    let start = at;
    at += line.len();
    let body = line.trim_end_matches(['\n', '\r']);
    let indent = body.len() - body.trim_start().len();
    if let Some(i) = block {
      if body.trim().is_empty() || indent > i { push(out, start + indent, start + body.len(), Kind::String); continue; }
      block = None;
    }
    let t = &body[indent..];
    if t.is_empty() { continue; }
    if t.starts_with('#') { push(out, start + indent, start + body.len(), Kind::Comment); continue; }
    if t == "---" || t == "..." || t.starts_with("--- ") { push(out, start + indent, start + indent + 3, Kind::Keyword); continue; }
    let mut p = indent;
    // List items' dashes.
    while body[p..].starts_with("- ") || &body[p..] == "-" { push(out, start + p, start + p + 1, Kind::Punctuation); p += 1; p += body[p..].len() - body[p..].trim_start().len(); }
    // A key, then its value.
    let rest = &body[p..];
    let key_end = if rest.starts_with('"') || rest.starts_with('\'') { let e = string_end(rest, 0, rest.starts_with('"')); rest[e..].starts_with(':').then_some(e) } else { find_key(rest) };
    if let Some(k) = key_end {
      push(out, start + p, start + p + k, Kind::Property);
      push(out, start + p + k, start + p + k + 1, Kind::Punctuation);
      p += k + 1;
    }
    yaml_value(body, p, start, out, &mut block, indent);
  }
}
/// Where a YAML key ends (its colon), if the line has one before its value.
fn find_key(r: &str) -> Option<usize> {
  if r.starts_with(['[', '{', '&', '*', '!', '|', '>', '#']) { return None; }
  let b = r.as_bytes();
  for i in 0..b.len() {
    if b[i] == b':' && (i + 1 == b.len() || b[i + 1] == b' ' || b[i + 1] == b'\t') { return Some(i); }
    if b[i] == b'#' && i > 0 && b[i - 1] == b' ' { return None; }
  }
  None
}
fn yaml_value(body: &str, mut p: usize, start: usize, out: &mut Vec<Token>, block: &mut Option<usize>, indent: usize) {
  let b = body.as_bytes();
  while p < b.len() {
    let c = b[p];
    if c == b' ' || c == b'\t' { p += 1; continue; }
    if c == b'#' && (p == 0 || b[p - 1] == b' ') { push(out, start + p, start + body.len(), Kind::Comment); return; }
    if c == b'"' || c == b'\'' { let e = string_end(body, p, c == b'"'); push(out, start + p, start + e, Kind::String); p = e.max(p + 1); continue; }
    if c == b'&' || c == b'*' { let e = word_end(body, p + 1, |c| !c.is_whitespace() && !",]}".contains(c)); push(out, start + p, start + e, Kind::Label); p = e; continue; }
    if c == b'!' { let e = word_end(body, p + 1, |c| !c.is_whitespace()); push(out, start + p, start + e, Kind::Type); p = e; continue; }
    if (c == b'|' || c == b'>') && body[p + 1..].trim_start_matches(['-', '+', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9']).trim().is_empty() { push(out, start + p, start + body.len(), Kind::Operator); *block = Some(indent); return; }
    if b",[]{}:?".contains(&c) { push(out, start + p, start + p + 1, Kind::Punctuation); p += 1; continue; }
    // A plain scalar, to a comment or a flow mark.
    let mut e = p;
    while e < b.len() && !(b",[]{}".contains(&b[e]) && body[..p].contains(['[', '{'])) && !(b[e] == b'#' && e > 0 && b[e - 1] == b' ') { e += 1; }
    let v = body[p..e].trim_end();
    // (A key inside a flow mapping, as in {a: 1}.)
    if let Some(k) = find_key(v) { push(out, start + p, start + p + k, Kind::Property); push(out, start + p + k, start + p + k + 1, Kind::Punctuation); p += k + 1; continue; }
    push(out, start + p, start + p + v.len(), scalar_kind(v));
    p = e.max(p + 1);
  }
}

fn toml(s: &str, out: &mut Vec<Token>) {
  let b = s.as_bytes();
  let mut i = 0;
  let mut line_start = true;
  while i < b.len() {
    let c = b[i];
    if c == b'\n' { line_start = true; i += 1; continue; }
    if c.is_ascii_whitespace() { i += 1; continue; }
    if c == b'#' { let e = s[i..].find('\n').map_or(s.len(), |n| i + n); push(out, i, e, Kind::Comment); i = e; continue; }
    if line_start && c == b'[' { let e = s[i..].find(']').map_or(s.len(), |n| i + n + 1); let e = if s[e..].starts_with(']') { e + 1 } else { e }; push(out, i, e, Kind::Type); i = e; line_start = false; continue; }
    if s[i..].starts_with("\"\"\"") || s[i..].starts_with("'''") { let q = &s[i..i + 3]; let e = s[i + 3..].find(q).map_or(s.len(), |n| i + n + 6); push(out, i, e, Kind::String); i = e; line_start = false; continue; }
    if c == b'"' || c == b'\'' {
      let e = string_end(s, i, c == b'"');
      let key = line_start || s[e..].trim_start().starts_with('=') && !s[..i].trim_end().ends_with('=');
      push(out, i, e, if key && s[e..].trim_start().starts_with(['=', '.']) { Kind::Property } else { Kind::String });
      i = e.max(i + 1); line_start = false; continue;
    }
    if line_start || (s[..i].trim_end().ends_with(['{', ',', '.']) && s[..i].contains('{')) {
      // A key, maybe dotted, before its =.
      let e = word_end(s, i, |c| c.is_alphanumeric() || "_-".contains(c));
      if e > i && s[e..].trim_start().starts_with(['=', '.']) { push(out, i, e, Kind::Property); i = e; line_start = false; continue; }
    }
    if c.is_ascii_alphanumeric() || c == b'-' || c == b'+' {
      let e = word_end(s, i, |c| c.is_alphanumeric() || "_-+:.TZ".contains(c));
      push(out, i, e, scalar_kind(&s[i..e]));
      i = e.max(i + 1); line_start = false; continue;
    }
    let n = s[i..].chars().next().map_or(1, char::len_utf8);
    push(out, i, i + n, if c == b'=' { Kind::Operator } else { Kind::Punctuation });
    i += n;
    line_start = false;
  }
}

fn html(s: &str, out: &mut Vec<Token>) {
  let b = s.as_bytes();
  let mut i = 0;
  while i < b.len() {
    if b[i] == b'&' {
      if let Some(n) = s[i..].find(';').filter(|&n| n < 12 && s[i + 1..i + n].chars().all(|c| c.is_alphanumeric() || c == '#')) { push(out, i, i + n + 1, Kind::Escape); i += n + 1; continue; }
    }
    if b[i] != b'<' { i += 1; continue; }
    if s[i..].starts_with("<!--") { let e = s[i..].find("-->").map_or(s.len(), |n| i + n + 3); push(out, i, e, Kind::Comment); i = e; continue; }
    if s[i..].starts_with("<![CDATA[") { let e = s[i..].find("]]>").map_or(s.len(), |n| i + n + 3); push(out, i, e, Kind::String); i = e; continue; }
    if s[i..].starts_with("<!") || s[i..].starts_with("<?") { let e = s[i..].find('>').map_or(s.len(), |n| i + n + 1); push(out, i, e, Kind::Keyword); i = e; continue; }
    let close = s[i..].starts_with("</");
    let n = i + 1 + usize::from(close);
    let e = word_end(s, n, |c| c.is_alphanumeric() || "-_:.".contains(c));
    if e == n { i += 1; continue; }
    push(out, i, n, Kind::Punctuation);
    push(out, n, e, Kind::Tag);
    let tag = s[n..e].to_ascii_lowercase();
    // Its attributes, to the >.
    let mut p = e;
    let mut lang = None;
    while p < b.len() && b[p] != b'>' {
      let c = b[p];
      if c.is_ascii_whitespace() { p += 1; continue; }
      if c == b'/' { push(out, p, p + 1, Kind::Punctuation); p += 1; continue; }
      if c == b'"' || c == b'\'' {
        let v = string_end(s, p, false);
        push(out, p, v, Kind::String);
        if s[p..v].contains("module") || s[p..v].contains("javascript") { lang = Some(Lang::JavaScript); }
        if s[p..v].contains("typescript") || s[p..v].contains("\"ts\"") { lang = Some(Lang::TypeScript); }
        p = v.max(p + 1); continue;
      }
      if c == b'=' { push(out, p, p + 1, Kind::Operator); p += 1; continue; }
      let a = word_end(s, p, |c| !c.is_whitespace() && !"=>/\"'".contains(c));
      if a == p { p += 1; continue; }
      push(out, p, a, Kind::Attribute);
      p = a;
    }
    if p < b.len() { push(out, p, p + 1, Kind::Punctuation); p += 1; }
    i = p;
    // A script's or style's insides, as their own language.
    if !close && (tag == "script" || tag == "style") {
      let end_tag = format!("</{tag}");
      let e = s[i..].to_ascii_lowercase().find(&end_tag).map_or(s.len(), |n| i + n);
      if tag == "style" { css(&s[i..e], i, out); } else { embed(lang.unwrap_or(Lang::JavaScript), s, i, e, out); }
      i = e;
    }
  }
}

fn css(s: &str, base: usize, out: &mut Vec<Token>) {
  let b = s.as_bytes();
  let mut i = 0;
  // Whether what comes is a declaration's (inside a rule's braces, before its :) or its value's.
  let mut depth = 0usize;
  let mut value = false;
  while i < b.len() {
    let c = b[i];
    if c.is_ascii_whitespace() { i += 1; continue; }
    if s[i..].starts_with("/*") { let e = s[i + 2..].find("*/").map_or(s.len(), |n| i + n + 4); push(out, base + i, base + e, Kind::Comment); i = e; continue; }
    if s[i..].starts_with("//") { let e = s[i..].find('\n').map_or(s.len(), |n| i + n); push(out, base + i, base + e, Kind::Comment); i = e; continue; }
    if c == b'"' || c == b'\'' { let e = string_end(s, i, true); push(out, base + i, base + e, Kind::String); i = e.max(i + 1); continue; }
    match c {
      b'{' => { depth += 1; value = false; push(out, base + i, base + i + 1, Kind::Punctuation); i += 1; continue; }
      b'}' => { depth = depth.saturating_sub(1); value = false; push(out, base + i, base + i + 1, Kind::Punctuation); i += 1; continue; }
      b';' => { value = false; push(out, base + i, base + i + 1, Kind::Punctuation); i += 1; continue; }
      _ => {}
    }
    // Is this a declaration (property: value) or a selector? A declaration's ; or } comes before any {.
    let declaring = depth > 0 && !value && {
      let ahead = &s[i..];
      let stop = ahead.find(['{', ';', '}']).unwrap_or(ahead.len());
      !ahead[..stop].starts_with('&') && ahead.as_bytes().get(stop) != Some(&b'{') && ahead[..stop].contains(':')
    };
    if c == b'@' { let e = word_end(s, i + 1, |c| c.is_alphanumeric() || c == '-'); push(out, base + i, base + e, Kind::Keyword); i = e; continue; }
    if c == b'$' { let e = word_end(s, i + 1, |c| c.is_alphanumeric() || "-_".contains(c)); push(out, base + i, base + e, Kind::Variable); i = e; continue; }
    if declaring {
      let e = word_end(s, i, |c| c.is_alphanumeric() || "-_".contains(c));
      if e > i { push(out, base + i, base + e, if s[i..e].starts_with("--") { Kind::Variable } else { Kind::Property }); i = e; value = true; continue; }
    }
    if value || depth > 0 && !declaring && !selector_ahead(&s[i..]) {
      // A value: numbers with units, colours, functions, keywords.
      if c == b'#' { let e = word_end(s, i + 1, |c| c.is_ascii_hexdigit()); push(out, base + i, base + e, Kind::Number); i = e; continue; }
      if c.is_ascii_digit() || (c == b'.' || c == b'-') && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()) { let e = word_end(s, i + 1, |c| c.is_alphanumeric() || c == '.' || c == '%'); push(out, base + i, base + e, Kind::Number); i = e; continue; }
      if c == b'!' { let e = word_end(s, i + 1, char::is_alphanumeric); push(out, base + i, base + e, Kind::Keyword); i = e; continue; }
      if c.is_ascii_alphabetic() || c == b'-' {
        let e = word_end(s, i, |c| c.is_alphanumeric() || "-_".contains(c));
        let kind = if s[e..].starts_with('(') { Kind::Function } else if s[i..e].starts_with("--") { Kind::Variable } else { Kind::Constant };
        push(out, base + i, base + e, kind); i = e.max(i + 1); continue;
      }
    } else {
      // A selector: .class, #id, an element, :pseudo, [attr].
      if c == b'.' || c == b'#' { let e = word_end(s, i + 1, |c| c.is_alphanumeric() || "-_".contains(c)); push(out, base + i, base + e, if c == b'.' { Kind::Type } else { Kind::Constant }); i = e.max(i + 1); continue; }
      if c == b':' { let e = word_end(s, i + 1, |c| c.is_alphanumeric() || "-:".contains(c)); push(out, base + i, base + e, Kind::Keyword); i = e.max(i + 1); continue; }
      if c == b'[' { let e = s[i..].find(']').map_or(s.len(), |n| i + n + 1); push(out, base + i, base + e, Kind::Attribute); i = e; continue; }
      if c.is_ascii_alphabetic() || c == b'*' { let e = word_end(s, i, |c| c.is_alphanumeric() || "-_*".contains(c)); push(out, base + i, base + e, Kind::Tag); i = e.max(i + 1); continue; }
    }
    let n = s[i..].chars().next().map_or(1, char::len_utf8);
    push(out, base + i, base + i + n, if b":,()>+~".contains(&c) { Kind::Punctuation } else { Kind::Operator });
    i += n;
  }
}
/// Whether a selector starts here (a nested rule's, in Sass or nested CSS).
fn selector_ahead(r: &str) -> bool { let stop = r.find(['{', ';', '}']).unwrap_or(r.len()); r.as_bytes().get(stop) == Some(&b'{') }

fn markdown(s: &str, out: &mut Vec<Token>) {
  let mut at = 0;
  let mut fence: Option<(String, usize, Option<Lang>)> = None; // its marks, where its code starts, its language
  for line in s.split_inclusive('\n') {
    let start = at;
    at += line.len();
    let body = line.trim_end_matches(['\n', '\r']);
    let t = body.trim_start();
    let indent = body.len() - t.len();
    if let Some((marks, from, lang)) = &fence {
      if t.starts_with(marks.as_str()) && t.trim_start_matches(marks.chars().next().unwrap()).trim().is_empty() {
        match lang { Some(l) => embed(*l, s, *from, start, out), None => push(out, *from, start, Kind::String) }
        push(out, start + indent, start + body.len(), Kind::Punctuation);
        fence = None;
      }
      continue;
    }
    if t.starts_with("```") || t.starts_with("~~~") {
      let ch = t.chars().next().unwrap();
      let n = t.chars().take_while(|&c| c == ch).count();
      let info = t[n..].trim();
      push(out, start + indent, start + indent + n, Kind::Punctuation);
      push(out, start + indent + n, start + body.len(), Kind::Label);
      let lang = info.split(|c: char| c.is_whitespace() || c == '{').next().filter(|w| !w.is_empty()).and_then(|w| crate::language_of(&format!("x.{w}")).or(match w { "bash" | "shell" | "console" => Some(Lang::Shell), "javascript" => Some(Lang::JavaScript), "typescript" => Some(Lang::TypeScript), "python" => Some(Lang::Python), "rust" => Some(Lang::Rust), "ruby" => Some(Lang::Ruby), "dockerfile" | "docker" => Some(Lang::Dockerfile), "golang" => Some(Lang::Go), "c++" => Some(Lang::Cpp), "terraform" => Some(Lang::Hcl), _ => None }));
      fence = Some((ch.to_string().repeat(n), at, lang));
      continue;
    }
    if t.starts_with('#') && t.trim_start_matches('#').starts_with([' ', '\t']) || t.chars().all(|c| c == '#') && !t.is_empty() { push(out, start + indent, start + body.len(), Kind::Heading); continue; }
    if indent >= 4 && !t.is_empty() { push(out, start + indent, start + body.len(), Kind::String); continue; }
    if t.starts_with("<!--") { push(out, start + indent, start + body.len(), Kind::Comment); continue; }
    let mut p = indent;
    // Quotes, and lists' marks.
    while body[p..].starts_with('>') { push(out, start + p, start + p + 1, Kind::Comment); p += 1; p += body[p..].len() - body[p..].trim_start().len(); }
    let r = &body[p..];
    if (r.starts_with("- ") || r.starts_with("* ") || r.starts_with("+ ")) && !r.trim().chars().all(|c| c == '-' || c == '*' || c == ' ') { push(out, start + p, start + p + 1, Kind::Punctuation); p += 2; }
    else if let Some(d) = r.find(['.', ')']).filter(|&d| d > 0 && d < 10 && r[..d].chars().all(|c| c.is_ascii_digit()) && r[d + 1..].starts_with(' ')) { push(out, start + p, start + p + d + 1, Kind::Punctuation); p += d + 2; }
    else if r.trim().len() >= 3 && (r.trim().chars().all(|c| c == '-' || c == ' ') || r.trim().chars().all(|c| c == '*' || c == ' ') || r.trim().chars().all(|c| c == '=' )) { push(out, start + p, start + body.len(), Kind::Punctuation); continue; }
    inline(body, p, start, out);
  }
  if let Some((_, from, lang)) = fence { match lang { Some(l) => embed(l, s, from, s.len(), out), None => push(out, from, s.len(), Kind::String) } }
}
/// A Markdown line's code, emphasis and links.
fn inline(body: &str, mut p: usize, start: usize, out: &mut Vec<Token>) {
  let b = body.as_bytes();
  while p < b.len() {
    let c = b[p];
    if c == b'\\' { p += 2; continue; }
    if c == b'`' { let n = body[p..].bytes().take_while(|&x| x == b'`').count(); if let Some(e) = body[p + n..].find(&body[p..p + n]) { push(out, start + p, start + p + n + e + n, Kind::String); p += n + e + n; continue; } p += n; continue; }
    if c == b'[' || (c == b'!' && b.get(p + 1) == Some(&b'[')) {
      let o = p + usize::from(c == b'!');
      if let Some(close) = body[o..].find("](").map(|n| o + n) {
        if let Some(end) = body[close..].find(')').map(|n| close + n) {
          push(out, start + p, start + close + 1, Kind::Link);
          push(out, start + close + 1, start + end + 1, Kind::String);
          p = end + 1; continue;
        }
      }
    }
    if (c == b'*' || c == b'_') && (c == b'*' || p == 0 || !b[p - 1].is_ascii_alphanumeric()) {
      let n = body[p..].bytes().take_while(|&x| x == c).count().min(3);
      let marks = &body[p..p + n];
      if let Some(e) = body[p + n..].find(marks).filter(|&e| e > 0 && !body[p + n..p + n + e].starts_with(' ')) { push(out, start + p, start + p + n + e + n, Kind::Emphasis); p += n + e + n; continue; }
      p += n; continue;
    }
    if body[p..].starts_with("http://") || body[p..].starts_with("https://") { let e = word_end(body, p, |c| !c.is_whitespace() && c != ')' && c != '>'); push(out, start + p, start + e, Kind::Link); p = e; continue; }
    p += body[p..].chars().next().map_or(1, char::len_utf8);
  }
}

fn dockerfile(s: &str, out: &mut Vec<Token>) {
  let mut at = 0;
  let mut going_on: Option<&str> = None; // the instruction a line ending \ goes on with
  for line in s.split_inclusive('\n') {
    let start = at;
    at += line.len();
    let body = line.trim_end_matches(['\n', '\r']);
    let t = body.trim_start();
    let indent = body.len() - t.len();
    let mut from = start + indent;
    let instruction = match going_on {
      Some(i) => i,
      None => {
        if t.starts_with('#') { push(out, start + indent, start + body.len(), Kind::Comment); continue; }
        let w = t.find(char::is_whitespace).unwrap_or(t.len());
        if w == 0 { continue; }
        push(out, start + indent, start + indent + w, Kind::Keyword);
        from = start + indent + w;
        match t[..w].to_ascii_uppercase().as_str() { "RUN" | "CMD" | "ENTRYPOINT" | "SHELL" | "HEALTHCHECK" => "shell", "FROM" => "from", "ENV" | "ARG" | "LABEL" => "env", _ => "other" }
      }
    };
    let end = start + body.len();
    match instruction {
      "shell" => embed(Lang::Shell, s, from, end, out),
      "from" => {
        let r = &s[from..end];
        for (i, w) in r.split_whitespace().map(|w| (r.find(w).unwrap(), w)).collect::<Vec<_>>() {
          let kind = if w.eq_ignore_ascii_case("as") { Kind::Keyword } else if w.starts_with("--") { Kind::Attribute } else if r[..i].to_ascii_lowercase().contains(" as") { Kind::Label } else { Kind::String };
          push(out, from + i, from + i + w.len(), kind);
        }
      }
      "env" => {
        // NAME=value, or NAME value.
        let r = &s[from..end];
        let mut p = 0;
        while p < r.len() {
          let rest = &r[p..];
          let skip = rest.len() - rest.trim_start().len();
          p += skip;
          if p >= r.len() { break; }
          let e = word_end(r, p, |c| c.is_alphanumeric() || "_.-".contains(c));
          if e > p { push(out, from + p, from + e, Kind::Variable); }
          let mut q = e;
          if r[q..].starts_with('=') { push(out, from + q, from + q + 1, Kind::Operator); q += 1; }
          let v = if r[q..].starts_with(['"', '\'']) { string_end(r, q, true) } else { word_end(r, q, |c| !c.is_whitespace()) };
          push(out, from + q, from + v, Kind::String);
          p = v.max(e).max(p + 1);
        }
      }
      _ => {
        let r = &s[from..end];
        let mut p = 0;
        while let Some(d) = r[p..].find('$') {
          let i = p + d;
          let e = if r[i + 1..].starts_with('{') { r[i..].find('}').map_or(r.len(), |n| i + n + 1) } else { word_end(r, i + 1, |c| c.is_alphanumeric() || c == '_') };
          push(out, from + p, from + i, Kind::String);
          push(out, from + i, from + e, Kind::Variable);
          p = e.max(i + 1);
        }
        push(out, from + p, end, Kind::String);
      }
    }
    going_on = body.trim_end().ends_with('\\').then_some(instruction);
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  fn has(lang: Lang, text: &str, word: &str, kind: Kind) -> bool { lex(lang, text).iter().any(|t| &text[t.start..t.end] == word && t.kind == kind) }

  #[test]
  fn data_files_are_read() {
    assert!(has(Lang::Json, r#"{"name": "x", "n": 3, "ok": true}"#, "\"name\"", Kind::Property));
    assert!(has(Lang::Json, r#"{"name": "x", "n": 3, "ok": true}"#, "\"x\"", Kind::String));
    assert!(has(Lang::Json, r#"{"name": "x", "n": 3, "ok": true}"#, "true", Kind::Constant));
    let y = "# top\nname: app\nlist:\n  - a: 1\n    b: \"two\" # c\nrun: |\n  echo hi\n  ls\nnext: &x yes\n";
    assert!(has(Lang::Yaml, y, "name", Kind::Property));
    assert!(has(Lang::Yaml, y, "a", Kind::Property));
    assert!(has(Lang::Yaml, y, "\"two\"", Kind::String));
    assert!(has(Lang::Yaml, y, "echo hi", Kind::String));
    assert!(has(Lang::Yaml, y, "&x", Kind::Label));
    assert!(has(Lang::Yaml, y, "yes", Kind::Constant));
    assert!(has(Lang::Yaml, y, "1", Kind::Number));
    let t = "[package]\nname = \"x\" # n\nversion.workspace = true\n[[bin]]\nopts = { a = 1, b = 'q' }\n";
    assert!(has(Lang::Toml, t, "[package]", Kind::Type));
    assert!(has(Lang::Toml, t, "name", Kind::Property));
    assert!(has(Lang::Toml, t, "\"x\"", Kind::String));
    assert!(has(Lang::Toml, t, "[[bin]]", Kind::Type));
    assert!(has(Lang::Toml, t, "b", Kind::Property));
    assert!(has(Lang::Toml, t, "true", Kind::Constant));
  }

  #[test]
  fn pages_and_styles_are_read() {
    let h = "<!DOCTYPE html><div class=\"a\" hidden>x &amp; y<!-- c --><script>const z = 1;</script><style>.a { color: red; }</style></div>";
    assert!(has(Lang::Html, h, "div", Kind::Tag));
    assert!(has(Lang::Html, h, "class", Kind::Attribute));
    assert!(has(Lang::Html, h, "\"a\"", Kind::String));
    assert!(has(Lang::Html, h, "&amp;", Kind::Escape));
    assert!(has(Lang::Html, h, "const", Kind::Keyword));
    assert!(has(Lang::Html, h, "color", Kind::Property));
    let c = "@media (max-width: 600px) { .card > a:hover, #top { margin: 0 auto !important; color: var(--x); --gap: 4px; } }";
    assert!(has(Lang::Css, c, "@media", Kind::Keyword));
    assert!(has(Lang::Css, c, ".card", Kind::Type));
    assert!(has(Lang::Css, c, "a", Kind::Tag));
    assert!(has(Lang::Css, c, ":hover", Kind::Keyword));
    assert!(has(Lang::Css, c, "#top", Kind::Constant));
    assert!(has(Lang::Css, c, "margin", Kind::Property));
    assert!(has(Lang::Css, c, "var", Kind::Function));
    assert!(has(Lang::Css, c, "--gap", Kind::Variable));
    assert!(has(Lang::Css, c, "4px", Kind::Number));
  }

  #[test]
  fn markdown_and_dockerfiles_are_read() {
    let m = "# Title\n\nSome *em* and `code` and [a link](https://x.y).\n\n```rust\nlet x = 1;\n```\n- item\n";
    assert!(has(Lang::Markdown, m, "# Title", Kind::Heading));
    assert!(has(Lang::Markdown, m, "*em*", Kind::Emphasis));
    assert!(has(Lang::Markdown, m, "`code`", Kind::String));
    assert!(has(Lang::Markdown, m, "[a link]", Kind::Link));
    assert!(has(Lang::Markdown, m, "let", Kind::Keyword));
    let d = "FROM rust:1.80 AS build\n# c\nARG MODE=release\nRUN cargo build --$MODE && \\\n    cp a b\nCOPY --from=build /a /b\n";
    assert!(has(Lang::Dockerfile, d, "FROM", Kind::Keyword));
    assert!(has(Lang::Dockerfile, d, "build", Kind::Label));
    assert!(has(Lang::Dockerfile, d, "MODE", Kind::Variable));
    assert!(has(Lang::Dockerfile, d, "$MODE", Kind::Variable));
    assert!(has(Lang::Dockerfile, d, "cp", Kind::Function));
    assert!(has(Lang::Dockerfile, d, "# c", Kind::Comment));
  }
}
