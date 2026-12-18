//! JavaScript's numbers, where the layout depends on exactly how they round and read: these engines
//! were first written in JavaScript (SmartDoc's @smartdoc/pdf) and measured against Office's own
//! PDFs there, so their arithmetic is kept to the bit.

/// `Math.round`: halves go up, towards positive infinity.
pub fn round(x: f64) -> f64 {
  let f = x.floor();
  if x - f >= 0.5 { f + 1.0 } else { f }
}

/// `Number(text)`: NaN when it isn't one.
pub fn number(text: &str) -> f64 {
  let t = text.trim();
  if t.is_empty() { return 0.0; }
  if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
    return u64::from_str_radix(hex, 16).map(|v| v as f64).unwrap_or(f64::NAN);
  }
  if !t.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+' | b'e' | b'E')) { return f64::NAN; }
  t.parse().unwrap_or(f64::NAN)
}

/// `parseInt(text, 16)`: the hex digits it starts with, or None.
pub fn parse_hex(text: &str) -> Option<u32> {
  let digits: String = text.trim_start().chars().take_while(|c| c.is_ascii_hexdigit()).take(8).collect();
  u32::from_str_radix(&digits, 16).ok()
}

/// `toFixed`: rounded from the number's exact value, halves up.
pub fn to_fixed(x: f64, places: usize) -> String {
  let half = (x * 2f64.powi(places as i32 + 1)).fract() == 0.0 && format!("{x:.*}", places + 1).ends_with('5');
  format!("{:.*}", places, if half && x > 0.0 { x.next_up() } else { x })
}

/// A day's date from its number (1 January 1970 is 0), by Howard Hinnant's civil_from_days.
pub fn civil(days: i64) -> (i64, u32, u32) {
  let z = days + 719468;
  let era = z.div_euclid(146097);
  let doe = z.rem_euclid(146097);
  let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
  let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
  let mp = (5 * doy + 2) / 153;
  let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
  (yoe + era * 400 + i64::from(m <= 2), m as u32, d as u32)
}
/// A date's day number.
pub fn days(y: i64, m: i64, d: i64) -> i64 {
  let y = if m <= 2 { y - 1 } else { y };
  let era = y.div_euclid(400);
  let yoe = y.rem_euclid(400);
  let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
  era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

/// A number in lower-case Roman numerals.
pub fn roman(n: i64) -> String {
  let (mut n, mut out) = (n.min(100_000), String::new());
  for (v, s) in [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
    while n >= v { out += s; n -= v; }
  }
  out
}
