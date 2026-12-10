//! Spreadsheet engine for Exam (Door for Penguin project).
//!
//! Holds the workbook (sheets and cells), reads and writes files (.xlsx is the
//! default format), reads typed input and keeps undo history (`edit`),
//! calculates formulas (`formula`, and `Workbook::recalc`), and turns cell
//! positions into names.

mod calc;
pub mod edit;
pub mod file;
pub mod formula;
mod layout;
pub mod numfmt;
pub mod templates;
mod workbook;

pub use file::{FileError, FileKind};
pub use workbook::{
    Borders, Cell, HAlign, Line, LineKind, Sheet, Style, Underline, VAlign, Value, Workbook, DEFAULT_COL_WIDTH, DEFAULT_FONT_SIZE,
    DEFAULT_ROW_HEIGHT,
};

/// Column name for a 0-based column index: 0 → "A", 25 → "Z", 26 → "AA".
pub fn column_name(index: usize) -> String {
    let mut n = index + 1;
    let mut out = Vec::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        out.push(b'A' + rem as u8);
        n = (n - 1) / 26;
    }
    out.reverse();
    String::from_utf8(out).expect("ASCII")
}

/// Cell name for 0-based column and row: (1, 4) → "B5".
pub fn cell_name(col: usize, row: usize) -> String {
    format!("{}{}", column_name(col), row + 1)
}

/// Range name, or a single cell name when both corners are the same cell.
pub fn range_name(a: (usize, usize), b: (usize, usize)) -> String {
    let (c1, c2) = (a.0.min(b.0), a.0.max(b.0));
    let (r1, r2) = (a.1.min(b.1), a.1.max(b.1));
    // Whole columns ("D:D") and whole rows ("2:2"), as Excel names them.
    const LAST_COL: usize = 16_383;
    const LAST_ROW: usize = 1_048_575;
    if r1 == 0 && r2 == LAST_ROW && !(c1 == 0 && c2 == LAST_COL) {
        format!("{}:{}", column_name(c1), column_name(c2))
    } else if c1 == 0 && c2 == LAST_COL {
        format!("{}:{}", r1 + 1, r2 + 1)
    } else if c1 == c2 && r1 == r2 {
        cell_name(c1, r1)
    } else {
        format!("{}:{}", cell_name(c1, r1), cell_name(c2, r2))
    }
}

/// Parse a cell name such as "b5" or "AA10" into 0-based (column, row).
pub fn parse_cell_name(text: &str) -> Option<(usize, usize)> {
    let text = text.trim();
    let split = text.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = text.split_at(split);
    if letters.is_empty() || !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let row: usize = digits.parse().ok()?;
    if row == 0 {
        return None;
    }
    let mut col = 0usize;
    for c in letters.chars() {
        col = col
            .checked_mul(26)?
            .checked_add((c.to_ascii_uppercase() as u8 - b'A' + 1) as usize)?;
    }
    Some((col - 1, row - 1))
}

/// The digits of `value` rounded to `significant` digits, without separators
/// or trailing zeros: (0.1 + 0.2, 15) → "0.3". Very large or tiny numbers use
/// an exponent ("1e20").
pub(crate) fn rounded_digits(value: f64, significant: i32) -> String {
    if value == 0.0 || !value.is_finite() {
        return if value.is_nan() {
            "NaN".into()
        } else if value == 0.0 {
            "0".into()
        } else {
            value.to_string()
        };
    }
    let mag = value.abs().log10().floor() as i32;
    if !(-9..15).contains(&mag) {
        return format!("{value:e}");
    }
    let decimals = (significant - 1 - mag).clamp(0, 20) as usize;
    let s = format!("{value:.decimals$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        &s
    };
    if s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

/// A number as typed in the formula bar: up to 15 significant digits, as Excel
/// keeps them. 0.1 + 0.2 → "0.3", 1234.5 → "1234.5".
pub fn plain_number(value: f64) -> String {
    rounded_digits(value, 15)
}

/// A number as shown in a cell: thousands separators and up to 10 significant
/// digits. 13700.0 → "13,700", 1234.5 → "1,234.5", 1/3 → "0.3333333333".
pub fn format_number(value: f64) -> String {
    let digits = rounded_digits(value, 10);
    if digits.contains('e') || digits.contains("inf") || digits == "NaN" {
        return digits;
    }
    let (sign, rest) = match digits.strip_prefix('-') {
        Some(r) => ("-", r),
        None => ("", digits.as_str()),
    };
    let (whole, frac) = match rest.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (rest, None),
    };
    let mut out = String::from(sign);
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(f);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_names() {
        assert_eq!(column_name(0), "A");
        assert_eq!(column_name(25), "Z");
        assert_eq!(column_name(26), "AA");
        assert_eq!(column_name(51), "AZ");
        assert_eq!(column_name(52), "BA");
        assert_eq!(column_name(701), "ZZ");
        assert_eq!(column_name(702), "AAA");
    }

    #[test]
    fn cell_and_range_names() {
        assert_eq!(cell_name(1, 4), "B5");
        assert_eq!(range_name((3, 9), (1, 1)), "B2:D10");
        assert_eq!(range_name((2, 2), (2, 2)), "C3");
    }

    #[test]
    fn parse_names() {
        assert_eq!(parse_cell_name("B5"), Some((1, 4)));
        assert_eq!(parse_cell_name(" aa10 "), Some((26, 9)));
        assert_eq!(parse_cell_name("A0"), None);
        assert_eq!(parse_cell_name("5B"), None);
        assert_eq!(parse_cell_name("B"), None);
        for i in [0, 25, 26, 701, 702, 16383] {
            assert_eq!(parse_cell_name(&cell_name(i, 0)), Some((i, 0)));
        }
    }

    #[test]
    fn numbers() {
        assert_eq!(format_number(13700.0), "13,700");
        assert_eq!(format_number(1234.5), "1,234.5");
        assert_eq!(format_number(999.0), "999");
        assert_eq!(format_number(-1000000.25), "-1,000,000.25");
        assert_eq!(format_number(0.0), "0");
        assert_eq!(format_number(0.005), "0.005");
        assert_eq!(format_number(1.0 / 3.0), "0.3333333333");
        assert_eq!(format_number(0.1 + 0.2), "0.3");
        assert_eq!(format_number(-0.0000001), "-0.0000001");
        assert_eq!(format_number(1e20), "1e20");
        assert_eq!(plain_number(0.1 + 0.2), "0.3");
        assert_eq!(plain_number(13700.0), "13700");
        assert_eq!(plain_number(-1.25), "-1.25");
    }
}
