//! Spreadsheet engine for Exam (Door for Penguin project).
//!
//! Holds the workbook (sheets and cells), reads and writes files (.xlsx is the
//! default format), and turns cell positions into names. The formula engine
//! arrives in a later step; formulas are kept as text with their last result.

pub mod file;
mod workbook;

pub use file::{FileError, FileKind};
pub use workbook::{Cell, Sheet, Value, Workbook};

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
    if c1 == c2 && r1 == r2 {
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

/// Show a number with thousands separators and at most two decimals:
/// 13700.0 → "13,700", 1234.5 → "1,234.5".
pub fn format_number(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    let negative = rounded < 0.0;
    let abs = rounded.abs();
    let whole = abs.trunc() as u64;
    let frac = ((abs - abs.trunc()) * 100.0).round() as u64;
    let digits = whole.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if frac > 0 {
        let f = format!("{frac:02}");
        out.push('.');
        out.push_str(f.trim_end_matches('0'));
    }
    if negative {
        out.insert(0, '-');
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
    }
}
