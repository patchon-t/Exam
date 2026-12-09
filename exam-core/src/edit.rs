//! Typing into cells, and undo/redo.

use crate::{numfmt, Cell, Sheet, Style, Value, Workbook};

/// What text typed into a cell means.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// Nothing typed: the cell is cleared.
    Empty,
    Value(Value),
    /// A formula, including the leading "=".
    Formula(String),
}

/// Read text as typed into a cell, the way Excel does:
/// "1,234.5", "(100)", "50%" and "฿1,200" are numbers, "6/12/2026",
/// "2026-12-06" and "14:30" are dates and times (day first), "true" is TRUE,
/// "=..." is a formula, and a leading apostrophe keeps the rest as text ("'007").
pub fn parse_input(text: &str) -> Input {
    if text.is_empty() {
        return Input::Empty;
    }
    if let Some(rest) = text.strip_prefix('\'') {
        return Input::Value(Value::Text(rest.to_string()));
    }
    let t = text.trim();
    if t.len() > 1 && t.starts_with('=') {
        return Input::Formula(t.to_string());
    }
    if t.eq_ignore_ascii_case("TRUE") {
        return Input::Value(Value::Bool(true));
    }
    if t.eq_ignore_ascii_case("FALSE") {
        return Input::Value(Value::Bool(false));
    }
    if let Some(n) = parse_number(t) {
        return Input::Value(Value::Number(n));
    }
    if let Some((n, _)) = parse_money(t) {
        return Input::Value(Value::Number(n));
    }
    if let Some((n, _)) = numfmt::parse_date_time(t) {
        return Input::Value(Value::Number(n));
    }
    Input::Value(Value::Text(text.to_string()))
}

/// Currency symbols read in front of a number.
const CURRENCIES: [&str; 5] = ["฿", "$", "€", "£", "¥"];

/// An amount with a currency symbol: "฿1,200.50", "-$5", "$-5".
/// Returns the number and the symbol.
fn parse_money(t: &str) -> Option<(f64, &'static str)> {
    let (neg, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r.trim_start()),
        None => (false, t),
    };
    let sym = CURRENCIES.iter().find(|s| rest.starts_with(**s))?;
    let n = parse_number(rest[sym.len()..].trim_start())?;
    if neg && n < 0.0 {
        return None;
    }
    Some((if neg { -n } else { n }, sym))
}

/// The number format Excel gives a cell for what was typed: "50%" → "0%",
/// "1,200" → "#,##0", "฿5.50" → currency, "6/12/2026" → "d/m/yyyy".
pub fn typed_format(text: &str) -> Option<String> {
    let t = text.trim();
    let decimals = t.contains('.');
    if parse_number(t).is_some() {
        return if t.ends_with('%') {
            Some(if decimals { "0.00%" } else { "0%" }.into())
        } else if t.contains(',') {
            Some(if decimals { "#,##0.00" } else { "#,##0" }.into())
        } else if t.contains(['e', 'E']) {
            Some("0.00E+00".into())
        } else {
            None
        };
    }
    if let Some((_, sym)) = parse_money(t) {
        return Some(numfmt::currency(sym, decimals));
    }
    numfmt::parse_date_time(t).map(|(_, f)| f.to_string())
}

/// A number as typed: optional sign or brackets for negative, thousands
/// separators in groups of three, decimals, exponent, and a trailing percent.
pub fn parse_number(t: &str) -> Option<f64> {
    let (t, negative_brackets) = match t.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        Some(inner) => (inner.trim(), true),
        None => (t, false),
    };
    let (t, percent) = match t.strip_suffix('%') {
        Some(s) => (s.trim_end(), true),
        None => (t, false),
    };
    let (sign, body) = match t.as_bytes().first()? {
        b'-' => (-1.0, &t[1..]),
        b'+' => (1.0, &t[1..]),
        _ => (1.0, t),
    };
    if negative_brackets && sign < 0.0 {
        return None;
    }
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(i) => (&body[..i], Some(&body[i + 1..])),
        None => (body, None),
    };
    let (whole, frac) = match mantissa.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (mantissa, None),
    };
    if whole.is_empty() && frac.is_none_or(str::is_empty) {
        return None;
    }
    // Thousands separators: "1,234,567" is fine, "1,23" is not a number.
    if whole.contains(',') {
        let groups: Vec<&str> = whole.split(',').collect();
        let first_ok = (1..=3).contains(&groups[0].len());
        if !first_ok || groups[1..].iter().any(|g| g.len() != 3) {
            return None;
        }
    }
    let whole: String = whole.chars().filter(|&c| c != ',').collect();
    if !whole.chars().all(|c| c.is_ascii_digit()) || !frac.unwrap_or("").chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut s = format!("{}.{}", if whole.is_empty() { "0" } else { &whole }, frac.unwrap_or("0"));
    if let Some(e) = exponent {
        let digits = e.strip_prefix(['+', '-']).unwrap_or(e);
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        s.push('e');
        s.push_str(e);
    }
    let mut n: f64 = s.parse().ok()?;
    if !n.is_finite() {
        return None;
    }
    n *= sign;
    if negative_brackets {
        n = -n;
    }
    if percent {
        n /= 100.0;
    }
    Some(n)
}

/// The cell after typing `text` into `old` (which may be empty).
/// Formatting stays; `None` means the cell becomes empty. A cell in General
/// format gets the format of what was typed ("50%" shows as a percentage).
pub fn cell_from_input(old: Option<&Cell>, text: &str) -> Option<Cell> {
    let mut cell = old.cloned().unwrap_or_else(|| Cell::new(Value::Text(String::new())));
    if text.is_empty() {
        return cleared(old);
    }
    // A cell formatted as Text keeps what was typed as it is.
    if numfmt::is_text(cell.style.format_code()) {
        cell.value = Value::Text(text.to_string());
        cell.formula = None;
        return Some(cell);
    }
    match parse_input(text) {
        Input::Empty => return cleared(old),
        Input::Value(v) => {
            if matches!(v, Value::Number(_)) && cell.style.format.is_none() {
                cell.style.format = typed_format(text);
            }
            cell.value = v;
            cell.formula = None;
        }
        Input::Formula(f) => {
            // Closing brackets and quotes are added, as Excel does. The result
            // is filled in by `Workbook::recalc`; #NAME? stays if Exam cannot
            // calculate the formula.
            cell.value = Value::Error("#NAME?".into());
            cell.formula = Some(crate::formula::complete(&f));
        }
    }
    Some(cell)
}

/// The cell with its content removed, as the Delete key does: formatting stays.
pub fn cleared(old: Option<&Cell>) -> Option<Cell> {
    let old = old?;
    if old.style == Style::default() {
        return None;
    }
    let mut c = old.clone();
    c.value = Value::Text(String::new());
    c.formula = None;
    Some(c)
}

/// Text for the formula bar or the cell editor.
pub fn input_text(cell: &Cell) -> String {
    let code = cell.style.format_code();
    match (&cell.formula, &cell.value) {
        (Some(f), _) => f.clone(),
        (None, Value::Text(t)) if numfmt::is_text(code) => t.clone(),
        (None, Value::Number(n)) if numfmt::is_date(code) && *n >= 0.0 => numfmt::edit_date(*n, code),
        (None, Value::Number(n)) if numfmt::is_percent(code) => format!("{}%", crate::plain_number(n * 100.0)),
        // Text that would be read as something else gets its apostrophe back.
        (None, Value::Text(t)) if !matches!(parse_input(t), Input::Value(Value::Text(_))) => format!("'{t}"),
        (None, v) => v.raw(),
    }
}

/// One cell before and after a change.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub row: u32,
    pub col: u32,
    pub before: Option<Cell>,
    pub after: Option<Cell>,
}

/// Everything one action changed (one undo step).
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub sheet: usize,
    pub changes: Vec<Change>,
}

impl Edit {
    /// The rows and columns it touched: (first column, first row, last column, last row).
    pub fn bounds(&self) -> Option<(u32, u32, u32, u32)> {
        let mut it = self.changes.iter();
        let first = it.next()?;
        let mut b = (first.col, first.row, first.col, first.row);
        for c in it {
            b = (b.0.min(c.col), b.1.min(c.row), b.2.max(c.col), b.3.max(c.row));
        }
        Some(b)
    }
}

fn put(sheet: &mut Sheet, row: u32, col: u32, cell: &Option<Cell>) {
    match cell {
        Some(c) => sheet.set(row, col, c.clone()),
        None => {
            sheet.cells.remove(&(row, col));
        }
    }
}

impl Workbook {
    /// Set cells on a sheet; returns the edit for undo, or `None` if nothing changed.
    pub fn set_cells(&mut self, sheet: usize, cells: Vec<(u32, u32, Option<Cell>)>) -> Option<Edit> {
        let s = self.sheets.get_mut(sheet)?;
        let mut changes = Vec::new();
        for (row, col, after) in cells {
            let before = s.get(row, col).cloned();
            if before != after {
                put(s, row, col, &after);
                changes.push(Change { row, col, before, after });
            }
        }
        if changes.is_empty() {
            return None;
        }
        self.recalc();
        Some(Edit { sheet, changes })
    }

    fn apply(&mut self, edit: &Edit, forward: bool) {
        let Some(s) = self.sheets.get_mut(edit.sheet) else { return };
        let changes: Box<dyn Iterator<Item = &Change>> = if forward {
            Box::new(edit.changes.iter())
        } else {
            Box::new(edit.changes.iter().rev())
        };
        for c in changes {
            put(s, c.row, c.col, if forward { &c.after } else { &c.before });
        }
    }
}

/// Undo and redo.
#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl History {
    const LIMIT: usize = 500;

    pub fn push(&mut self, edit: Edit) {
        self.undo.push(edit);
        if self.undo.len() > Self::LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Undo the last edit; returns it so the caller can show where it was.
    pub fn undo(&mut self, book: &mut Workbook) -> Option<&Edit> {
        let e = self.undo.pop()?;
        book.apply(&e, false);
        book.recalc();
        self.redo.push(e);
        self.redo.last()
    }

    pub fn redo(&mut self, book: &mut Workbook) -> Option<&Edit> {
        let e = self.redo.pop()?;
        book.apply(&e, true);
        book.recalc();
        self.undo.push(e);
        self.undo.last()
    }
}

/// Cells as tab-separated text (one line per row), for copying to other apps.
/// Formatted numbers are copied as shown ("฿1,200.50", "6/12/2026"), as Excel does.
pub fn to_tsv(sheet: &Sheet, c1: u32, r1: u32, c2: u32, r2: u32) -> String {
    let mut out = String::new();
    for r in r1..=r2 {
        let line: Vec<String> = (c1..=c2)
            .map(|c| {
                sheet
                    .get(r, c)
                    .map(|cell| match (&cell.value, &cell.style.format) {
                        (Value::Number(_), Some(_)) => cell.display().text.trim().to_string(),
                        (v, _) => v.raw(),
                    })
                    .unwrap_or_default()
            })
            .collect();
        out.push_str(&line.join("\t"));
        out.push('\n');
    }
    out
}

/// Split pasted text into rows of cells (tabs between cells, one line per row).
pub fn from_tsv(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    if text.is_empty() {
        return Vec::new();
    }
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).split('\t').map(str::to_string).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn num(t: &str) -> Option<f64> {
        match parse_input(t) {
            Input::Value(Value::Number(n)) => Some(n),
            _ => None,
        }
    }

    #[test]
    fn typed_numbers() {
        assert_eq!(num("42"), Some(42.0));
        assert_eq!(num(" -3.5 "), Some(-3.5));
        assert_eq!(num("1,234,567.25"), Some(1234567.25));
        assert_eq!(num("50%"), Some(0.5));
        assert_eq!(num("(100)"), Some(-100.0));
        assert_eq!(num("1e3"), Some(1000.0));
        assert_eq!(num(".5"), Some(0.5));
        assert_eq!(num("+7"), Some(7.0));
        for text in ["1,23", "12a", "-", ".", "1e", "1.2.3", "(-5)", "--1", "1 000", "inf", "NaN"] {
            assert_eq!(num(text), None, "{text}");
        }
    }

    #[test]
    fn typed_other_things() {
        assert_eq!(parse_input(""), Input::Empty);
        assert_eq!(parse_input("true"), Input::Value(Value::Bool(true)));
        assert_eq!(parse_input("False"), Input::Value(Value::Bool(false)));
        assert_eq!(parse_input("=SUM(A1:A3)"), Input::Formula("=SUM(A1:A3)".into()));
        assert_eq!(parse_input("="), Input::Value(Value::Text("=".into())));
        assert_eq!(parse_input("'007"), Input::Value(Value::Text("007".into())));
        assert_eq!(parse_input("สวัสดี"), Input::Value(Value::Text("สวัสดี".into())));
        assert_eq!(parse_input("  "), Input::Value(Value::Text("  ".into())));
    }

    #[test]
    fn typing_keeps_formatting() {
        let mut old = Cell::new(Value::Text("Item".into()));
        old.style.bold = true;
        let c = cell_from_input(Some(&old), "12").unwrap();
        assert_eq!(c.value, Value::Number(12.0));
        assert!(c.style.bold);
        // Clearing a bold cell keeps it bold but empty; a plain cell goes away.
        assert_eq!(cell_from_input(Some(&old), "").unwrap().value, Value::Text(String::new()));
        assert_eq!(cell_from_input(Some(&Cell::new(Value::Number(1.0))), ""), None);
        let f = cell_from_input(None, "=A1*2").unwrap();
        assert_eq!(f.formula.as_deref(), Some("=A1*2"));
    }

    #[test]
    fn editor_text_round_trips() {
        for typed in ["12", "hello", "'007", "'TRUE", "TRUE", "=A1", "0.1", "-2.5", "1e20"] {
            let cell = cell_from_input(None, typed).unwrap();
            let again = cell_from_input(None, &input_text(&cell)).unwrap();
            assert_eq!(cell, again, "{typed}");
        }
        let sum = cell_from_input(None, &format!("{}", 0.1 + 0.2)).unwrap();
        assert_eq!(input_text(&sum), "0.3");
        // Formatted numbers: typing the formula bar text again changes nothing.
        for typed in [
            "50%",
            "12.5%",
            "6/12/2026",
            "2026-12-06 14:30",
            "14:30",
            "฿1,200.50",
            "1,234",
            "-$5",
        ] {
            let cell = cell_from_input(None, typed).unwrap();
            let again = cell_from_input(Some(&cell), &input_text(&cell)).unwrap();
            assert_eq!(cell, again, "{typed}");
        }
    }

    #[test]
    fn typing_sets_number_formats() {
        let fmt = |t: &str| cell_from_input(None, t).unwrap().style.format;
        assert_eq!(fmt("50%").as_deref(), Some("0%"));
        assert_eq!(fmt("12.5%").as_deref(), Some("0.00%"));
        assert_eq!(fmt("1,200").as_deref(), Some("#,##0"));
        assert_eq!(fmt("฿1,200.50").as_deref(), Some("\"฿\"#,##0.00"));
        assert_eq!(fmt("6/12/2026").as_deref(), Some("d/m/yyyy"));
        assert_eq!(fmt("1200"), None);
        assert_eq!(fmt("hello"), None);
        let money = cell_from_input(None, "-฿5").unwrap();
        assert_eq!(money.value, Value::Number(-5.0));
        assert_eq!(money.display().text, "-฿5");
        let date = cell_from_input(None, "6/12/2026").unwrap();
        assert_eq!(date.display().text, "6/12/2026");
        assert_eq!(input_text(&date), "6/12/2026");
        // A percentage cell keeps its format when a plain number is typed.
        let pct = cell_from_input(Some(&cell_from_input(None, "50%").unwrap()), "0.25").unwrap();
        assert_eq!(pct.display().text, "25%");
        // Text format keeps everything as typed.
        let mut text = Cell::new(Value::Text(String::new()));
        text.style.format = Some("@".into());
        let t = cell_from_input(Some(&text), "007").unwrap();
        assert_eq!(t.value, Value::Text("007".into()));
        assert_eq!(input_text(&t), "007");
    }

    #[test]
    fn undo_and_redo() {
        let mut book = Workbook::sample();
        let mut h = History::default();
        let before = book.clone();
        let e = book
            .set_cells(
                0,
                vec![
                    (1, 1, cell_from_input(book.sheets[0].get(1, 1), "9")),
                    (9, 9, cell_from_input(None, "x")),
                ],
            )
            .unwrap();
        assert_eq!(e.bounds(), Some((1, 1, 9, 9)));
        h.push(e);
        let after = book.clone();
        assert_ne!(before, after);
        assert!(h.undo(&mut book).is_some());
        assert_eq!(book, before);
        assert!(h.undo(&mut book).is_none());
        assert!(h.redo(&mut book).is_some());
        assert_eq!(book, after);
        // Setting a cell to what it already holds is not an edit.
        let same = book.sheets[0].get(1, 1).cloned();
        assert!(book.set_cells(0, vec![(1, 1, same)]).is_none());
    }

    #[test]
    fn copy_and_paste_text() {
        let book = Workbook::sample();
        let tsv = to_tsv(&book.sheets[0], 0, 0, 1, 1);
        assert_eq!(tsv, "Item\tJan\nRent\t8,000\n");
        assert_eq!(from_tsv(&tsv), vec![vec!["Item", "Jan"], vec!["Rent", "8,000"]]);
        assert_eq!(from_tsv("a\r\nb\r\n"), vec![vec!["a"], vec!["b"]]);
        assert!(from_tsv("").is_empty());
    }
}

/// The sheet as CSV text (RFC 4180): numbers as they are shown, so 1,234.50
/// stays as the reader sees it. Empty rows and columns after the last cell
/// are left out.
pub fn to_csv(sheet: &Sheet) -> String {
    let (mut rows, mut cols) = (0u32, 0u32);
    for (&(r, c), cell) in &sheet.cells {
        if cell.has_content() {
            rows = rows.max(r + 1);
            cols = cols.max(c + 1);
        }
    }
    let mut out = String::new();
    for r in 0..rows {
        let line: Vec<String> = (0..cols)
            .map(|c| {
                let text = sheet
                    .get(r, c)
                    .filter(|cell| cell.has_content())
                    .map(|cell| match &cell.value {
                        Value::Number(_) | Value::Bool(_) => cell.display().text.trim().to_string(),
                        v => v.display(),
                    })
                    .unwrap_or_default();
                if text.contains([',', '"', '\n', '\r']) {
                    format!("\"{}\"", text.replace('"', "\"\""))
                } else {
                    text
                }
            })
            .collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod csv_tests {
    use super::*;

    #[test]
    fn csv_quotes_and_formats() {
        let mut s = Sheet::new("S");
        s.set(0, 0, Cell::new(Value::Text("a,b".into())));
        s.set(0, 1, Cell::new(Value::Text("say \"hi\"".into())));
        let mut n = Cell::new(Value::Number(1234.5));
        n.style.format = Some("#,##0.00".into());
        s.set(1, 1, n);
        assert_eq!(to_csv(&s), "\"a,b\",\"say \"\"hi\"\"\"\r\n,\"1,234.50\"\r\n");
    }
}
