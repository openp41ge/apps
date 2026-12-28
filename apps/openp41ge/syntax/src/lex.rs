//! The lexer for programming languages: one, told by a language's Spec (lang.rs) what its comments,
//! strings, words and marks are, with the few things only one language has written in where they
//! come (Rust's raw strings, chars and lifetimes, C++'s raw strings, heredocs, regular expressions,
//! code inside strings). Fast: one pass over the bytes, nothing allocated but the tokens.

use crate::lang::{Lang, Quote, Spec};
use crate::{Kind, Token};

/// Code inside a string, such as `${...}`: what to go back to once it closes.
struct Inside { quote: Quote, close: &'static str, depth: usize, braces: bool }

struct Lexer<'a> { lang: Lang, spec: &'static Spec, s: &'a str, b: &'a [u8], at: usize, out: Vec<Token>, inside: Vec<Inside> }

pub fn lex(lang: Lang, text: &str) -> Vec<Token> {
  let mut l = Lexer { lang, spec: lang.spec(), s: text, b: text.as_bytes(), at: 0, out: Vec::with_capacity(text.len() / 4), inside: Vec::new() };
  l.run();
  l.out
}

fn ident_start(c: char) -> bool { c.is_alphabetic() || c == '_' }
fn ident_char(c: char) -> bool { c.is_alphanumeric() || c == '_' }

impl<'a> Lexer<'a> {
  fn push(&mut self, start: usize, end: usize, kind: Kind) {
    if end <= start { return; }
    // (A string's pieces, one after another, are one token.)
    if kind == Kind::String { if let Some(t) = self.out.last_mut() { if t.kind == Kind::String && t.end == start { t.end = end; return; } } }
    self.out.push(Token { start, end, kind, binding: None });
  }
  fn rest(&self) -> &'a str { &self.s[self.at..] }
  fn peek(&self) -> Option<char> { self.rest().chars().next() }
  fn char_at(&self, i: usize) -> Option<char> { self.s.get(i..).and_then(|r| r.chars().next()) }
  /// The last token that isn't a comment.
  fn last(&self) -> Option<&Token> { self.out.iter().rev().find(|t| t.kind != Kind::Comment) }
  fn last_text(&self) -> &'a str { let s = self.s; self.last().map_or("", |t| &s[t.start..t.end]) }
  fn at_line_start(&self) -> bool { self.s[..self.at].rsplit('\n').next().is_none_or(|before| before.trim().is_empty()) }
  fn name_extra(&self, c: char) -> bool { self.spec.ident_extra.contains(c) }

  fn run(&mut self) {
    while self.at < self.b.len() {
      // Code inside a string, closing: back into the string.
      if let Some(i) = self.inside.last() {
        if i.depth == 0 && self.rest().starts_with(i.close) {
          let (quote, close, braces) = (i.quote, i.close, i.braces);
          self.inside.pop();
          self.push(self.at, self.at + close.len(), Kind::Punctuation);
          self.at += close.len();
          self.string_body(quote, braces);
          continue;
        }
      }
      let c = self.peek().unwrap();
      if c.is_whitespace() { self.at += c.len_utf8(); continue; }
      if self.comment() || self.special() || self.quoted() { continue; }
      if c.is_ascii_digit() || (c == '.' && self.char_at(self.at + 1).is_some_and(|d| d.is_ascii_digit()) && !self.last_text().ends_with(|x: char| ident_char(x))) { self.number(); continue; }
      if ident_start(c) || (self.name_extra(c) && c != '-') { self.word(); continue; }
      self.mark();
    }
  }

  fn comment(&mut self) -> bool {
    let spec = self.spec;
    for &(open, close) in spec.block_comments {
      // (Ruby's =begin only at a line's start.)
      if self.rest().starts_with(open) && (!open.starts_with('=') || self.at_line_start()) {
        let start = self.at;
        let mut depth = 0usize;
        let mut i = self.at;
        loop {
          if i >= self.b.len() { break; }
          let r = &self.s[i..];
          if r.starts_with(open) { depth += 1; i += open.len(); if !spec.nested_comments && depth > 1 { depth = 1; } continue; }
          if r.starts_with(close) { depth -= 1; i += close.len(); if depth == 0 { break; } continue; }
          i += r.chars().next().map_or(1, char::len_utf8);
        }
        self.at = i;
        self.push(start, i, Kind::Comment);
        return true;
      }
    }
    for &open in spec.line_comments {
      if self.rest().starts_with(open) {
        // (A shell's # inside a word, as in ${#x} or a#b, isn't a comment.)
        if open == "#" && matches!(self.lang, Lang::Shell) && self.at > 0 && !self.b[self.at - 1].is_ascii_whitespace() && self.b[self.at - 1] != b';' { return false; }
        if open == "#" && matches!(self.lang, Lang::Sql | Lang::Php) && self.rest().starts_with("#[") { return false; }
        let end = self.rest().find('\n').map_or(self.b.len(), |n| self.at + n);
        self.push(self.at, end, Kind::Comment);
        self.at = end;
        return true;
      }
    }
    false
  }

  /// What only some languages have.
  fn special(&mut self) -> bool {
    let spec = self.spec;
    let r = self.rest();
    // C's preprocessor: a line beginning #.
    if spec.preprocessor && r.starts_with('#') && self.at_line_start() {
      let word = r[1..].trim_start();
      let n = r.len() - word.len() + word.find(|c: char| !ident_char(c)).unwrap_or(word.len());
      self.push(self.at, self.at + n, Kind::Macro);
      self.at += n;
      // (#include <stdio.h>: the file, as a string.)
      let after = self.rest();
      let pad = after.len() - after.trim_start_matches([' ', '\t']).len();
      if after[pad..].starts_with('<') { if let Some(e) = after[pad..].find('>') { if !after[pad..pad + e].contains('\n') { self.push(self.at + pad, self.at + pad + e + 1, Kind::String); self.at += pad + e + 1; } } }
      return true;
    }
    if spec.rust {
      // Raw strings, r"..." and r#"..."#, and their byte kinds.
      let (pre, more) = if r.starts_with("br") || r.starts_with("cr") { (2, &r[2..]) } else if r.starts_with('r') { (1, &r[1..]) } else { (0, "") };
      if pre > 0 && (more.starts_with('"') || more.starts_with("#\"") || more.starts_with("##")) && !self.last_text().ends_with(|c: char| ident_char(c)) {
        let hashes = more.bytes().take_while(|&b| b == b'#').count();
        if more[hashes..].starts_with('"') {
          let close = format!("\"{}", "#".repeat(hashes));
          let body = self.at + pre + hashes + 1;
          let end = self.s[body..].find(&close).map_or(self.b.len(), |n| body + n + close.len());
          self.push(self.at, end, Kind::String);
          self.at = end;
          return true;
        }
      }
      // A char, or a lifetime or a loop's label.
      if r.starts_with('\'') || r.starts_with("b'") {
        let q = self.at + usize::from(r.starts_with('b'));
        let next = self.char_at(q + 1);
        if next == Some('\\') {
          let end = self.s[q + 2..].char_indices().skip(1).find(|&(_, c)| c == '\'' || c == '\n').map_or(self.b.len(), |(i, _)| q + 2 + i + 1);
          self.push(self.at, end, Kind::String); self.at = end; return true;
        }
        if let Some(n) = next {
          let after = q + 1 + n.len_utf8();
          if self.char_at(after) == Some('\'') { self.push(self.at, after + 1, Kind::String); self.at = after + 1; return true; }
          if q == self.at && ident_start(n) {
            let end = self.s[q + 1..].find(|c: char| !ident_char(c)).map_or(self.b.len(), |i| q + 1 + i);
            self.push(self.at, end, Kind::Label); self.at = end; return true;
          }
        }
      }
    }
    // C++'s raw strings, R"delim( ... )delim".
    if matches!(self.lang, Lang::Cpp) && (r.starts_with("R\"") || r.starts_with("u8R\"") || r.starts_with("LR\"")) {
      let q = self.at + r.find('"').unwrap();
      if let Some(p) = self.s[q..].find('(') {
        let delim = &self.s[q + 1..q + p];
        if delim.len() <= 16 && !delim.contains(char::is_whitespace) {
          let close = format!("){delim}\"");
          let end = self.s[q + p..].find(&close).map_or(self.b.len(), |n| q + p + n + close.len());
          self.push(self.at, end, Kind::String); self.at = end; return true;
        }
      }
    }
    // Heredocs: <<WORD, <<-WORD, <<~WORD, <<'WORD', to a line of just WORD.
    if spec.heredocs && r.starts_with("<<") && !r.starts_with("<<<") {
      let mut i = 2;
      while matches!(r.as_bytes().get(i), Some(b'-' | b'~')) { i += 1; }
      let quoted = matches!(r.as_bytes().get(i), Some(b'\'' | b'"'));
      let w = i + usize::from(quoted);
      let len = r[w..].find(|c: char| !(ident_char(c))).unwrap_or(r.len() - w);
      let word = &r[w..w + len];
      if !word.is_empty() && (quoted || word.chars().next().is_some_and(|c| c.is_ascii_uppercase() || c == '_')) {
        let line_end = r.find('\n').map_or(self.b.len(), |n| self.at + n);
        // (The rest of the line the heredoc starts on is code; its body is from the next line.)
        let head_end = self.at + w + len + usize::from(quoted);
        self.push(self.at, head_end, Kind::String);
        // (Its body to the line before its word's, then the word, each a string.)
        let (mut body_end, mut end) = (self.b.len(), self.b.len());
        let mut p = line_end + 1;
        while p < self.b.len() {
          let e = self.s[p..].find('\n').map_or(self.b.len(), |n| p + n);
          if self.s[p..e].trim() == word { body_end = p.saturating_sub(1).max(line_end + 1); end = e; break; }
          p = e + 1;
        }
        self.at = head_end;
        // Lex the rest of the first line, then the body as a string.
        let mut rest = Lexer { lang: self.lang, spec: self.spec, s: &self.s[..line_end.min(self.b.len())], b: &self.b[..line_end.min(self.b.len())], at: head_end, out: Vec::new(), inside: Vec::new() };
        rest.run();
        self.out.extend(rest.out);
        if line_end < self.b.len() {
          self.push(line_end + 1, body_end, Kind::String);
          if end > body_end + 1 { let w = self.s[body_end..end].find(|c: char| !c.is_whitespace()).map_or(end, |i| body_end + i); self.out.push(Token { start: w, end, kind: Kind::String, binding: None }); }
        }
        self.at = end.max(line_end);
        return true;
      }
    }
    // Regular expressions, where a value is expected.
    if spec.regexes && r.starts_with('/') && !r.starts_with("//") && !r.starts_with("/*") && self.value_expected() {
      let mut i = 1;
      let mut class = false;
      let bytes = r.as_bytes();
      while i < bytes.len() {
        match bytes[i] {
          b'\\' => i += 1,
          b'[' => class = true,
          b']' => class = false,
          b'/' if !class => break,
          b'\n' => return false,
          _ => {}
        }
        i += 1;
      }
      if i < bytes.len() {
        let flags = r[i + 1..].find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(r.len() - i - 1);
        self.push(self.at, self.at + i + 1 + flags, Kind::Regex);
        self.at += i + 1 + flags;
        return true;
      }
    }
    // Variables with a sigil: $name, ${name}, @name, $1.
    if let Some(c) = self.peek() {
      if spec.sigils.contains(c) {
        let mut i = self.at + 1;
        if c == '@' && self.char_at(i) == Some('@') { i += 1; }
        match self.char_at(i) {
          Some(n) if ident_start(n) => {
            let end = self.s[i..].find(|x: char| !ident_char(x)).map_or(self.b.len(), |e| i + e);
            let kind = if &self.s[self.at..end] == "$this" { Kind::Keyword } else { Kind::Variable };
            self.push(self.at, end, kind); self.at = end; return true;
          }
          Some(n) if c == '$' && matches!(self.lang, Lang::Shell) && (n.is_ascii_digit() || "@#?$!*-".contains(n)) => { self.push(self.at, i + 1, Kind::Variable); self.at = i + 1; return true; }
          Some('{') if c == '$' && matches!(self.lang, Lang::Shell) => {
            self.push(self.at, i + 1, Kind::Punctuation);
            let s = i + 1 + self.s[i + 1..].find(|x: char| x != '#' && x != '!').unwrap_or(0);
            let end = self.s[s..].find(|x: char| !ident_char(x)).map_or(self.b.len(), |e| s + e);
            if end > s { self.push(s, end, Kind::Variable); }
            self.at = end.max(i + 1);
            return true;
          }
          _ => {}
        }
      }
      // Decorators and annotations, @name.
      if spec.decorators && c == '@' && self.char_at(self.at + 1).is_some_and(ident_start) {
        let end = self.s[self.at + 1..].find(|x: char| !(ident_char(x) || x == '.')).map_or(self.b.len(), |e| self.at + 1 + e);
        self.push(self.at, end, Kind::Decorator); self.at = end; return true;
      }
      // Ruby's symbols, :name (not ::, nor a ternary's : before a name).
      if spec.ruby && c == ':' && self.char_at(self.at + 1).is_some_and(ident_start) && !self.last_text().ends_with(|x: char| ident_char(x) || x == ')' || x == ':') {
        let end = self.s[self.at + 1..].find(|x: char| !(ident_char(x) || x == '?' || x == '!')).map_or(self.b.len(), |e| self.at + 1 + e);
        self.push(self.at, end, Kind::Constant); self.at = end; return true;
      }
    }
    false
  }

  /// Whether a value comes next (so / starts a regular expression, not a division).
  fn value_expected(&self) -> bool {
    match self.last() {
      None => true,
      Some(t) => match t.kind {
        Kind::Operator => true,
        Kind::Punctuation => !matches!(&self.s[t.start..t.end], ")" | "]" | "}"),
        Kind::Keyword => matches!(&self.s[t.start..t.end], "return" | "typeof" | "case" | "do" | "else" | "in" | "of" | "new" | "delete" | "void" | "throw" | "yield" | "await" | "if" | "unless" | "when" | "and" | "or" | "not"),
        _ => false,
      },
    }
  }

  /// A string of one of the language's kinds, starting here (with a prefix such as f or r).
  fn quoted(&mut self) -> bool {
    let spec = self.spec;
    let r = self.rest();
    // (A prefix only where a name isn't going on.)
    let pre = if !spec.prefixes.is_empty() && !self.s[..self.at].ends_with(|c: char| ident_char(c)) { r.find(|c: char| !spec.prefixes.contains(c)).unwrap_or(0).min(3) } else { 0 };
    for &quote in spec.quotes {
      if r[pre..].starts_with(quote.open) {
        // (Not a prefix that's really a name going on: Python's f"..." is, but if"..." isn't.)
        if pre > 0 && r[pre..].len() == r.len() { continue; }
        let prefix = &r[..pre];
        let start = self.at;
        self.at += pre + quote.open.len();
        let fstring = matches!(self.lang, Lang::Python) && prefix.contains(['f', 'F']);
        let raw = matches!(self.lang, Lang::Python) && prefix.contains(['r', 'R']);
        let quote = if fstring { Quote { interp: Some(("{", "}")), ..quote } } else if raw { Quote { escapes: false, ..quote } } else { quote };
        self.push(start, self.at, Kind::String);
        self.string_body(quote, fstring);
        return true;
      }
    }
    false
  }

  /// A string's body, from here to its close, its escapes and the code inside it apart.
  fn string_body(&mut self, quote: Quote, fstring: bool) {
    let mut from = self.at;
    while self.at < self.b.len() {
      let r = self.rest();
      if r.starts_with(quote.close) {
        self.at += quote.close.len();
        self.push(from, self.at, Kind::String);
        return;
      }
      let c = r.chars().next().unwrap();
      if c == '\n' && !quote.multiline { self.push(from, self.at, Kind::String); return; }
      if quote.escapes && c == '\\' {
        self.push(from, self.at, Kind::String);
        let n = r[1..].chars().next().map_or(0, char::len_utf8);
        self.push(self.at, self.at + 1 + n, Kind::Escape);
        self.at += 1 + n;
        from = self.at;
        continue;
      }
      if let Some((open, close)) = quote.interp {
        // (An f-string's {{ is a brace.)
        if fstring && r.starts_with("{{") { self.at += 2; continue; }
        if r.starts_with(open) {
          self.push(from, self.at, Kind::String);
          self.push(self.at, self.at + open.len(), Kind::Punctuation);
          self.at += open.len();
          self.inside.push(Inside { quote, close, depth: 0, braces: fstring });
          return;
        }
      }
      if quote.vars && c == '$' && self.char_at(self.at + 1).is_some_and(|n| ident_start(n) || n == '{') {
        self.push(from, self.at, Kind::String);
        let braced = self.char_at(self.at + 1) == Some('{');
        let s = self.at + 1 + usize::from(braced);
        let end = self.s[s..].find(|x: char| !ident_char(x)).map_or(self.b.len(), |e| s + e);
        if braced { self.push(self.at, s, Kind::Punctuation); self.push(s, end, Kind::Variable); } else { self.push(self.at, end, Kind::Variable); }
        self.at = end;
        if braced && self.rest().starts_with('}') { self.push(self.at, self.at + 1, Kind::Punctuation); self.at += 1; }
        from = self.at;
        continue;
      }
      self.at += c.len_utf8();
    }
    self.push(from, self.at, Kind::String);
  }

  fn number(&mut self) {
    let start = self.at;
    let hex = self.rest().starts_with("0x") || self.rest().starts_with("0X");
    let mut i = self.at;
    let b = self.b;
    while i < b.len() {
      let c = b[i];
      if c.is_ascii_alphanumeric() || c == b'_' { i += 1; continue; }
      if c == b'.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()) && !hex { i += 1; continue; }
      if (c == b'+' || c == b'-') && !hex && i > start && matches!(b[i - 1], b'e' | b'E') && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()) { i += 1; continue; }
      // (1. in JavaScript or Python; not 0..10, Rust's range.)
      if c == b'.' && !hex && b.get(i + 1) != Some(&b'.') && !b.get(i + 1).is_some_and(|d| d.is_ascii_alphabetic() || *d == b'_') && !self.spec.rust && i > start { i += 1; continue; }
      break;
    }
    self.at = i;
    self.push(start, i, Kind::Number);
  }

  fn word(&mut self) {
    let spec = self.spec;
    let start = self.at;
    let mut end = self.at;
    for (i, c) in self.rest().char_indices() {
      if ident_char(c) || self.name_extra(c) { end = self.at + i + c.len_utf8(); } else { break; }
    }
    // (A shell's or HCL's - only inside a name: a-b, not a trailing -.)
    while end > start + 1 && self.b[end - 1] == b'-' { end -= 1; }
    if spec.ruby && matches!(self.b.get(end), Some(b'?' | b'!')) && self.b.get(end + 1) != Some(&b'=') { end += 1; }
    let word = &self.s[start..end];
    self.at = end;
    let after = self.rest().trim_start_matches([' ', '\t']);
    let last = self.last_text();
    let kind = if matches!(last, "." | "?." | "->") && !matches!(self.lang, Lang::Shell | Lang::Sql) {
      if after.starts_with('(') { Kind::Function } else { Kind::Property }
    } else if spec.rust && after.starts_with('!') && !after.starts_with("!=") {
      Kind::Macro
    } else if is_in(spec.keywords, word, spec.case_insensitive) {
      Kind::Keyword
    } else if is_in(spec.constants, word, spec.case_insensitive) {
      Kind::Constant
    } else if is_in(spec.types, word, spec.case_insensitive) {
      Kind::Type
    } else if after.starts_with('(') || (spec.rust && after.starts_with("::<")) {
      if spec.upper_types && word.starts_with(|c: char| c.is_uppercase()) { Kind::Type } else { Kind::Function }
    } else if spec.upper_types && word.len() > 1 && word.chars().all(|c| c.is_uppercase() || c.is_ascii_digit() || c == '_') && word.chars().any(char::is_alphabetic) {
      Kind::Constant
    } else if spec.upper_types && word.starts_with(|c: char| c.is_uppercase()) {
      Kind::Type
    } else if matches!(self.lang, Lang::Shell) && !after.starts_with('=') && self.command_position() {
      Kind::Function
    } else {
      Kind::Variable
    };
    self.push(start, end, kind);
  }
  /// A shell word that's the command of its line or after a pipe.
  fn command_position(&self) -> bool {
    match self.last() { None => true, Some(t) => matches!(&self.s[t.start..t.end], ";" | "|" | "&&" | "||" | "then" | "do" | "else" | "{" | "(" | "!" | "time" | "$(") || self.s[t.end..self.at].contains('\n') }
  }

  fn mark(&mut self) {
    let r = self.rest();
    let spec = self.spec;
    let len = spec.operators.iter().filter(|o| r.starts_with(**o)).map(|o| o.len()).max().unwrap_or_else(|| r.chars().next().map_or(1, char::len_utf8));
    let text = &r[..len];
    let kind = if matches!(text, "(" | ")" | "[" | "]" | "{" | "}" | "," | ";" | "." | "::" | "?." | ":") { Kind::Punctuation } else { Kind::Operator };
    // (Brackets inside code inside a string, counted, so its close is found.)
    if let Some(i) = self.inside.last_mut() {
      let opens = match i.close { "}" => "{", ")" => "(", _ => "" };
      if text == opens { i.depth += 1; } else if text == i.close && i.depth > 0 { i.depth -= 1; }
    }
    self.push(self.at, self.at + len, kind);
    self.at += len;
  }
}

fn is_in(words: &[&str], word: &str, any_case: bool) -> bool {
  if any_case { words.iter().any(|w| w.eq_ignore_ascii_case(word)) } else { words.contains(&word) }
}

#[cfg(test)]
mod tests {
  use super::*;
  fn kinds(lang: Lang, text: &str) -> Vec<(String, Kind)> { lex(lang, text).into_iter().map(|t| (text[t.start..t.end].to_string(), t.kind)).collect() }
  fn has(lang: Lang, text: &str, word: &str, kind: Kind) -> bool { kinds(lang, text).iter().any(|(w, k)| w == word && *k == kind) }

  #[test]
  fn rust_is_read() {
    let k = kinds(Lang::Rust, "fn main() { let s = r#\"a \"b\"\"#; let c = 'x'; 'outer: loop { println!(\"{s}\\n\"); } } // done");
    assert!(k.contains(&("fn".into(), Kind::Keyword)));
    assert!(k.contains(&("main".into(), Kind::Function)));
    assert!(k.contains(&("r#\"a \"b\"\"#".into(), Kind::String)));
    assert!(k.contains(&("'x'".into(), Kind::String)));
    assert!(k.contains(&("'outer".into(), Kind::Label)));
    assert!(k.contains(&("println".into(), Kind::Macro)));
    assert!(k.contains(&("\\n".into(), Kind::Escape)));
    assert!(k.contains(&("// done".into(), Kind::Comment)));
    assert!(has(Lang::Rust, "fn f<'a>(x: &'a str) {}", "'a", Kind::Label));
    assert!(has(Lang::Rust, "for i in 0..10 {}", "0", Kind::Number));
    assert!(has(Lang::Rust, "let v: Vec<u8> = Vec::new();", "Vec", Kind::Type));
    assert!(has(Lang::Rust, "x.len()", "len", Kind::Function));
    assert!(has(Lang::Rust, "x.len", "len", Kind::Property));
    assert!(has(Lang::Rust, "/* a /* b */ c */ x", "/* a /* b */ c */", Kind::Comment));
  }

  #[test]
  fn javascript_has_templates_and_regexes() {
    let k = kinds(Lang::JavaScript, "const a = `x ${b + `y ${c}`} z`; const r = /a\\/[/]b/gi; x = a / b / c;");
    assert!(k.contains(&("b".into(), Kind::Variable)));
    assert!(k.contains(&("c".into(), Kind::Variable)));
    assert!(k.contains(&(" z`".into(), Kind::String)));
    assert!(k.contains(&("/a\\/[/]b/gi".into(), Kind::Regex)));
    assert!(!k.iter().any(|(w, kind)| *kind == Kind::Regex && w.starts_with("/ b")));
    assert!(has(Lang::TypeScript, "@Component class X {}", "@Component", Kind::Decorator));
  }

  #[test]
  fn python_has_its_strings() {
    let k = kinds(Lang::Python, "def f(x):\n    return f\"{x!r} {{no}}\" + r'\\d' + '''a\nb'''  # c");
    assert!(k.contains(&("x".into(), Kind::Variable)));
    assert!(k.contains(&("r'\\d'".into(), Kind::String)), "{k:?}");
    assert!(k.contains(&("'''a\nb'''".into(), Kind::String)));
    assert!(k.contains(&(" {{no}}\"".into(), Kind::String)));
    assert!(k.contains(&("# c".into(), Kind::Comment)));
  }

  #[test]
  fn shells_ruby_php_c_sql_and_hcl() {
    assert!(has(Lang::Shell, "echo \"$HOME and ${USER}\" # hi", "$HOME", Kind::Variable));
    assert!(has(Lang::Shell, "echo \"$HOME and ${USER}\" # hi", "USER", Kind::Variable));
    assert!(has(Lang::Shell, "cat <<EOF\nhello $x\nEOF\nls", "hello $x", Kind::String));
    assert!(has(Lang::Ruby, "def go?(a) = @b + \"#{a}\" + :sym", "@b", Kind::Variable));
    assert!(has(Lang::Ruby, "def go?(a) = @b + \"#{a}\" + :sym", ":sym", Kind::Constant));
    assert!(has(Lang::Ruby, "def go?(a) = @b + \"#{a}\" + :sym", "go?", Kind::Function));
    assert!(has(Lang::Php, "<?php $a = \"x $b\"; $this->c();", "$b", Kind::Variable));
    assert!(has(Lang::Php, "<?php $a = \"x $b\"; $this->c();", "c", Kind::Function));
    assert!(has(Lang::C, "#include <stdio.h>\nint main(void) { return 0; }", "<stdio.h>", Kind::String));
    assert!(has(Lang::C, "#include <stdio.h>\nint main(void) { return 0; }", "#include", Kind::Macro));
    assert!(has(Lang::Cpp, "auto s = R\"x(a)\"b)x\";", "R\"x(a)\"b)x\"", Kind::String));
    assert!(has(Lang::Sql, "SELECT id FROM users -- all", "SELECT", Kind::Keyword));
    assert!(has(Lang::Hcl, "resource \"aws_s3\" \"b\" { name = \"${var.x}\" }", "x", Kind::Property));
    assert!(has(Lang::Go, "x := `raw\nstring`", "`raw\nstring`", Kind::String));
  }
}
