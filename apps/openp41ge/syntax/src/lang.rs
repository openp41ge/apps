//! The languages read, which files are which, and what each one's words and marks are: the lexer
//! (lex.rs) is one, told by these what to look for. Every language the abandoned code editor had
//! (the user's choice, 2026-12-28).

/// A language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
  Rust, JavaScript, TypeScript, Python, Go, Java, C, Cpp, Php, Ruby, Shell, Sql, Hcl,
  Toml, Yaml, Json, Html, Css, Markdown, Dockerfile,
}

/// Which language a file is, by its name. None: one not read, shown as plain text.
pub fn language_of(path: &str) -> Option<Lang> {
  let name = path.rsplit('/').next().unwrap_or(path);
  let lower = name.to_ascii_lowercase();
  if lower == "dockerfile" || lower.starts_with("dockerfile.") || lower.ends_with(".dockerfile") || lower == "containerfile" { return Some(Lang::Dockerfile); }
  if matches!(lower.as_str(), "makefile" | ".bashrc" | ".zshrc" | ".profile" | ".bash_profile") { return Some(Lang::Shell); }
  if matches!(lower.as_str(), "gemfile" | "rakefile" | "podfile" | "vagrantfile") { return Some(Lang::Ruby); }
  if matches!(lower.as_str(), "cargo.lock" | "pipfile" | "poetry.lock") { return Some(Lang::Toml); }
  let ext = lower.rsplit_once('.').map(|(_, e)| e)?;
  Some(match ext {
    "rs" => Lang::Rust,
    "js" | "mjs" | "cjs" | "jsx" => Lang::JavaScript,
    "ts" | "mts" | "cts" | "tsx" => Lang::TypeScript,
    "py" | "pyi" | "pyw" => Lang::Python,
    "go" => Lang::Go,
    "java" => Lang::Java,
    "c" | "h" => Lang::C,
    "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" | "ipp" | "inl" | "mm" | "m" => Lang::Cpp,
    "php" | "phtml" => Lang::Php,
    "rb" | "rake" | "gemspec" | "ru" => Lang::Ruby,
    "sh" | "bash" | "zsh" | "ksh" | "command" => Lang::Shell,
    "sql" => Lang::Sql,
    "tf" | "tfvars" | "hcl" | "nomad" => Lang::Hcl,
    "toml" => Lang::Toml,
    "yml" | "yaml" => Lang::Yaml,
    "json" | "jsonc" | "json5" | "webmanifest" | "babelrc" | "eslintrc" => Lang::Json,
    "html" | "htm" | "xhtml" | "xml" | "svg" | "vue" | "svelte" => Lang::Html,
    "css" | "scss" | "less" => Lang::Css,
    "md" | "markdown" | "mdx" => Lang::Markdown,
    _ => return None,
  })
}

impl Lang {
  /// Read by markup.rs rather than lex.rs.
  pub fn is_markup(self) -> bool { matches!(self, Lang::Toml | Lang::Yaml | Lang::Json | Lang::Html | Lang::Css | Lang::Markdown | Lang::Dockerfile) }
  pub(crate) fn spec(self) -> &'static Spec {
    match self {
      Lang::Rust => &RUST, Lang::JavaScript => &JS, Lang::TypeScript => &TS, Lang::Python => &PYTHON,
      Lang::Go => &GO, Lang::Java => &JAVA, Lang::C => &C, Lang::Cpp => &CPP, Lang::Php => &PHP,
      Lang::Ruby => &RUBY, Lang::Shell => &SHELL, Lang::Sql => &SQL, Lang::Hcl => &HCL,
      _ => &PLAIN,
    }
  }
}

/// A kind of string: how it opens and closes, whether `\` escapes in it, and what's code inside it
/// (`interp`: its opening and closing marks, such as `${` and `}`); `vars`, `$name` inside it.
#[derive(Clone, Copy)]
pub(crate) struct Quote { pub open: &'static str, pub close: &'static str, pub escapes: bool, pub multiline: bool, pub interp: Option<(&'static str, &'static str)>, pub vars: bool }
const fn q(open: &'static str, close: &'static str) -> Quote { Quote { open, close, escapes: true, multiline: false, interp: None, vars: false } }
const fn raw(open: &'static str, close: &'static str) -> Quote { Quote { open, close, escapes: false, multiline: true, interp: None, vars: false } }
const fn long(open: &'static str, close: &'static str) -> Quote { Quote { open, close, escapes: true, multiline: true, interp: None, vars: false } }

/// A language's words and marks, for the lexer.
pub(crate) struct Spec {
  pub line_comments: &'static [&'static str],
  pub block_comments: &'static [(&'static str, &'static str)],
  pub nested_comments: bool,
  pub quotes: &'static [Quote],
  /// Letters a string may start with before its quote, such as Python's f, r and b.
  pub prefixes: &'static str,
  pub keywords: &'static [&'static str],
  pub types: &'static [&'static str],
  pub constants: &'static [&'static str],
  /// Marks a name may have in it besides letters, digits and _.
  pub ident_extra: &'static str,
  /// Marks a variable starts with, such as PHP's and the shell's $.
  pub sigils: &'static str,
  pub case_insensitive: bool,
  /// A name starting with a capital is a type (Rust, Java, TypeScript...).
  pub upper_types: bool,
  pub rust: bool,
  pub decorators: bool,
  pub preprocessor: bool,
  /// `/.../` can be a regular expression, where a value is expected.
  pub regexes: bool,
  /// Ruby's symbols (:name) and method names ending ? or !.
  pub ruby: bool,
  pub heredocs: bool,
  pub operators: &'static [&'static str],
}

const OPS: &[&str] = &[
  ">>>=", "<<=", ">>=", "...", "===", "!==", "**=", "&&=", "||=", "??=", "<=>", "::", "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "??",
  "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>", "**", "..", ":=", "|>",
];

const C_LIKE_QUOTES: &[Quote] = &[q("\"", "\""), q("'", "'")];

pub(crate) const PLAIN: Spec = Spec {
  line_comments: &[], block_comments: &[], nested_comments: false, quotes: &[], prefixes: "", keywords: &[], types: &[], constants: &[],
  ident_extra: "", sigils: "", case_insensitive: false, upper_types: false, rust: false, decorators: false, preprocessor: false, regexes: false, ruby: false, heredocs: false, operators: OPS,
};

pub(crate) const RUST: Spec = Spec {
  line_comments: &["//"], block_comments: &[("/*", "*/")], nested_comments: true,
  // (Its raw strings, r#"..."#, and its chars and lifetimes, are lex.rs's own.)
  quotes: &[long("\"", "\"")], prefixes: "bc",
  keywords: &["as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "type", "union", "unsafe", "use", "where", "while", "yield", "macro_rules"],
  types: &["bool", "char", "str", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32", "f64"],
  constants: &["true", "false", "None", "Some", "Ok", "Err"],
  ident_extra: "", sigils: "", case_insensitive: false, upper_types: true, rust: true, decorators: false, preprocessor: false, regexes: false, ruby: false, heredocs: false, operators: OPS,
};

const JS_KEYWORDS: &[&str] = &["async", "await", "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do", "else", "export", "extends", "finally", "for", "from", "function", "get", "if", "import", "in", "instanceof", "let", "new", "of", "return", "set", "static", "super", "switch", "this", "throw", "try", "typeof", "var", "void", "while", "with", "yield", "as"];
const JS_QUOTES: &[Quote] = &[q("\"", "\""), q("'", "'"), Quote { open: "`", close: "`", escapes: true, multiline: true, interp: Some(("${", "}")), vars: false }];
pub(crate) const JS: Spec = Spec {
  line_comments: &["//"], block_comments: &[("/*", "*/")], nested_comments: false, quotes: JS_QUOTES, prefixes: "",
  keywords: JS_KEYWORDS, types: &[], constants: &["true", "false", "null", "undefined", "NaN", "Infinity"],
  ident_extra: "$", sigils: "", case_insensitive: false, upper_types: true, rust: false, decorators: true, preprocessor: false, regexes: true, ruby: false, heredocs: false, operators: OPS,
};
pub(crate) const TS: Spec = Spec {
  keywords: &["async", "await", "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do", "else", "export", "extends", "finally", "for", "from", "function", "get", "if", "import", "in", "instanceof", "let", "new", "of", "return", "set", "static", "super", "switch", "this", "throw", "try", "typeof", "var", "void", "while", "with", "yield", "as",
    "abstract", "declare", "enum", "implements", "interface", "keyof", "namespace", "module", "private", "protected", "public", "readonly", "type", "is", "infer", "satisfies", "override", "unique"],
  types: &["string", "number", "boolean", "any", "unknown", "never", "object", "symbol", "bigint"],
  ..JS
};

pub(crate) const PYTHON: Spec = Spec {
  line_comments: &["#"], block_comments: &[], nested_comments: false,
  quotes: &[long("\"\"\"", "\"\"\""), long("'''", "'''"), q("\"", "\""), q("'", "'")], prefixes: "rbfuRBFU",
  keywords: &["and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield", "match", "case", "self", "cls"],
  types: &["int", "float", "str", "bool", "bytes", "list", "dict", "set", "tuple", "object", "complex", "frozenset", "bytearray"],
  constants: &["True", "False", "None", "NotImplemented", "Ellipsis"],
  ident_extra: "", sigils: "", case_insensitive: false, upper_types: true, rust: false, decorators: true, preprocessor: false, regexes: false, ruby: false, heredocs: false, operators: OPS,
};

pub(crate) const GO: Spec = Spec {
  line_comments: &["//"], block_comments: &[("/*", "*/")], nested_comments: false, quotes: &[q("\"", "\""), q("'", "'"), raw("`", "`")], prefixes: "",
  keywords: &["break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough", "for", "func", "go", "goto", "if", "import", "interface", "map", "package", "range", "return", "select", "struct", "switch", "type", "var"],
  types: &["bool", "byte", "complex64", "complex128", "error", "float32", "float64", "int", "int8", "int16", "int32", "int64", "rune", "string", "uint", "uint8", "uint16", "uint32", "uint64", "uintptr", "any"],
  constants: &["true", "false", "nil", "iota"],
  ident_extra: "", sigils: "", case_insensitive: false, upper_types: false, rust: false, decorators: false, preprocessor: false, regexes: false, ruby: false, heredocs: false, operators: OPS,
};

pub(crate) const JAVA: Spec = Spec {
  line_comments: &["//"], block_comments: &[("/*", "*/")], nested_comments: false, quotes: &[long("\"\"\"", "\"\"\""), q("\"", "\""), q("'", "'")], prefixes: "",
  keywords: &["abstract", "assert", "break", "case", "catch", "class", "continue", "default", "do", "else", "enum", "extends", "final", "finally", "for", "if", "implements", "import", "instanceof", "interface", "native", "new", "package", "private", "protected", "public", "return", "static", "strictfp", "super", "switch", "synchronized", "this", "throw", "throws", "transient", "try", "volatile", "while", "var", "record", "yield", "sealed", "permits"],
  types: &["boolean", "byte", "char", "double", "float", "int", "long", "short", "void"],
  constants: &["true", "false", "null"],
  ident_extra: "$", sigils: "", case_insensitive: false, upper_types: true, rust: false, decorators: true, preprocessor: false, regexes: false, ruby: false, heredocs: false, operators: OPS,
};

const C_KEYWORDS: &[&str] = &["auto", "break", "case", "const", "continue", "default", "do", "else", "enum", "extern", "for", "goto", "if", "inline", "register", "restrict", "return", "sizeof", "static", "struct", "switch", "typedef", "union", "volatile", "while", "_Bool", "_Atomic", "_Noreturn", "_Static_assert", "_Thread_local", "_Alignas", "_Alignof", "_Generic"];
const C_TYPES: &[&str] = &["void", "char", "short", "int", "long", "float", "double", "signed", "unsigned", "bool", "size_t", "ssize_t", "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t", "uint32_t", "uint64_t", "intptr_t", "uintptr_t", "ptrdiff_t", "FILE", "wchar_t"];
pub(crate) const C: Spec = Spec {
  line_comments: &["//"], block_comments: &[("/*", "*/")], nested_comments: false, quotes: C_LIKE_QUOTES, prefixes: "LuU8",
  keywords: C_KEYWORDS, types: C_TYPES, constants: &["true", "false", "NULL"],
  ident_extra: "", sigils: "", case_insensitive: false, upper_types: false, rust: false, decorators: false, preprocessor: true, regexes: false, ruby: false, heredocs: false, operators: OPS,
};
pub(crate) const CPP: Spec = Spec {
  keywords: &["auto", "break", "case", "const", "continue", "default", "do", "else", "enum", "extern", "for", "goto", "if", "inline", "register", "return", "sizeof", "static", "struct", "switch", "typedef", "union", "volatile", "while",
    "alignas", "alignof", "catch", "class", "concept", "consteval", "constexpr", "constinit", "const_cast", "co_await", "co_return", "co_yield", "decltype", "delete", "dynamic_cast", "explicit", "export", "friend", "mutable", "namespace", "new", "noexcept", "operator", "override", "final", "private", "protected", "public", "reinterpret_cast", "requires", "static_assert", "static_cast", "template", "this", "thread_local", "throw", "try", "typeid", "typename", "using", "virtual",
    "@interface", "@implementation", "@end", "@property", "@synthesize", "@protocol", "self", "super"],
  types: &["void", "char", "short", "int", "long", "float", "double", "signed", "unsigned", "bool", "size_t", "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t", "uint32_t", "uint64_t", "wchar_t", "char8_t", "char16_t", "char32_t", "id", "BOOL"],
  constants: &["true", "false", "nullptr", "NULL", "YES", "NO", "nil"],
  upper_types: true, ..C
};

pub(crate) const PHP: Spec = Spec {
  line_comments: &["//", "#"], block_comments: &[("/*", "*/")], nested_comments: false,
  quotes: &[Quote { open: "\"", close: "\"", escapes: true, multiline: true, interp: None, vars: true }, long("'", "'")], prefixes: "",
  keywords: &["abstract", "and", "as", "break", "callable", "case", "catch", "class", "clone", "const", "continue", "declare", "default", "do", "echo", "else", "elseif", "empty", "enddeclare", "endfor", "endforeach", "endif", "endswitch", "endwhile", "enum", "extends", "final", "finally", "fn", "for", "foreach", "function", "global", "goto", "if", "implements", "include", "include_once", "instanceof", "insteadof", "interface", "isset", "list", "match", "namespace", "new", "or", "print", "private", "protected", "public", "readonly", "require", "require_once", "return", "static", "switch", "throw", "trait", "try", "unset", "use", "var", "while", "xor", "yield"],
  types: &["int", "float", "string", "bool", "array", "object", "mixed", "void", "iterable", "never", "self", "parent"],
  constants: &["true", "false", "null", "TRUE", "FALSE", "NULL"],
  ident_extra: "", sigils: "$", case_insensitive: false, upper_types: true, rust: false, decorators: false, preprocessor: false, regexes: false, ruby: false, heredocs: true, operators: OPS,
};

pub(crate) const RUBY: Spec = Spec {
  line_comments: &["#"], block_comments: &[("=begin", "=end")], nested_comments: false,
  quotes: &[Quote { open: "\"", close: "\"", escapes: true, multiline: true, interp: Some(("#{", "}")), vars: false }, long("'", "'"), Quote { open: "`", close: "`", escapes: true, multiline: true, interp: Some(("#{", "}")), vars: false }],
  prefixes: "",
  keywords: &["alias", "and", "begin", "break", "case", "class", "def", "defined?", "do", "else", "elsif", "end", "ensure", "for", "if", "in", "module", "next", "not", "or", "redo", "rescue", "retry", "return", "self", "super", "then", "undef", "unless", "until", "when", "while", "yield", "require", "require_relative", "include", "extend", "attr_reader", "attr_writer", "attr_accessor", "private", "protected", "public", "raise", "lambda", "proc", "loop"],
  types: &[], constants: &["true", "false", "nil", "__FILE__", "__LINE__"],
  ident_extra: "", sigils: "@$", case_insensitive: false, upper_types: true, rust: false, decorators: false, preprocessor: false, regexes: true, ruby: true, heredocs: true, operators: OPS,
};

pub(crate) const SHELL: Spec = Spec {
  line_comments: &["#"], block_comments: &[], nested_comments: false,
  quotes: &[Quote { open: "\"", close: "\"", escapes: true, multiline: true, interp: Some(("$(", ")")), vars: true }, raw("'", "'")], prefixes: "",
  keywords: &["if", "then", "else", "elif", "fi", "case", "esac", "for", "while", "until", "do", "done", "in", "function", "select", "time", "return", "exit", "local", "export", "readonly", "declare", "typeset", "unset", "shift", "break", "continue", "source", "eval", "exec", "set", "trap", "cd", "echo", "printf", "read", "test"],
  types: &[], constants: &["true", "false"],
  ident_extra: "-", sigils: "$", case_insensitive: false, upper_types: false, rust: false, decorators: false, preprocessor: false, regexes: false, ruby: false, heredocs: true, operators: &["&&", "||", ";;", ">>", "<<", "|&", "&>", ">&", "<&", "==", "!=", "=~", "+=", "-="],
};

pub(crate) const SQL: Spec = Spec {
  line_comments: &["--", "#"], block_comments: &[("/*", "*/")], nested_comments: false, quotes: &[q("'", "'"), q("\"", "\""), raw("`", "`")], prefixes: "",
  keywords: &["select", "from", "where", "and", "or", "not", "insert", "into", "values", "update", "set", "delete", "create", "table", "drop", "alter", "add", "column", "index", "view", "join", "inner", "outer", "left", "right", "full", "cross", "on", "using", "group", "by", "order", "having", "limit", "offset", "as", "distinct", "union", "all", "except", "intersect", "case", "when", "then", "else", "end", "is", "in", "exists", "between", "like", "ilike", "primary", "key", "foreign", "references", "unique", "check", "default", "constraint", "if", "begin", "commit", "rollback", "transaction", "with", "recursive", "returning", "asc", "desc", "cascade", "grant", "revoke", "trigger", "function", "procedure", "return", "returns", "declare", "language", "schema", "database", "replace", "temporary", "temp", "conflict", "do", "nothing", "over", "partition", "window", "lateral", "natural", "materialized"],
  types: &["int", "integer", "bigint", "smallint", "serial", "bigserial", "text", "varchar", "char", "boolean", "bool", "date", "time", "timestamp", "timestamptz", "interval", "numeric", "decimal", "real", "float", "double", "precision", "json", "jsonb", "uuid", "bytea", "blob"],
  constants: &["true", "false", "null"],
  ident_extra: "", sigils: "", case_insensitive: true, upper_types: false, rust: false, decorators: false, preprocessor: false, regexes: false, ruby: false, heredocs: false, operators: &["<>", "!=", "<=", ">=", "||", "::", "->>", "->", "=>"],
};

pub(crate) const HCL: Spec = Spec {
  line_comments: &["#", "//"], block_comments: &[("/*", "*/")], nested_comments: false,
  quotes: &[Quote { open: "\"", close: "\"", escapes: true, multiline: false, interp: Some(("${", "}")), vars: false }], prefixes: "",
  keywords: &["resource", "data", "variable", "output", "locals", "module", "provider", "terraform", "for", "in", "if", "else", "endif", "endfor", "dynamic", "content", "lifecycle", "depends_on", "count", "for_each", "each", "var", "local", "self", "path", "job", "group", "task"],
  types: &["string", "number", "bool", "list", "map", "set", "object", "tuple", "any"],
  constants: &["true", "false", "null"],
  ident_extra: "-", sigils: "", case_insensitive: false, upper_types: false, rust: false, decorators: false, preprocessor: false, regexes: false, ruby: false, heredocs: true, operators: OPS,
};

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn files_are_known_by_their_names() {
    assert_eq!(language_of("src/main.rs"), Some(Lang::Rust));
    assert_eq!(language_of("ui/App.tsx"), Some(Lang::TypeScript));
    assert_eq!(language_of("a/b/Dockerfile"), Some(Lang::Dockerfile));
    assert_eq!(language_of("main.tf"), Some(Lang::Hcl));
    assert_eq!(language_of("README.md"), Some(Lang::Markdown));
    assert_eq!(language_of("LICENSE"), None);
    assert_eq!(language_of("photo.png"), None);
  }
}
