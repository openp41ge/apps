//! Code read for openp41ge's code cards (the user's choice, 2026-12-28: our own, written from scratch
//! in Rust, with no other crate, and fast): each language's tokens, coloured by what they are, and
//! for each name, which declaration it means in its scope, so a caret on a variable lights up that
//! variable, not every word spelled the same.
//!
//! `analyse` lexes a whole file (`lex` for code, `markup` for HTML, CSS, Markdown, YAML, TOML, JSON
//! and Dockerfiles), then works out what each name refers to (`scope`). How exact that is depends on
//! the language: block-scoped `let`/`const`, parameters, closures and shadowing in Rust and
//! JavaScript; function scope in Python, PHP and JavaScript's `var`; Ruby's `def` scope gates. Where
//! a language doesn't say (shell, SQL, the markup languages), names spelled the same are one.

mod lang;
mod lex;
mod markup;
mod scope;

pub use lang::{language_of, Lang};

/// What a token is, for its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
  Keyword,
  Type,
  Function,
  Macro,
  Variable,
  Parameter,
  Property,
  Constant,
  String,
  Escape,
  Number,
  Comment,
  Operator,
  Punctuation,
  Tag,
  Attribute,
  Heading,
  Emphasis,
  Link,
  Label,
  Decorator,
  Regex,
}

impl Kind {
  /// Its short name, the class the card colours it by.
  pub fn name(self) -> &'static str {
    match self {
      Kind::Keyword => "kw", Kind::Type => "ty", Kind::Function => "fn", Kind::Macro => "mac",
      Kind::Variable => "var", Kind::Parameter => "par", Kind::Property => "prop", Kind::Constant => "con",
      Kind::String => "str", Kind::Escape => "esc", Kind::Number => "num", Kind::Comment => "com",
      Kind::Operator => "op", Kind::Punctuation => "pun", Kind::Tag => "tag", Kind::Attribute => "attr",
      Kind::Heading => "head", Kind::Emphasis => "em", Kind::Link => "link", Kind::Label => "lab",
      Kind::Decorator => "dec", Kind::Regex => "re",
    }
  }
  /// Whether a caret on it finds the others meant by it.
  pub fn named(self) -> bool {
    matches!(self, Kind::Variable | Kind::Parameter | Kind::Function | Kind::Type | Kind::Property | Kind::Constant | Kind::Macro | Kind::Tag | Kind::Attribute | Kind::Label | Kind::Decorator)
  }
}

/// A token: its bytes in the file, what it is, and (for a name) which binding it's one of: every
/// token meaning the same thing has the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token { pub start: usize, pub end: usize, pub kind: Kind, pub binding: Option<u32> }

/// A file read: its tokens in order, none overlapping, with gaps where there's only space.
pub struct Analysis { pub tokens: Vec<Token>, pub bindings: u32 }

/// Reads a file of a language: its tokens, and what each name means.
pub fn analyse(lang: Lang, text: &str) -> Analysis {
  let mut tokens = if lang.is_markup() { markup::lex(lang, text) } else { lex::lex(lang, text) };
  let bindings = scope::resolve(lang, text, &mut tokens);
  Analysis { tokens, bindings }
}

/// A file's lines, each its tokens as [start, end, kind, binding], counted in UTF-16 units from the
/// line's start (as a web page counts), the lines numbered from 1. `wanted`: which lines, and how
/// many characters of each are shown (a line's cut short past that).
pub fn lines_of(text: &str, analysis: &Analysis, wanted: &[usize], most: usize) -> Vec<(usize, Vec<(usize, usize, &'static str, Option<u32>)>)> {
  // Where each line starts, in bytes.
  let mut starts = vec![0];
  for (i, b) in text.bytes().enumerate() { if b == b'\n' { starts.push(i + 1); } }
  let mut out = Vec::new();
  for &n in wanted {
    let Some(&from) = starts.get(n.wrapping_sub(1)) else { continue };
    let mut to = starts.get(n).map_or(text.len(), |&s| s - 1);
    if to > from && text.as_bytes()[to - 1] == b'\r' { to -= 1; }
    let line = &text[from..to];
    // The bytes shown: `most` characters.
    let shown = line.char_indices().nth(most).map_or(line.len(), |(i, _)| i);
    let unit = |byte: usize| line[..byte.min(shown)].encode_utf16().count();
    let first = analysis.tokens.partition_point(|t| t.end <= from);
    let mut these = Vec::new();
    for t in &analysis.tokens[first..] {
      if t.start >= from + shown { break; }
      let (s, e) = (t.start.max(from) - from, t.end.min(from + shown) - from);
      if e > s { these.push((unit(s), unit(e), t.kind.name(), t.binding)); }
    }
    out.push((n, these));
  }
  out
}
