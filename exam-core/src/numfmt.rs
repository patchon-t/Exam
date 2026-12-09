//! Number formats: how a value looks in a cell, from an Excel format code
//! such as "#,##0.00", "0%", "d/m/yyyy" or `"฿"#,##0.00;[Red]-"฿"#,##0.00`.
//!
//! A code has up to four sections separated by ";": positive numbers,
//! negative numbers, zero, and text. Supported: digit placeholders (0 # ?),
//! thousands separators and scaling commas, decimals, percent, scientific
//! (E+), fractions (# ?/?), dates and times (d m y h s, AM/PM, [h] for
//! elapsed hours, `bbbb` for the Thai Buddhist-era year), colours such as
//! [Red], currency tags such as [$฿-41E], quoted text, "\" escapes, "_"
//! spaces and "*" fill (accounting formats), and "@" for the text itself.

use crate::Value;

/// A value as shown in a cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub text: String,
    /// A colour from the format, such as [Red], as 0xRRGGBB.
    pub color: Option<u32>,
    /// Where a "*" fill goes, as a byte offset into `text`: the grid widens
    /// the text there to fill the cell, so an accounting format puts the
    /// currency sign on the left and the number on the right.
    pub fill: Option<usize>,
}

impl Shown {
    fn plain(text: String) -> Shown {
        Shown { text, ..Shown::default() }
    }
}

/// Named formats, as in the Number Format list on the Home tab.
pub const NAMED: &[(&str, &str)] = &[
    ("General", "General"),
    ("Number", "0.00"),
    ("Currency", "\"฿\"#,##0.00"),
    ("Accounting", "_-\"฿\"* #,##0.00_-;-\"฿\"* #,##0.00_-;_-\"฿\"* \"-\"??_-;_-@_-"),
    ("Short Date", "d/m/yyyy"),
    ("Long Date", "dddd, d mmmm yyyy"),
    ("Time", "h:mm:ss"),
    ("Percentage", "0.00%"),
    ("Fraction", "# ?/?"),
    ("Scientific", "0.00E+00"),
    ("Text", "@"),
];

/// The name of a format code in [`NAMED`]. Other codes are named by what
/// they show, as Excel does ("#,##0" is a Number, "d mmm" a Short Date);
/// "Custom" if none fits.
pub fn name_of(code: &str) -> &'static str {
    if let Some((n, _)) = NAMED.iter().find(|(_, c)| *c == code) {
        return n;
    }
    let first = lex(split_sections(code)[0]);
    let t = &first.tokens;
    let lit = |s: &str| t.iter().any(|x| matches!(x, T::Lit(l) if l.contains(s)));
    if is_date_section(&first) {
        if has_date_part(code) {
            "Short Date"
        } else {
            "Time"
        }
    } else if t.contains(&T::Percent) {
        "Percentage"
    } else if t.iter().any(|x| matches!(x, T::Exp(_))) {
        "Scientific"
    } else if t.contains(&T::Slash) {
        "Fraction"
    } else if ["฿", "$", "€", "£", "¥"].iter().any(|c| lit(c)) {
        if t.contains(&T::Fill) {
            "Accounting"
        } else {
            "Currency"
        }
    } else if t.iter().any(|x| matches!(x, T::Digit(_))) {
        "Number"
    } else {
        "Custom"
    }
}

/// The format code for a currency with this symbol, with or without decimals.
pub fn currency(symbol: &str, decimals: bool) -> String {
    format!("\"{symbol}\"#,##0{}", if decimals { ".00" } else { "" })
}

/// A number in General format: up to 10 significant digits, and an exponent
/// for very large or very small numbers, as Excel shows them.
pub fn general(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return crate::plain_number(v);
    }
    let a = v.abs();
    if !(1e-9..1e11).contains(&a) {
        return scientific_general(v);
    }
    crate::rounded_digits(v, 10)
}

fn scientific_general(v: f64) -> String {
    let s = format!("{:.5e}", v); // "1.23457e20"
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let m = if m.contains('.') {
        m.trim_end_matches('0').trim_end_matches('.')
    } else {
        m
    };
    let e: i32 = e.parse().unwrap_or(0);
    format!("{m}E{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
}

// ----- Reading a format code ------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum T {
    Lit(String),
    /// 0, # or ?
    Digit(char),
    Point,
    Comma,
    Percent,
    /// E+ (true: always show the sign) or E-
    Exp(bool),
    Slash,
    /// y, m, d, h, s, b runs; "n" marks minutes (an m next to h or s).
    Date(String),
    /// "AM/PM", or "A/P" as written (its case is kept).
    AmPm(String),
    /// [h], [mm], [ss]: elapsed time.
    Elapsed(char, usize),
    Text,
    Fill,
    General,
}

#[derive(Clone, Debug, Default)]
struct Section {
    tokens: Vec<T>,
    color: Option<u32>,
    cond: Option<(String, f64)>,
}

fn color_named(name: &str) -> Option<u32> {
    Some(match name.to_ascii_lowercase().as_str() {
        "black" => 0x000000,
        "blue" => 0x0000FF,
        "cyan" => 0x00FFFF,
        "green" => 0x00B050,
        "magenta" => 0xFF00FF,
        "red" => 0xFF0000,
        "white" => 0xFFFFFF,
        "yellow" => 0xFFFF00,
        _ => return None,
    })
}

/// Split a code into sections at ";" (not inside quotes or brackets).
fn split_sections(code: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut quote, mut bracket, mut escape) = (0, false, false, false);
    for (i, ch) in code.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        match ch {
            '\\' if !quote => escape = true,
            '"' => quote = !quote,
            '[' if !quote => bracket = true,
            ']' if !quote => bracket = false,
            ';' if !quote && !bracket => {
                out.push(&code[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&code[start..]);
    out
}

fn lex(code: &str) -> Section {
    let chars: Vec<char> = code.chars().collect();
    let mut sec = Section::default();
    let mut i = 0;
    let starts = |i: usize, word: &str| -> bool {
        let w: Vec<char> = word.chars().collect();
        i + w.len() <= chars.len() && chars[i..i + w.len()].iter().zip(&w).all(|(a, b)| a.eq_ignore_ascii_case(b))
    };
    while i < chars.len() {
        let ch = chars[i];
        match ch {
            '"' => {
                let mut s = String::new();
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    s.push(chars[i]);
                    i += 1;
                }
                sec.tokens.push(T::Lit(s));
            }
            '\\' => {
                if let Some(c) = chars.get(i + 1) {
                    sec.tokens.push(T::Lit(c.to_string()));
                }
                i += 1;
            }
            '_' => {
                sec.tokens.push(T::Lit(" ".into()));
                i += 1;
            }
            '*' => {
                sec.tokens.push(T::Fill);
                i += 1;
            }
            '[' => {
                let mut s = String::new();
                i += 1;
                while i < chars.len() && chars[i] != ']' {
                    s.push(chars[i]);
                    i += 1;
                }
                let lower = s.to_ascii_lowercase();
                if let Some(c) = color_named(&s) {
                    sec.color = Some(c);
                } else if let Some(cur) = s.strip_prefix('$') {
                    let symbol = cur.split('-').next().unwrap_or("");
                    if !symbol.is_empty() {
                        sec.tokens.push(T::Lit(symbol.to_string()));
                    }
                } else if !lower.is_empty()
                    && lower.is_ascii()
                    && lower.chars().all(|c| c == lower.as_bytes()[0] as char)
                    && "hms".contains(&lower[..1])
                {
                    sec.tokens.push(T::Elapsed(lower.as_bytes()[0] as char, lower.len()));
                } else if let Some(op_end) = s.find(|c: char| !"<>=".contains(c)).filter(|&e| e > 0) {
                    if let Ok(n) = s[op_end..].trim().parse::<f64>() {
                        sec.cond = Some((s[..op_end].to_string(), n));
                    }
                }
            }
            '0' | '#' | '?' => sec.tokens.push(T::Digit(ch)),
            '.' => sec.tokens.push(T::Point),
            ',' => sec.tokens.push(T::Comma),
            '%' => sec.tokens.push(T::Percent),
            'E' | 'e' if matches!(chars.get(i + 1), Some('+') | Some('-')) => {
                sec.tokens.push(T::Exp(chars[i + 1] == '+'));
                i += 1;
            }
            '/' => sec.tokens.push(T::Slash),
            '@' => sec.tokens.push(T::Text),
            _ if starts(i, "General") => {
                sec.tokens.push(T::General);
                i += 6;
            }
            _ if starts(i, "AM/PM") => {
                sec.tokens.push(T::AmPm("AM/PM".into()));
                i += 4;
            }
            _ if starts(i, "A/P") => {
                sec.tokens.push(T::AmPm(chars[i..i + 3].iter().collect()));
                i += 2;
            }
            _ if "ymdhsbYMDHSB".contains(ch) => {
                let lower = ch.to_ascii_lowercase();
                let mut n = 0;
                while i + n < chars.len() && chars[i + n].to_ascii_lowercase() == lower {
                    n += 1;
                }
                sec.tokens.push(T::Date(lower.to_string().repeat(n)));
                i += n - 1;
            }
            _ => sec.tokens.push(T::Lit(ch.to_string())),
        }
        i += 1;
    }
    // An "m" right after an hour or right before a second means minutes.
    let time_like = |t: &T, c: char| match t {
        T::Date(d) => d.starts_with(c),
        T::Elapsed(e, _) => *e == c,
        _ => false,
    };
    let dates: Vec<usize> = (0..sec.tokens.len())
        .filter(|&k| matches!(sec.tokens[k], T::Date(_) | T::Elapsed(..)))
        .collect();
    for (pos, &k) in dates.iter().enumerate() {
        if let T::Date(d) = &sec.tokens[k] {
            if d.starts_with('m') && d.len() <= 2 {
                let after_hour = pos > 0 && time_like(&sec.tokens[dates[pos - 1]], 'h');
                let before_second = dates.get(pos + 1).is_some_and(|&n| time_like(&sec.tokens[n], 's'));
                if after_hour || before_second {
                    sec.tokens[k] = T::Date("n".repeat(d.len()));
                }
            }
        }
    }
    sec
}

fn is_date_section(sec: &Section) -> bool {
    sec.tokens.iter().any(|t| matches!(t, T::Date(_) | T::Elapsed(..) | T::AmPm(_)))
}

/// True if the code shows numbers as dates or times.
pub fn is_date(code: &str) -> bool {
    is_date_section(&lex(split_sections(code)[0]))
}

/// True if the code shows a calendar date (not only a time of day).
pub fn has_date_part(code: &str) -> bool {
    lex(split_sections(code)[0])
        .tokens
        .iter()
        .any(|t| matches!(t, T::Date(d) if !d.starts_with('h') && !d.starts_with('s') && !d.starts_with('n')))
}

/// True if the code shows numbers as percentages.
pub fn is_percent(code: &str) -> bool {
    let sec = lex(split_sections(code)[0]);
    !is_date_section(&sec) && sec.tokens.contains(&T::Percent)
}

/// True if the code is "@": everything typed stays text.
pub fn is_text(code: &str) -> bool {
    let secs = split_sections(code);
    secs.len() == 1 && lex(secs[0]).tokens.contains(&T::Text)
}

// ----- Showing a value --------------------------------------------------------

/// Show a value with a format code.
pub fn format_value(code: &str, value: &Value) -> Shown {
    match value {
        Value::Number(n) => format_number(code, *n),
        Value::Text(t) => format_text(code, t),
        Value::Bool(_) | Value::Error(_) => Shown::plain(value.display()),
    }
}

fn format_text(code: &str, text: &str) -> Shown {
    let secs = split_sections(code);
    let sec = match secs.len() {
        4.. => lex(secs[3]),
        1 if lex(secs[0]).tokens.contains(&T::Text) => lex(secs[0]),
        _ => return Shown::plain(text.to_string()),
    };
    let mut out = Shown {
        color: sec.color,
        ..Shown::default()
    };
    for t in &sec.tokens {
        match t {
            T::Lit(s) => out.text.push_str(s),
            T::Text => out.text.push_str(text),
            T::Fill => out.fill = Some(out.text.len()),
            _ => {}
        }
    }
    out
}

fn cond_holds((op, x): &(String, f64), n: f64) -> bool {
    match op.as_str() {
        "<" => n < *x,
        "<=" => n <= *x,
        ">" => n > *x,
        ">=" => n >= *x,
        "=" => n == *x,
        "<>" => n != *x,
        _ => false,
    }
}

/// Show a number with a format code.
pub fn format_number(code: &str, n: f64) -> Shown {
    if !n.is_finite() {
        return Shown::plain("#NUM!".into());
    }
    let secs: Vec<Section> = split_sections(code).into_iter().map(lex).collect();
    // Pick the section, and whether a minus sign is shown.
    let (sec, value, sign) = if secs.iter().any(|s| s.cond.is_some()) {
        let holds = |k: usize| secs.get(k).and_then(|s| s.cond.as_ref()).is_some_and(|c| cond_holds(c, n));
        let pick = if holds(0) {
            0
        } else if holds(1) {
            1
        } else if secs.len() > 2 {
            2
        } else if secs.len() == 2 && secs[1].cond.is_none() {
            1
        } else {
            0
        };
        // A section for negative numbers ("[<0]") writes its own sign.
        let own_sign = secs[pick].cond.as_ref().is_some_and(|(op, x)| op.starts_with('<') && *x <= 0.0);
        (&secs[pick], n.abs(), n < 0.0 && !own_sign)
    } else {
        match secs.len() {
            1 => (&secs[0], n.abs(), n < 0.0),
            _ if n > 0.0 => (&secs[0], n, false),
            _ if n < 0.0 => (&secs[1], -n, false),
            2 => (&secs[0], 0.0, false),
            _ => (&secs[2], 0.0, false),
        }
    };
    let mut out = if is_date_section(sec) {
        if n < 0.0 {
            return Shown::plain("#".repeat(8));
        }
        render_date(&sec.tokens, n)
    } else {
        render_number(&sec.tokens, value)
    };
    out.color = sec.color;
    // A negative number that rounds to zero shows no minus sign ("-0" in Excel
    // is rare and confusing).
    if sign && out.text.chars().any(|c| c.is_ascii_digit() && c != '0') {
        out.text.insert(0, '-');
        out.fill = out.fill.map(|f| f + 1);
    }
    out
}

/// `x` rounded to `dec` decimals, as decimal digits: (integer part, decimals).
/// Works on the 15 significant digits Excel keeps, so 1.005 → "1.01".
fn fixed(x: f64, dec: usize) -> (String, String) {
    let zero = || ("0".to_string(), "0".repeat(dec));
    if x == 0.0 {
        return zero();
    }
    let s = format!("{:.14e}", x.abs());
    let (m, e) = s.split_once('e').expect("exponent");
    let digits: Vec<u8> = m.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    let exp: i64 = e.parse().expect("exponent number");
    let mut point = exp + 1; // digits before the decimal point
    let keep = point + dec as i64;
    if keep < 0 {
        return zero();
    }
    let keep = keep as usize;
    let mut kept: Vec<u8> = (0..keep).map(|i| digits.get(i).copied().unwrap_or(0)).collect();
    if digits.get(keep).is_some_and(|&d| d >= 5) {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, 1);
                point += 1;
                break;
            }
            i -= 1;
            if kept[i] == 9 {
                kept[i] = 0;
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    let to_s = |d: &[u8]| d.iter().map(|d| (b'0' + d) as char).collect::<String>();
    if point <= 0 {
        let mut frac = "0".repeat((-point) as usize);
        frac.push_str(&to_s(&kept));
        frac.truncate(dec);
        while frac.len() < dec {
            frac.push('0');
        }
        return ("0".into(), frac);
    }
    let p = (point as usize).min(kept.len());
    let mut int = to_s(&kept[..p]);
    int.push_str(&"0".repeat(point as usize - p));
    let int = int.trim_start_matches('0');
    (if int.is_empty() { "0".into() } else { int.into() }, to_s(&kept[p..]))
}

fn render_number(tokens: &[T], v: f64) -> Shown {
    if tokens.contains(&T::General) {
        let mut out = Shown::default();
        for t in tokens {
            match t {
                T::General => out.text.push_str(&general(v)),
                T::Lit(s) => out.text.push_str(s),
                T::Fill => out.fill = Some(out.text.len()),
                _ => {}
            }
        }
        return out;
    }
    if let Some(e) = tokens.iter().position(|t| matches!(t, T::Exp(_))) {
        return render_scientific(tokens, e, v);
    }
    if let Some(s) = tokens.iter().position(|t| *t == T::Slash) {
        let has_digits_before = tokens[..s].iter().any(|t| matches!(t, T::Digit(_)));
        if has_digits_before {
            return render_fraction(tokens, s, v);
        }
    }
    render_plain(tokens, v)
}

fn render_plain(tokens: &[T], v: f64) -> Shown {
    let point = tokens.iter().position(|t| *t == T::Point);
    let end_int = point.unwrap_or(tokens.len());
    let int_idx: Vec<usize> = (0..end_int).filter(|&i| matches!(tokens[i], T::Digit(_))).collect();
    let dec_idx: Vec<usize> = match point {
        Some(p) => (p + 1..tokens.len()).filter(|&i| matches!(tokens[i], T::Digit(_))).collect(),
        None => Vec::new(),
    };
    let pct = tokens.iter().filter(|t| **t == T::Percent).count() as i32;
    let (first_int, last_int) = (int_idx.first().copied(), int_idx.last().copied());
    let comma_at = |i: usize| tokens[i] == T::Comma;
    let grouping = match (first_int, last_int) {
        (Some(a), Some(b)) => (a..b).any(comma_at),
        _ => false,
    };
    // Commas right after the last digit divide by 1,000 each.
    let last_digit = (0..tokens.len()).rev().find(|&i| matches!(tokens[i], T::Digit(_)));
    let scale = match (last_int, last_digit) {
        (_, Some(d)) if d + 1 < tokens.len() && comma_at(d + 1) => (d + 1..tokens.len()).take_while(|&i| comma_at(i)).count() as i32,
        (Some(b), _) => (b + 1..end_int).take_while(|&i| comma_at(i)).count() as i32,
        _ => 0,
    };
    let x = v * 100f64.powi(pct) / 1000f64.powi(scale);
    let (int_s, frac_s) = fixed(x, dec_idx.len());
    let int_digits: Vec<char> = if int_s == "0" { Vec::new() } else { int_s.chars().collect() };

    // What each whole-part placeholder shows.
    let mut int_out: Vec<String> = vec![String::new(); int_idx.len()];
    if grouping {
        let min_len = int_idx
            .iter()
            .position(|&i| tokens[i] == T::Digit('0'))
            .map_or(0, |p| int_idx.len() - p);
        let mut s: String = int_digits.iter().collect();
        while s.len() < min_len {
            s.insert(0, '0');
        }
        if let Some(first) = int_out.first_mut() {
            *first = group_thousands(&s);
        }
    } else {
        let mut rest = int_digits.clone();
        for k in (0..int_idx.len()).rev() {
            let ph = match tokens[int_idx[k]] {
                T::Digit(c) => c,
                _ => unreachable!(),
            };
            int_out[k] = match rest.pop() {
                Some(d) => d.to_string(),
                None => match ph {
                    '0' => "0".into(),
                    '?' => " ".into(),
                    _ => String::new(),
                },
            };
        }
        if let Some(first) = int_out.first_mut() {
            let extra: String = rest.into_iter().collect();
            first.insert_str(0, &extra);
        }
    }
    // What each decimal placeholder shows: trailing zeros go for # and ?.
    let frac: Vec<char> = frac_s.chars().collect();
    let mut dec_out: Vec<String> = frac.iter().map(|c| c.to_string()).collect();
    for k in (0..dec_idx.len()).rev() {
        match (tokens[dec_idx[k]].clone(), frac[k]) {
            (T::Digit('#'), '0') => dec_out[k].clear(),
            (T::Digit('?'), '0') => dec_out[k] = " ".into(),
            _ => break,
        }
    }

    let mut out = Shown::default();
    let mut digits_seen = false;
    for (i, t) in tokens.iter().enumerate() {
        match t {
            T::Lit(s) => out.text.push_str(s),
            T::Digit(_) => {
                if let Some(k) = int_idx.iter().position(|&j| j == i) {
                    out.text.push_str(&int_out[k]);
                } else if let Some(k) = dec_idx.iter().position(|&j| j == i) {
                    out.text.push_str(&dec_out[k]);
                }
                digits_seen = true;
            }
            T::Point if point == Some(i) => out.text.push('.'),
            T::Point => {}
            T::Comma if i < end_int && digits_seen => {}
            T::Comma => {
                // A comma outside the number (before the first digit) is text.
                if !digits_seen {
                    out.text.push(',');
                }
            }
            T::Percent => out.text.push('%'),
            T::Fill => out.fill = Some(out.text.len()),
            T::Slash => out.text.push('/'),
            _ => {}
        }
    }
    out
}

fn group_thousands(s: &str) -> String {
    let mut out = String::new();
    let n = s.len();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (n - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn render_scientific(tokens: &[T], e: usize, v: f64) -> Shown {
    let plus = matches!(tokens[e], T::Exp(true));
    let mant_tokens = &tokens[..e];
    let point = mant_tokens.iter().position(|t| *t == T::Point);
    let int_n = mant_tokens[..point.unwrap_or(e)]
        .iter()
        .filter(|t| matches!(t, T::Digit(_)))
        .count()
        .max(1) as i32;
    let dec = match point {
        Some(p) => mant_tokens[p..].iter().filter(|t| matches!(t, T::Digit(_))).count(),
        None => 0,
    };
    let mut exp = if v == 0.0 { 0 } else { v.log10().floor() as i32 };
    if int_n > 1 {
        // Engineering style: the exponent is a multiple of the whole digits.
        exp = exp.div_euclid(int_n) * int_n;
    }
    let mut mant = v / 10f64.powi(exp);
    let (i, _) = fixed(mant, dec);
    if v != 0.0 && i.len() as i32 > int_n {
        exp += int_n;
        mant = v / 10f64.powi(exp);
    }
    let mut out = render_plain(mant_tokens, mant);
    out.text.push('E');
    if exp < 0 {
        out.text.push('-');
    } else if plus {
        out.text.push('+');
    }
    let exp_digits = tokens[e + 1..].iter().take_while(|t| matches!(t, T::Digit(_))).count().max(1);
    out.text.push_str(&format!("{:0width$}", exp.abs(), width = exp_digits));
    for t in tokens[e + 1..].iter().skip_while(|t| matches!(t, T::Digit(_))) {
        if let T::Lit(s) = t {
            out.text.push_str(s);
        }
    }
    out
}

fn render_fraction(tokens: &[T], slash: usize, v: f64) -> Shown {
    // Denominator: digits written in the code (?/8) or placeholders (?/??).
    let after = &tokens[slash + 1..];
    let fixed_den: String = after
        .iter()
        .map_while(|t| match t {
            T::Lit(s) if s.len() == 1 && s.as_bytes()[0].is_ascii_digit() => Some(s.clone()),
            T::Digit('0') => Some("0".into()),
            _ => None,
        })
        .collect();
    let den_len = if fixed_den.is_empty() {
        after.iter().take_while(|t| matches!(t, T::Digit(_))).count()
    } else {
        after.iter().take_while(|t| matches!(t, T::Lit(_) | T::Digit('0'))).count()
    };
    let suffix = &after[den_len..];
    // Numerator: the placeholders right before the slash; a whole part may come before.
    let num_start = (0..slash)
        .rev()
        .take_while(|&i| matches!(tokens[i], T::Digit(_)))
        .last()
        .unwrap_or(slash);
    let num_len = slash - num_start;
    let int_end = (0..num_start).rev().find(|&i| matches!(tokens[i], T::Digit(_))).map(|i| i + 1);
    let has_int = int_end.is_some();

    let (whole, frac) = if has_int { (v.trunc(), v.fract()) } else { (0.0, v) };
    let (mut num, den) = if let Ok(d) = fixed_den.parse::<u64>() {
        ((frac * d as f64).round() as u64, d.max(1))
    } else {
        let max_den = 10u64.pow(den_len.clamp(1, 4) as u32) - 1;
        best_fraction(frac, max_den)
    };
    let mut whole = whole as u64;
    if has_int && num == den {
        whole += 1;
        num = 0;
    }
    let mut out = Shown::default();
    let push_lits = |out: &mut Shown, ts: &[T]| {
        for t in ts {
            match t {
                T::Lit(s) => out.text.push_str(s),
                T::Fill => out.fill = Some(out.text.len()),
                _ => {}
            }
        }
    };
    if let Some(ie) = int_end {
        let first_digit = tokens[..ie].iter().position(|t| matches!(t, T::Digit(_))).unwrap_or(0);
        push_lits(&mut out, &tokens[..first_digit]);
        let shows_zero = tokens[first_digit..ie].contains(&T::Digit('0'));
        if whole > 0 || num == 0 || shows_zero {
            out.text.push_str(&whole.to_string());
        }
        if num == 0 {
            push_lits(&mut out, suffix);
            return out;
        }
        push_lits(&mut out, &tokens[ie..num_start]);
    } else {
        push_lits(&mut out, &tokens[..num_start]);
    }
    let num_s = num.to_string();
    out.text.push_str(&" ".repeat(num_len.saturating_sub(num_s.len())));
    out.text.push_str(&num_s);
    out.text.push('/');
    let den_s = den.to_string();
    out.text.push_str(&den_s);
    if fixed_den.is_empty() {
        out.text.push_str(&" ".repeat(den_len.saturating_sub(den_s.len())));
    }
    push_lits(&mut out, suffix);
    out
}

/// The fraction closest to `x` (0 ≤ x < 1 usually) with a denominator up to `max_den`.
fn best_fraction(x: f64, max_den: u64) -> (u64, u64) {
    let mut best = (x.round() as u64, 1u64);
    let mut err = (x - best.0 as f64).abs();
    for d in 2..=max_den {
        let n = (x * d as f64).round();
        let e = (x - n / d as f64).abs();
        if e < err - 1e-12 {
            err = e;
            best = (n as u64, d);
        }
    }
    best
}

// ----- Dates --------------------------------------------------------------------

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// Days from 1970-01-01 to a date (proleptic Gregorian calendar).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { yoe + era * 400 + 1 } else { yoe + era * 400 }, m, d)
}

/// The Excel serial day number of a date (1 = 1 January 1900).
pub fn date_serial(y: i64, m: u32, d: u32) -> Option<f64> {
    if !(1..=12).contains(&m) || d == 0 || d > 31 || !(1900..=9999).contains(&y) {
        return None;
    }
    let days = days_from_civil(y, m, d);
    if civil_from_days(days) != (y, m, d) {
        return None; // 31 April and the like
    }
    let base = days_from_civil(1899, 12, 30);
    let serial = days - base;
    // Excel counts 29 February 1900, which did not exist.
    Some(if serial < 61 { serial - 1 } else { serial } as f64)
}

/// (year, month, day) for an Excel serial day number.
pub fn serial_date(serial: i64) -> (i64, u32, u32) {
    match serial {
        0 => (1900, 1, 0),
        60 => (1900, 2, 29),
        s if s < 60 => civil_from_days(days_from_civil(1899, 12, 31) + s),
        s => civil_from_days(days_from_civil(1899, 12, 30) + s),
    }
}

fn render_date(tokens: &[T], v: f64) -> Shown {
    // Fractional seconds: "ss.00".
    let sub = tokens
        .iter()
        .position(|t| *t == T::Point)
        .map(|p| tokens[p + 1..].iter().take_while(|t| **t == T::Digit('0')).count())
        .unwrap_or(0);
    let unit = 10i64.pow(sub as u32);
    let total = (v * 86_400.0 * unit as f64).round() as i64;
    let per_day = 86_400 * unit;
    let days = total.div_euclid(per_day);
    let rest = total.rem_euclid(per_day);
    let secs = rest / unit;
    let part = rest % unit;
    let (h, mi, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    let (y, mo, d) = serial_date(days);
    let weekday = (days - 1).rem_euclid(7) as usize;
    let twelve = tokens.iter().any(|t| matches!(t, T::AmPm(_)));
    let mut out = Shown::default();
    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i] {
            T::Lit(s) => out.text.push_str(s),
            T::Fill => out.fill = Some(out.text.len()),
            T::Date(code) => {
                let n = code.len();
                let text = match code.as_bytes()[0] {
                    b'y' if n <= 2 => format!("{:02}", y.rem_euclid(100)),
                    b'y' => format!("{y:04}"),
                    b'b' if n <= 2 => format!("{:02}", (y + 543).rem_euclid(100)),
                    b'b' => format!("{}", y + 543),
                    b'm' => match n {
                        1 => mo.to_string(),
                        2 => format!("{mo:02}"),
                        3 => MONTHS[mo as usize - 1][..3].to_string(),
                        5 => MONTHS[mo as usize - 1][..1].to_string(),
                        _ => MONTHS[mo as usize - 1].to_string(),
                    },
                    b'd' => match n {
                        1 => d.to_string(),
                        2 => format!("{d:02}"),
                        3 => DAYS[weekday][..3].to_string(),
                        _ => DAYS[weekday].to_string(),
                    },
                    b'h' => {
                        let hh = if twelve {
                            match h % 12 {
                                0 => 12,
                                x => x,
                            }
                        } else {
                            h
                        };
                        if n >= 2 {
                            format!("{hh:02}")
                        } else {
                            hh.to_string()
                        }
                    }
                    b'n' if n >= 2 => format!("{mi:02}"),
                    b'n' => mi.to_string(),
                    b's' if n >= 2 => format!("{s:02}"),
                    b's' => s.to_string(),
                    _ => String::new(),
                };
                out.text.push_str(&text);
            }
            T::Elapsed(c, n) => {
                let all_secs = total.div_euclid(unit);
                let x = match c {
                    'h' => all_secs / 3600,
                    'm' => all_secs / 60,
                    _ => all_secs,
                };
                out.text.push_str(&format!("{x:0width$}", width = *n));
            }
            T::AmPm(word) => {
                let pm = h >= 12;
                if word == "AM/PM" {
                    out.text.push_str(if pm { "PM" } else { "AM" });
                } else {
                    let (a, p) = (&word[..1], &word[2..3]);
                    out.text.push_str(if pm { p } else { a });
                }
            }
            T::Point if sub > 0 => {
                out.text.push('.');
                out.text.push_str(&format!("{part:0width$}", width = sub));
                i += sub;
            }
            T::Digit(c) => out.text.push(*c),
            T::Point => out.text.push('.'),
            T::Comma => out.text.push(','),
            T::Slash => out.text.push('/'),
            T::Percent => out.text.push('%'),
            _ => {}
        }
        i += 1;
    }
    out
}

/// A date or time typed into a cell: "2026-12-06", "6/12/2026" (day first),
/// "14:30", "2:30 PM", "6/12/2026 14:30". Returns the serial number and the
/// format to show it with.
pub fn parse_date_time(text: &str) -> Option<(f64, &'static str)> {
    let t = text.trim();
    let (date_part, time_part) = match t.split_once(' ') {
        Some((a, b)) if a.contains(['-', '/']) => (Some(a), Some(b.trim())),
        _ if t.contains(':') => (None, Some(t)),
        _ => (Some(t), None),
    };
    let mut serial = 0.0;
    let mut format = "";
    if let Some(dp) = date_part {
        let (y, m, d, f) = if let Some((y, rest)) = dp.split_once('-') {
            let (m, d) = rest.split_once('-')?;
            if y.len() != 4 {
                return None;
            }
            (y, m, d, "yyyy-mm-dd")
        } else {
            let mut it = dp.split('/');
            let (d, m, y) = (it.next()?, it.next()?, it.next()?);
            if it.next().is_some() || y.len() != 4 {
                return None;
            }
            (y, m, d, "d/m/yyyy")
        };
        let all_digits = |s: &str| !s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit());
        if !all_digits(y) || !all_digits(m) || !all_digits(d) {
            return None;
        }
        serial = date_serial(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)?;
        format = f;
    }
    if let Some(tp) = time_part {
        let upper = tp.to_ascii_uppercase();
        let (clock, ampm) = match upper.strip_suffix("PM").or_else(|| upper.strip_suffix("AM")) {
            Some(c) => (c.trim().to_string(), Some(upper.ends_with("PM"))),
            None => (upper.clone(), None),
        };
        let parts: Vec<&str> = clock.split(':').collect();
        if !(2..=3).contains(&parts.len())
            || parts
                .iter()
                .any(|p| p.is_empty() || p.len() > 2 || !p.bytes().all(|b| b.is_ascii_digit()))
        {
            return None;
        }
        let mut h: u32 = parts[0].parse().ok()?;
        let mi: u32 = parts[1].parse().ok()?;
        let s: u32 = parts.get(2).map_or(Some(0), |p| p.parse().ok())?;
        if let Some(pm) = ampm {
            if !(1..=12).contains(&h) {
                return None;
            }
            h = h % 12 + if pm { 12 } else { 0 };
        }
        if h > 23 || mi > 59 || s > 59 {
            return None;
        }
        serial += (h * 3600 + mi * 60 + s) as f64 / 86_400.0;
        format = match (date_part.is_some(), parts.len() == 3, ampm.is_some()) {
            (true, false, _) => {
                if format == "yyyy-mm-dd" {
                    "yyyy-mm-dd h:mm"
                } else {
                    "d/m/yyyy h:mm"
                }
            }
            (true, true, _) => {
                if format == "yyyy-mm-dd" {
                    "yyyy-mm-dd h:mm:ss"
                } else {
                    "d/m/yyyy h:mm:ss"
                }
            }
            (false, false, false) => "h:mm",
            (false, true, false) => "h:mm:ss",
            (false, false, true) => "h:mm AM/PM",
            (false, true, true) => "h:mm:ss AM/PM",
        };
    }
    Some((serial, format))
}

/// A date or time for the formula bar, in a form that reads back the same:
/// "6/12/2026", "14:30:00" or "6/12/2026 14:30:00".
pub fn edit_date(serial: f64, code: &str) -> String {
    let date = has_date_part(code) || serial >= 1.0;
    let time = serial.fract() != 0.0 || !has_date_part(code);
    let f = match (date, time) {
        (true, true) => "d/m/yyyy h:mm:ss",
        (true, false) => "d/m/yyyy",
        _ => "h:mm:ss",
    };
    format_number(f, serial).text
}

// ----- Changing a format ----------------------------------------------------------

/// The format with one decimal more (`delta` = 1) or fewer (-1), as the
/// "More decimals" and "Fewer decimals" buttons do. For General, the
/// decimals start from what the value shows now.
pub fn change_decimals(code: &str, delta: i32, value: Option<f64>) -> String {
    if code.eq_ignore_ascii_case("General") {
        let shown = value.map(general).unwrap_or_default();
        let now = shown
            .split_once('.')
            .map_or(0, |(_, f)| f.trim_end_matches(|c: char| !c.is_ascii_digit()).len()) as i32;
        let dec = (now + delta).max(0) as usize;
        return if dec == 0 { "0".into() } else { format!("0.{}", "0".repeat(dec)) };
    }
    let secs = split_sections(code);
    let changed: Vec<String> = secs
        .iter()
        .map(|sec| {
            if is_date_section(&lex(sec)) || !sec.contains(['0', '#', '?']) {
                return sec.to_string();
            }
            change_section_decimals(sec, delta)
        })
        .collect();
    changed.join(";")
}

fn change_section_decimals(sec: &str, delta: i32) -> String {
    let chars: Vec<char> = sec.chars().collect();
    // Positions of characters that are part of the number (not quoted text).
    let mut plain = vec![false; chars.len()];
    let (mut quote, mut bracket, mut skip) = (false, false, false);
    for (i, &c) in chars.iter().enumerate() {
        if skip {
            skip = false;
            continue;
        }
        match c {
            '"' => quote = !quote,
            '[' if !quote => bracket = true,
            ']' if !quote => bracket = false,
            '\\' | '_' | '*' if !quote && !bracket => skip = true,
            _ if !quote && !bracket => plain[i] = true,
            _ => {}
        }
    }
    let is_ph = |i: usize| plain[i] && matches!(chars[i], '0' | '#' | '?');
    // A section with only "?" (such as the zero section of Accounting) stays.
    if !(0..chars.len()).any(|i| plain[i] && matches!(chars[i], '0' | '#')) {
        return sec.to_string();
    }
    let Some(last_ph) = (0..chars.len()).rev().find(|&i| is_ph(i)) else {
        return sec.to_string();
    };
    // Only the mantissa of a scientific format changes.
    let exp = (0..chars.len()).find(|&i| plain[i] && matches!(chars[i], 'E' | 'e'));
    let last_ph = match exp {
        Some(e) => (0..e).rev().find(|&i| is_ph(i)).unwrap_or(last_ph),
        None => last_ph,
    };
    let point = (0..=last_ph).find(|&i| plain[i] && chars[i] == '.');
    let mut out = chars.clone();
    if delta > 0 {
        let insert = if point.is_some() { "0" } else { ".0" };
        for (k, c) in insert.chars().enumerate() {
            out.insert(last_ph + 1 + k, c);
        }
    } else if let Some(p) = point {
        if last_ph > p {
            out.remove(last_ph);
            if last_ph == p + 1 {
                out.remove(p);
            }
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(code: &str, n: f64) -> String {
        format_number(code, n).text
    }

    #[test]
    fn plain_numbers() {
        assert_eq!(f("General", 1234.5), "1234.5");
        assert_eq!(f("General", 0.1 + 0.2), "0.3");
        assert_eq!(f("General", 1.0 / 3.0), "0.3333333333");
        assert_eq!(f("General", 1e20), "1E+20");
        assert_eq!(f("General", -123456789012.0), "-1.23457E+11");
        assert_eq!(f("0", 2.5), "3");
        assert_eq!(f("0", -2.5), "-3");
        assert_eq!(f("0.00", 1.005), "1.01");
        assert_eq!(f("0.00", 0.5), "0.50");
        assert_eq!(f("#.00", 0.5), ".50");
        assert_eq!(f("#,##0", 1234567.0), "1,234,567");
        assert_eq!(f("#,##0", 0.0), "0");
        assert_eq!(f("#,##0.00", -1234.567), "-1,234.57");
        assert_eq!(f("#,##0.00", -0.001), "0.00");
        assert_eq!(f("0.0#", 1.5), "1.5");
        assert_eq!(f("0.0#", 1.25), "1.25");
        assert_eq!(f("000", 7.0), "007");
        assert_eq!(f("#,##0,", 1234567.0), "1,235");
        assert_eq!(f("0.0,,\"M\"", 1234567.0), "1.2M");
        assert_eq!(f("000-0000", 5551234.0), "555-1234");
        assert_eq!(f("0.0?", 1.5), "1.5 ");
        assert_eq!(f("#", 0.0), "");
    }

    #[test]
    fn percent_scientific_and_fractions() {
        assert_eq!(f("0%", 0.5), "50%");
        assert_eq!(f("0.00%", 0.12345), "12.35%");
        assert_eq!(f("0.00E+00", 12345.0), "1.23E+04");
        assert_eq!(f("0.00E+00", 0.00012), "1.20E-04");
        assert_eq!(f("0.00E+00", 0.0), "0.00E+00");
        assert_eq!(f("0.00E+00", 9.999), "1.00E+01");
        assert_eq!(f("##0.0E+0", 12345.0), "12.3E+3");
        assert_eq!(f("# ?/?", 1.5), "1 1/2");
        assert_eq!(f("# ?/?", 0.25), " 1/4");
        assert_eq!(f("# ??/??", std::f64::consts::PI), "3 14/99");
        assert_eq!(f("# ?/?", 2.0), "2");
        assert_eq!(f("?/8", 0.375), "3/8");
        assert_eq!(f("# ?/?", -1.5), "-1 1/2");
    }

    #[test]
    fn sections_colours_and_text() {
        let acc = NAMED[3].1;
        let s = format_number("#,##0;[Red](#,##0)", -1500.0);
        assert_eq!(s.text, "(1,500)");
        assert_eq!(s.color, Some(0xFF0000));
        assert_eq!(f("0;-0;\"zero\"", 0.0), "zero");
        assert_eq!(f("0;(0)", 0.0), "0");
        let a = format_number(acc, 1234.5);
        assert_eq!(a.text, " ฿1,234.50 ");
        assert_eq!(a.fill, Some(" ฿".len()));
        assert_eq!(format_number(acc, 0.0).text, " ฿-   ");
        assert_eq!(format_number(acc, -5.0).text, "-฿5.00 ");
        assert_eq!(f(&currency("฿", true), 1234.5), "฿1,234.50");
        assert_eq!(f("[$€-407] #,##0.00", 3.0), "€ 3.00");
        assert_eq!(f("[>=1000]#,##0,\"K\";0", 2500.0), "3K");
        assert_eq!(f("[>=1000]#,##0,\"K\";0", 25.0), "25");
        assert_eq!(format_value("@", &Value::Text("x".into())).text, "x");
        assert_eq!(format_value("0;0;0;\"[\"@\"]\"", &Value::Text("x".into())).text, "[x]");
        assert_eq!(format_value("0.00", &Value::Text("abc".into())).text, "abc");
        assert_eq!(format_value("0.00", &Value::Bool(true)).text, "TRUE");
    }

    #[test]
    fn dates_and_times() {
        let d = date_serial(2026, 12, 6).unwrap();
        assert_eq!(d, 46362.0);
        assert_eq!(date_serial(1900, 1, 1), Some(1.0));
        assert_eq!(date_serial(1900, 3, 1), Some(61.0));
        assert_eq!(date_serial(2026, 2, 30), None);
        assert_eq!(serial_date(46362), (2026, 12, 6));
        assert_eq!(serial_date(60), (1900, 2, 29));
        assert_eq!(f("d/m/yyyy", d), "6/12/2026");
        assert_eq!(f("dd/mm/yy", d), "06/12/26");
        assert_eq!(f("dddd, d mmmm yyyy", d), "Sunday, 6 December 2026");
        assert_eq!(f("ddd d mmm bbbb", d), "Sun 6 Dec 2569");
        assert_eq!(f("mmmmm", d), "D");
        let t = d + (14.0 * 3600.0 + 5.0 * 60.0 + 9.0) / 86400.0;
        assert_eq!(f("h:mm:ss", t), "14:05:09");
        assert_eq!(f("h:mm AM/PM", t), "2:05 PM");
        assert_eq!(f("hh:mm a/p", 0.25), "06:00 a");
        assert_eq!(f("d/m/yyyy h:mm", t), "6/12/2026 14:05");
        assert_eq!(f("[h]:mm", 1.5), "36:00");
        assert_eq!(f("mm:ss.00", 1.5 / 86400.0), "00:01.50");
        assert_eq!(f("yyyy-mm-dd", 0.999_999_9), "1900-01-01");
        assert_eq!(f("d/m/yyyy", -1.0), "########");
    }

    #[test]
    fn typed_dates() {
        let d = date_serial(2026, 12, 6).unwrap();
        assert_eq!(parse_date_time("2026-12-06"), Some((d, "yyyy-mm-dd")));
        assert_eq!(parse_date_time("6/12/2026"), Some((d, "d/m/yyyy")));
        assert_eq!(parse_date_time("14:30"), Some((14.5 / 24.0, "h:mm")));
        assert_eq!(parse_date_time("2:30 pm"), Some((14.5 / 24.0, "h:mm AM/PM")));
        assert_eq!(parse_date_time("6/12/2026 06:00:00"), Some((d + 0.25, "d/m/yyyy h:mm:ss")));
        assert_eq!(parse_date_time("31/4/2026"), None);
        assert_eq!(parse_date_time("1/2"), None);
        assert_eq!(parse_date_time("25:00"), None);
        assert_eq!(parse_date_time("hello"), None);
        assert_eq!(edit_date(d, "d mmm yyyy"), "6/12/2026");
        assert_eq!(edit_date(0.75, "h:mm"), "18:00:00");
        assert_eq!(edit_date(d + 0.5, "d/m/yyyy h:mm"), "6/12/2026 12:00:00");
    }

    #[test]
    fn kinds_and_decimals() {
        assert!(is_date("d/m/yyyy"));
        assert!(is_date("[h]:mm"));
        assert!(!is_date("0.00"));
        assert!(!is_date("\"day\" 0"));
        assert!(is_percent("0%"));
        assert!(is_text("@"));
        assert!(has_date_part("dd/mm"));
        assert!(!has_date_part("h:mm"));
        assert_eq!(name_of("0.00%"), "Percentage");
        assert_eq!(name_of("0.000"), "Number");
        assert_eq!(name_of("#,##0"), "Number");
        assert_eq!(name_of("0.0%"), "Percentage");
        assert_eq!(name_of("d mmm yyyy"), "Short Date");
        assert_eq!(name_of("[h]:mm"), "Time");
        assert_eq!(name_of("\"$\"#,##0"), "Currency");
        assert_eq!(name_of("\"zero\""), "Custom");
        assert_eq!(change_decimals("General", 1, Some(1234.5)), "0.00");
        assert_eq!(change_decimals("General", -1, Some(1.23456)), "0.0000");
        assert_eq!(change_decimals("General", 1, Some(7.0)), "0.0");
        assert_eq!(change_decimals("0", 1, None), "0.0");
        assert_eq!(change_decimals("0.0", -1, None), "0");
        assert_eq!(change_decimals("0", -1, None), "0");
        assert_eq!(change_decimals("#,##0.00", 1, None), "#,##0.000");
        assert_eq!(change_decimals("0%", 1, None), "0.0%");
        assert_eq!(change_decimals("\"฿\"#,##0.00", -1, None), "\"฿\"#,##0.0");
        assert_eq!(change_decimals("0.00E+00", 1, None), "0.000E+00");
        assert_eq!(change_decimals("#,##0;[Red]-#,##0", 1, None), "#,##0.0;[Red]-#,##0.0");
        assert_eq!(change_decimals("d/m/yyyy", 1, None), "d/m/yyyy");
    }
}
