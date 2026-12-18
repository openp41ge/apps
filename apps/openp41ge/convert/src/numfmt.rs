//! Excel's number formats: a cell's value as Excel shows it, by its format code ("#,##0.00",
//! "[Red](0.0%)", "d mmm yyyy", "General" …).
use crate::js::{self, round, to_fixed};

/// What to draw, left to right: `hidden` takes the room of its text without showing it (a format's
/// `_x` and `?`), `fill` repeats its text to fill the cell (a format's `*x`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part { pub text: String, pub hidden: bool, pub fill: bool }
fn part(text: impl Into<String>) -> Part { Part { text: text.into(), ..Default::default() } }
fn blank(text: impl Into<String>) -> Part { Part { text: text.into(), hidden: true, fill: false } }

#[derive(Debug, Clone, PartialEq)]
pub enum Value { Number(f64), Text(String), Bool(bool), Error(String) }

/// `fits` says whether text fits the cell, for General, which drops decimals to fit.
#[derive(Default, Clone, Copy)]
pub struct Options<'a> { pub date1904: bool, pub fits: Option<&'a dyn Fn(&str) -> bool> }

/// The region of a locale, "GB" in "en_GB".
pub fn region(locale: &str) -> String { locale.split(['-', '_', '.']).nth(1).unwrap_or_default().to_uppercase() }
pub fn short_date(locale: &str) -> &'static str { if region(locale) == "US" || locale.starts_with("en-PH") || locale.starts_with("en_PH") { "m/d/yyyy" } else { "dd/mm/yyyy" } }

/// A built-in format's code. As in Excel, the short date (ids 14 and 22) and the currency formats
/// (5–8, 42 and 44) follow the locale: its date order and its currency's symbol.
pub fn builtin(id: u32, locale: &str) -> Option<String> {
  let code = match id {
    0 => "General", 1 => "0", 2 => "0.00", 3 => "#,##0", 4 => "#,##0.00",
    5 => "\"$\"#,##0_);(\"$\"#,##0)", 6 => "\"$\"#,##0_);[Red](\"$\"#,##0)", 7 => "\"$\"#,##0.00_);(\"$\"#,##0.00)", 8 => "\"$\"#,##0.00_);[Red](\"$\"#,##0.00)",
    9 => "0%", 10 => "0.00%", 11 => "0.00E+00", 12 => "# ?/?", 13 => "# ??/??",
    14 => return Some(short_date(locale).into()), 22 => return Some(format!("{} h:mm", short_date(locale))),
    15 => "d-mmm-yy", 16 => "d-mmm", 17 => "mmm-yy", 18 => "h:mm AM/PM", 19 => "h:mm:ss AM/PM", 20 => "h:mm", 21 => "h:mm:ss",
    37 => "#,##0 ;(#,##0)", 38 => "#,##0 ;[Red](#,##0)", 39 => "#,##0.00;(#,##0.00)", 40 => "#,##0.00;[Red](#,##0.00)",
    41 => "_(* #,##0_);_(* (#,##0);_(* \"-\"_);_(@_)", 42 => "_(\"$\"* #,##0_);_(\"$\"* (#,##0);_(\"$\"* \"-\"_);_(@_)",
    43 => "_(* #,##0.00_);_(* (#,##0.00);_(* \"-\"??_);_(@_)", 44 => "_(\"$\"* #,##0.00_);_(\"$\"* (#,##0.00);_(\"$\"* \"-\"??_);_(@_)",
    45 => "mm:ss", 46 => "[h]:mm:ss", 47 => "mmss.0", 48 => "##0.0E+0", 49 => "@",
    _ => return None,
  };
  let symbol = match region(locale).as_str() {
    "AT" | "BE" | "CY" | "DE" | "EE" | "ES" | "FI" | "FR" | "GR" | "HR" | "IE" | "IT" | "LT" | "LU" | "LV" | "MT" | "NL" | "PT" | "SI" | "SK" => "€",
    "GB" => "£", "JP" | "CN" => "¥", "IN" => "₹", "KR" => "₩", "CH" => "CHF", "SE" | "NO" | "DK" => "kr", "PL" => "zł", "BR" => "R$", "ZA" => "R", "RU" => "₽", "TR" => "₺", "IL" => "₪",
    _ => "$",
  };
  Some(code.replace("\"$\"", &format!("\"{symbol}\"")))
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

// --- Parsing -------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Tok { Lit(String), Pad(String), Fill(String), Elapsed(char, usize), AmPm(String), Date(char, usize), General, Exp(bool), Digit(char), Denom(f64), Slash, Point, Comma, Percent, Text }
impl Tok {
  fn is_digit(&self) -> bool { matches!(self, Tok::Digit(_)) }
  /// Drawn as it is, whatever the value.
  fn simple(&self) -> Part {
    match self { Tok::Lit(t) => part(t), Tok::Pad(t) => blank(t), Tok::Fill(t) => Part { text: t.clone(), hidden: false, fill: true }, _ => part("") }
  }
}
#[derive(Debug, Default)]
struct Section { tokens: Vec<Tok>, color: Option<&'static str>, condition: Option<(String, f64)> }
impl Section {
  fn is_date(&self) -> bool { self.tokens.iter().any(|t| matches!(t, Tok::Date(..) | Tok::Elapsed(..) | Tok::AmPm(_))) }
  fn is_text(&self) -> bool { self.tokens.contains(&Tok::Text) }
}

fn colour(name: &str) -> Option<&'static str> {
  const INDEXED: [&str; 8] = ["#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#ff00ff", "#00ffff"];
  Some(match name {
    "black" => INDEXED[0], "white" => INDEXED[1], "red" => INDEXED[2], "green" => INDEXED[3], "blue" => INDEXED[4], "yellow" => INDEXED[5], "magenta" => INDEXED[6], "cyan" => INDEXED[7],
    _ => INDEXED[(name.strip_prefix("color")?.trim().parse::<usize>().ok()?.checked_sub(1)?) % 8],
  })
}

fn parse(code: &str) -> Vec<Section> {
  let c: Vec<char> = code.chars().collect();
  let mut sections = vec![Section::default()];
  let mut i = 0;
  let find = |what: char, from: usize| c.iter().skip(from).position(|x| *x == what).map_or(c.len(), |n| n + from);
  while i < c.len() {
    let section = sections.last_mut().expect("one at least");
    let tokens = &mut section.tokens;
    let next = || c.get(i + 1).map_or(" ".into(), char::to_string);
    let starts = |what: &str| what.chars().enumerate().all(|(k, w)| c.get(i + k).is_some_and(|x| x.eq_ignore_ascii_case(&w)));
    match c[i] {
      ';' => { sections.push(Section::default()); i += 1; }
      '"' => { let end = find('"', i + 1); tokens.push(Tok::Lit(c[i + 1..end].iter().collect())); i = end + 1; }
      '\\' | '!' => { if let Some(x) = c.get(i + 1) { tokens.push(Tok::Lit(x.to_string())); } i += 2; }
      '_' => { tokens.push(Tok::Pad(next())); i += 2; }
      '*' => { tokens.push(Tok::Fill(next())); i += 2; }
      '[' => {
        let end = find(']', i);
        let inner: String = c[i + 1..end].iter().collect();
        i = end + 1;
        let lower = inner.to_lowercase();
        let op = ["<=", ">=", "<>", "<", ">", "="].into_iter().find(|op| inner.starts_with(op));
        if let Some(color) = colour(&lower) { section.color = Some(color); }
        else if let Some((op, Ok(n))) = op.map(|op| (op, inner[op.len()..].trim().parse())) { section.condition = Some((op.into(), n)); }
        else if let Some(unit) = lower.chars().next().filter(|u| "hms".contains(*u) && lower.chars().all(|x| x == *u)) { tokens.push(Tok::Elapsed(unit, lower.len())); }
        // A currency or locale: [$€-809] shows €; [$-409] shows nothing.
        else if let Some(symbol) = inner.strip_prefix('$').and_then(|s| s.split('-').next()).filter(|s| !s.is_empty()) { tokens.push(Tok::Lit(symbol.into())); }
        // Anything else ([DBNum1], calendars) is left out.
      }
      _ if starts("am/pm") || starts("a/p") => { let n = if starts("am/pm") { 5 } else { 3 }; tokens.push(Tok::AmPm(c[i..i + n].iter().collect())); i += n; }
      x if "yYdDhHsSmM".contains(x) => {
        let n = c[i..].iter().take_while(|y| y.eq_ignore_ascii_case(&x)).count();
        tokens.push(Tok::Date(x.to_ascii_lowercase(), n));
        i += n;
      }
      _ if starts("general") => { tokens.push(Tok::General); i += 7; }
      'E' | 'e' if matches!(c.get(i + 1), Some('+' | '-')) => { tokens.push(Tok::Exp(c[i + 1] == '+')); i += 2; }
      x @ ('0' | '#' | '?') => { tokens.push(Tok::Digit(x)); i += 1; }
      '1'..='9' if tokens.contains(&Tok::Slash) => {
        // A fixed denominator (# ?/8).
        let digits: String = c[i..].iter().take_while(|x| x.is_ascii_digit()).collect();
        tokens.push(Tok::Denom(digits.parse().unwrap_or(1.0)));
        i += digits.len();
      }
      x => {
        tokens.push(match x {
          '.' => Tok::Point, ',' => Tok::Comma, '%' => Tok::Percent, '@' => Tok::Text,
          '/' if tokens.iter().any(Tok::is_digit) && !tokens.iter().any(|t| matches!(t, Tok::Date(..))) => Tok::Slash,
          x => Tok::Lit(x.into()),
        });
        i += 1;
      }
    }
  }
  // Minutes or months: m after an hour or before a second is minutes ('M' here).
  for s in &mut sections {
    let dates: Vec<usize> = (0..s.tokens.len()).filter(|&k| matches!(s.tokens[k], Tok::Date(..) | Tok::Elapsed(..))).collect();
    let unit = |t: &Tok| match t { Tok::Date(u, _) | Tok::Elapsed(u, _) => *u, _ => ' ' };
    for (k, &at) in dates.iter().enumerate() {
      let Tok::Date('m', width @ 1..=2) = s.tokens[at] else { continue };
      if (k > 0 && unit(&s.tokens[dates[k - 1]]) == 'h') || dates.get(k + 1).is_some_and(|&n| unit(&s.tokens[n]) == 's') { s.tokens[at] = Tok::Date('M', width); }
    }
  }
  sections
}

// --- Formatting ----------------------------------------------------------------------------------

/// The value's parts, and the colour the format sets ([Red]), if it does.
pub fn format(value: &Value, code: &str, options: Options) -> (Vec<Part>, Option<&'static str>) {
  let finish = |parts: Vec<Part>, color| (parts.into_iter().filter(|p| !p.text.is_empty() || p.fill).collect(), color);
  let plain = code.trim().eq_ignore_ascii_case("general");
  match value {
    Value::Bool(b) => finish(vec![part(if *b { "TRUE" } else { "FALSE" })], None),
    Value::Error(e) => finish(vec![part(e)], None),
    Value::Text(text) if plain => finish(vec![part(text)], None),
    Value::Text(text) => {
      // Text uses the text section (the fourth, or one with @), else shows as it is.
      let sections = parse(code);
      let Some(s) = sections.get(3).or(sections.iter().find(|s| s.is_text())) else { return finish(vec![part(text)], None) };
      finish(s.tokens.iter().map(|t| if *t == Tok::Text { part(text) } else { t.simple() }).collect(), s.color)
    }
    Value::Number(n) if plain => finish(vec![general(*n, options)], None),
    Value::Number(n) => {
      let sections = parse(code);
      let (section, sign) = pick(&sections, *n);
      if section.is_date() && *n < 0.0 { return (vec![Part { text: "#".into(), hidden: false, fill: true }], None); }
      finish(render(section, if sign { *n } else { n.abs() }, options), section.color)
    }
  }
}

/// Which section a number uses, and whether it shows its own minus sign.
fn pick(sections: &[Section], value: f64) -> (&Section, bool) {
  let conditions = sections.iter().filter(|s| s.condition.is_some()).count();
  if conditions > 0 {
    for (i, s) in sections.iter().enumerate() {
      let Some((op, n)) = &s.condition else { continue };
      let holds = match op.as_str() { "<" => value < *n, ">" => value > *n, "=" => value == *n, "<=" => value <= *n, ">=" => value >= *n, _ => value != *n };
      if holds { return (s, i == 0 && value < 0.0); }
    }
    return match sections.iter().position(|s| s.condition.is_none() && !s.is_text()) {
      Some(at) => (&sections[at], value < 0.0 && at <= 1 && conditions < 2),
      None => (&sections[sections.len() - 1], value < 0.0 && conditions < 2),
    };
  }
  let numeric = &sections[..sections.len().min(3)];
  if value > 0.0 || numeric.len() == 1 || (value == 0.0 && numeric.len() == 2) { return (&numeric[0], value < 0.0); }
  (&numeric[if value < 0.0 { 1 } else { 2 }], false)
}

fn render(section: &Section, value: f64, options: Options) -> Vec<Part> {
  if section.is_date() {
    // Excel has no dates before its first or after the year 9999: the cell fills with #s.
    if !(value < 2_958_466.0) { return vec![Part { text: "#".into(), hidden: false, fill: true }]; }
    return render_date(section, value, options);
  }
  // (A number in a cell formatted as text shows as General does.)
  if section.tokens.iter().any(|t| matches!(t, Tok::General | Tok::Text)) && !section.tokens.iter().any(Tok::is_digit) {
    return section.tokens.iter().map(|t| if matches!(t, Tok::General | Tok::Text) { general(value, options) } else { t.simple() }).collect();
  }
  render_number(section, value)
}

// --- Numbers -------------------------------------------------------------------------------------

fn render_number(section: &Section, value: f64) -> Vec<Part> {
  let tokens = &section.tokens[..];
  let mut v = value * 100f64.powi(tokens.iter().filter(|t| **t == Tok::Percent).count() as i32);
  if tokens.contains(&Tok::Slash) { return render_fraction(tokens, v); }
  let exp_at = tokens.iter().position(|t| matches!(t, Tok::Exp(_)));
  let mantissa_end = exp_at.unwrap_or(tokens.len());
  let point_at = tokens.iter().position(|t| *t == Tok::Point);
  let point = point_at.filter(|p| *p < mantissa_end);
  let int_end = point.unwrap_or(mantissa_end);
  // Thousands: a comma between digit placeholders groups; commas right after the last integer
  // placeholder (before the point or the end) scale by a thousand each.
  let digit_at: Vec<usize> = (0..int_end).filter(|&k| tokens[k].is_digit()).collect();
  let mut grouping = false;
  let mut scale = 0;
  for k in (0..mantissa_end).filter(|&k| tokens[k] == Tok::Comma) {
    match (digit_at.first(), digit_at.last()) {
      (Some(&first), Some(&last)) if k > first && k < last => grouping = true,
      (_, Some(&last)) if k > last && (k < int_end || point_at.is_none()) => scale += 1,
      (None, None) if point_at.is_none() => scale += 1,
      _ => {}
    }
  }
  v /= 1000f64.powi(scale);
  let after = point.map_or(&[][..], |p| &tokens[p + 1..mantissa_end]);
  let frac: Vec<char> = after.iter().filter_map(|t| if let Tok::Digit(c) = t { Some(*c) } else { None }).collect();
  let decimals = frac.len();

  let mut exponent = 0;
  if exp_at.is_some() && v != 0.0 {
    let int_digits = digit_at.len().max(1) as i32;
    exponent = v.abs().log10().floor() as i32;
    // Engineering-style formats (##0.0E+0): the exponent a multiple of the integer placeholders.
    if digit_at.len() > 1 && tokens[..int_end].contains(&Tok::Digit('#')) { exponent = exponent.div_euclid(int_digits) * int_digits; } else { exponent -= int_digits - 1; }
    v /= 10f64.powf(exponent as f64);
    if js::number(&to_fixed(v.abs(), decimals)) >= 10f64.powi(int_digits) { v /= 10.0; exponent += 1; }
  }

  let fixed = round_fixed(v.abs(), decimals);
  let (int, fraction) = fixed.split_once('.').unwrap_or((&fixed, ""));
  let int = if int == "0" { "" } else { int };
  let mut out = Vec::new();
  if v < 0.0 && js::number(&fixed) != 0.0 { out.push(part("-")); }

  // Integer placeholders, right to left: each takes a digit; the leftmost takes the rest.
  let mut left = digit_at.len();
  let mut digits = int;
  let mut taken: Vec<&str> = vec![""; left];
  while left > 0 {
    left -= 1;
    let at = if left == 0 { 0 } else { digits.len().saturating_sub(1) };
    (digits, taken[left]) = digits.split_at(at);
  }
  let mut shown = taken.into_iter();
  let mut whole: Vec<(Part, bool)> = Vec::new(); // each with whether it's digits
  for t in &tokens[..int_end] {
    match t {
      Tok::Digit(c) => match (shown.next().unwrap_or(""), c) {
        ("", '0') => whole.push((part("0"), true)),
        ("", '?') => whole.push((blank("0"), false)),
        ("", _) => {}
        (got, _) => whole.push((part(got), true)),
      },
      Tok::Comma => {}
      Tok::Percent => whole.push((part("%"), false)),
      t => whole.push((t.simple(), false)),
    }
  }
  if grouping {
    // Group the digits written (they're consecutive parts), from the right.
    let all: String = whole.iter().filter(|p| p.1).map(|p| p.0.text.as_str()).collect();
    let mut grouped = String::new();
    for (i, c) in all.chars().enumerate() { if i > 0 && (all.len() - i) % 3 == 0 { grouped.push(','); } grouped.push(c); }
    let mut grouped = Some(grouped);
    for (p, is_digits) in whole { if !is_digits { out.push(p); } else if let Some(g) = grouped.take() { out.push(part(g)); } }
  } else { out.extend(whole.into_iter().map(|p| p.0)); }

  if point.is_some() {
    // Trailing zeros: shown for 0, dropped for #, blank for ?.
    let digits: Vec<char> = fraction.chars().chain(std::iter::repeat('0')).take(decimals).collect();
    let keep = (0..decimals).rev().find(|&k| digits[k] != '0' || frac[k] == '0').map_or(0, |k| k + 1);
    out.push(part("."));
    let mut n = 0;
    for t in after {
      match t {
        Tok::Digit(c) => { if n < keep { out.push(part(digits[n])); } else if *c == '?' { out.push(blank("0")); } n += 1; }
        Tok::Percent => out.push(part("%")),
        Tok::Comma => {}
        t => out.push(t.simple()),
      }
    }
  }
  if let Some(at) = exp_at {
    let rest = &tokens[at + 1..];
    let sign = if exponent < 0 { "-" } else if tokens[at] == Tok::Exp(true) { "+" } else { "" };
    out.push(part(format!("E{sign}{:0width$}", exponent.abs(), width = rest.iter().filter(|t| t.is_digit()).count())));
    out.extend(rest.iter().filter(|t| !t.is_digit()).map(|t| if *t == Tok::Percent { part("%") } else { t.simple() }));
  }
  out
}

/// x to `decimals` places, rounding halves away from zero (as Excel does), without exponents.
fn round_fixed(x: f64, decimals: usize) -> String {
  let factor = 10f64.powi(decimals as i32);
  to_fixed(round((x * factor) * (1.0 + f64::EPSILON)) / factor, decimals)
}

fn render_fraction(tokens: &[Tok], value: f64) -> Vec<Part> {
  let slash = tokens.iter().position(|t| *t == Tok::Slash).unwrap_or(0);
  let after = &tokens[slash + 1..];
  let fixed = after.iter().find_map(|t| if let Tok::Denom(n) = t { Some(*n) } else { None });
  let den_digits = after.iter().filter(|t| t.is_digit()).count();
  // The numerator's placeholders are the digits just before the slash (after a space or literal);
  // any before those are the whole number's.
  let numerator = tokens[..slash].iter().rposition(|t| !t.is_digit()).map_or(0, |k| k + 1);
  let (prefix, num_tokens) = (&tokens[..numerator], &tokens[numerator..slash]);
  let has_whole = prefix.iter().any(Tok::is_digit);
  let mut abs = value.abs();
  let mut whole = 0.0;
  if has_whole { whole = abs.floor(); abs -= whole; }
  let (mut num, den) = match fixed { Some(d) => (round(abs * d), d), None => best_fraction(abs, 10f64.powi(den_digits.clamp(1, 9) as i32) - 1.0) };
  if has_whole && num == den { whole += 1.0; num = 0.0; }
  let mut out = Vec::new();
  if value < 0.0 { out.push(part("-")); }
  let mut wrote = false;
  for t in prefix {
    if !t.is_digit() { out.push(t.simple()); continue; }
    if !std::mem::replace(&mut wrote, true) { out.push(part(if whole != 0.0 || num == 0.0 { whole.to_string() } else { String::new() })); }
  }
  if num == 0.0 && has_whole {
    // A whole number: the fraction's room is left blank.
    out.push(blank(format!("{}/{}", "0".repeat(num_tokens.len()), fixed.map_or("0".repeat(den_digits), |d| d.to_string()))));
  } else {
    out.push(part(format!("{:>width$}", num.to_string(), width = num_tokens.iter().filter(|t| **t != Tok::Digit('#')).count())));
    out.push(part("/"));
    out.push(part(format!("{:<width$}", den.to_string(), width = if fixed.is_some() { 0 } else { den_digits })));
  }
  out.extend(after.iter().filter(|t| !t.is_digit() && !matches!(t, Tok::Denom(_))).map(Tok::simple));
  out
}

/// The nearest fraction with a denominator no more than `max` (continued fractions).
fn best_fraction(x: f64, max: f64) -> (f64, f64) {
  let (mut h0, mut h1, mut k0, mut k1) = (0.0, 1.0, 1.0, 0.0);
  let mut v = x;
  for _ in 0..64 {
    let a = v.floor();
    let (h2, k2) = (a * h1 + h0, a * k1 + k0);
    if k2 > max { break; }
    (h0, h1, k0, k1) = (h1, h2, k1, k2);
    if (v - a).abs() < 1e-12 { break; }
    v = 1.0 / (v - a);
  }
  // Check the semiconvergent bound too.
  let mut best = (h1, k1);
  if max <= 999.0 {
    for den in 1..=max as u32 {
      let den = den as f64;
      let num = round(x * den);
      if (x - num / den).abs() < (x - best.0 / best.1).abs() - 1e-15 { best = (num, den); }
    }
  }
  best
}

// --- General -------------------------------------------------------------------------------------

/// Excel's General: integers as they are, others to as many decimals as fit in 11 characters
/// (beside a minus sign), else in scientific notation; in a narrow cell, fewer decimals until it
/// fits (`fits`).
fn general(value: f64, options: Options) -> Part {
  if !value.is_finite() { return part(value.to_string()); }
  let mut candidates = general_candidates(value);
  let at = options.fits.and_then(|fits| candidates.iter().position(|c| fits(c))).unwrap_or(0);
  part(candidates.swap_remove(at))
}

fn general_candidates(value: f64) -> Vec<String> {
  let sign = if value < 0.0 { "-" } else { "" };
  let abs = value.abs();
  if abs == 0.0 { return vec!["0".into()]; }
  let trim = |s: &str| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.into() };
  let scientific = |digits: usize| {
    let s = format!("{abs:.digits$e}");
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let e: i32 = e.parse().unwrap_or(0);
    format!("{sign}{}E{}{:02}", trim(m), if e < 0 { '-' } else { '+' }, e.abs())
  };
  let mut out = Vec::new();
  if (1e-9..1e11).contains(&abs) {
    // Fixed: as many decimals as fit in 11 characters.
    let int_digits = abs.log10().floor() as i32 + 1;
    for d in (0..=(10 - int_digits.max(1)).max(0) as usize).rev() {
      let s = trim(&to_fixed(abs, d));
      if js::number(&s) != 0.0 { out.push(format!("{sign}{s}")); }
    }
  }
  out.extend((0..=5).rev().map(scientific));
  out.dedup();
  out
}

// --- Dates and times ------------------------------------------------------------------------------

/// A serial date as its year, month, day and weekday (Excel's 1900 system, with its 29 February
/// 1900; or 1904).
fn serial_to_date(serial: f64, date1904: bool) -> (i64, u32, u32, usize) {
  let mut days = serial.floor() as i64;
  if !date1904 {
    if days == 60 { return (1900, 2, 29, 3); }
    if days < 60 { days += 1; }
  }
  let day = days + if date1904 { -24107 } else { -25569 };
  let (y, m, d) = js::civil(day);
  let weekday = (day + 4).rem_euclid(7) as usize;
  if !date1904 && serial < 1.0 { (1900, 1, 0, weekday) } else { (y, m, d, weekday) }
}

fn render_date(section: &Section, value: f64, options: Options) -> Vec<Part> {
  let tokens = &section.tokens;
  let places = tokens.iter().position(|t| *t == Tok::Point).map_or(0, |p| tokens[p + 1..].iter().take_while(|t| t.is_digit()).count());
  // Round to the shown second (or fraction of one) first, carrying into the day.
  let fraction = 10f64.powi(places as i32);
  let unit = 86400.0 * fraction;
  let rounded = round(value * unit) / unit;
  let (y, month, d, weekday) = serial_to_date(rounded, options.date1904);
  let total = round((rounded - rounded.floor()) * 86400.0 * fraction) / fraction;
  let (h, minute, s) = ((total / 3600.0).floor() as i64, (total % 3600.0 / 60.0).floor() as i64, (total % 60.0).floor() as i64);
  let ampm = tokens.iter().any(|t| matches!(t, Tok::AmPm(_)));
  let month_name = MONTHS[month as usize - 1];
  let mut out = Vec::new();
  let mut k = 0;
  while k < tokens.len() {
    let two = |n: i64, width: usize| if width >= 2 { format!("{n:02}") } else { n.to_string() };
    out.push(match &tokens[k] {
      Tok::Date('y', w) => part(if *w <= 2 { format!("{:02}", y % 100) } else { y.to_string() }),
      Tok::Date('m', w) => part(match w { 1 | 2 => two(month as i64, *w), 3 => month_name[..3].into(), 5 => month_name[..1].into(), _ => month_name.into() }),
      Tok::Date('d', w) => part(match w { 1 | 2 => two(d as i64, *w), 3 => DAYS[weekday][..3].into(), _ => DAYS[weekday].into() }),
      Tok::Date('h', w) => part(two(if ampm { (h + 11) % 12 + 1 } else { h }, *w)),
      Tok::Date('M', w) => part(two(minute, *w)),
      Tok::Date(_, w) => part(two(s, *w)),
      Tok::Elapsed(unit, w) => {
        let seconds = round(value * 86400.0);
        let n = match unit { 'h' => (seconds / 3600.0).floor(), 'm' => (seconds / 60.0).floor(), _ => seconds };
        part(format!("{n:0w$}"))
      }
      Tok::AmPm(t) => part(match (t.len() > 3, h < 12) { (true, true) => "AM", (true, false) => "PM", (_, true) => "A", _ => "P" }),
      Tok::Point if places > 0 => { k += places; part(&to_fixed(total - total.floor(), places)[1..]) }
      Tok::Digit(c) => part(if *c == '0' { "0" } else { "" }),
      Tok::Point => part("."),
      Tok::Comma => part(","),
      t => t.simple(),
    });
    k += 1;
  }
  out
}

#[cfg(test)]
mod tests {
  use super::*;
  fn shown(value: f64, code: &str) -> String { format(&Value::Number(value), code, Options::default()).0.iter().map(|p| if p.hidden { " " } else if p.fill { "" } else { &p.text }).collect() }

  #[test]
  fn numbers() {
    for (value, code, text) in NUMBERS { assert_eq!(shown(*value, code), *text, "{value} as {code}"); }
  }
  include!("numfmt_cases.rs");

  #[test]
  fn text_and_colours() {
    let text = |t: &str, code| format(&Value::Text(t.into()), code, Options::default()).0.into_iter().map(|p| p.text).collect::<String>();
    assert_eq!(text("yes", "0;-0;0;\"<\"@\">\""), "<yes>");
    assert_eq!(text("yes", "0.00"), "yes");
    assert_eq!(format(&Value::Number(-1.0), "0;[Red]0", Options::default()).1, Some("#ff0000"));
    // A number in a cell formatted as text.
    assert_eq!(shown(42.5, "@"), "42.5");
  }

  #[test]
  fn locales() {
    assert_eq!(builtin(14, "en_GB").unwrap(), "dd/mm/yyyy");
    assert_eq!(builtin(14, "en-US").unwrap(), "m/d/yyyy");
    assert!(builtin(44, "en_GB").unwrap().contains('£') && builtin(6, "de_DE").unwrap().contains('€'));
  }
}
