//! Typing into cells, and undo/redo.

use crate::{Cell, Sheet, Value, Workbook};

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
/// "1,234.5" and "(100)" and "50%" are numbers, "true" is TRUE,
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
    match parse_number(t) {
        Some(n) => Input::Value(Value::Number(n)),
        None => Input::Value(Value::Text(text.to_string())),
    }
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
/// Bold and fill colour stay; `None` means the cell becomes empty.
pub fn cell_from_input(old: Option<&Cell>, text: &str) -> Option<Cell> {
    let mut cell = old.cloned().unwrap_or_else(|| Cell::new(Value::Text(String::new())));
    match parse_input(text) {
        Input::Empty => return cleared(old),
        Input::Value(v) => {
            cell.value = v;
            cell.formula = None;
        }
        Input::Formula(f) => {
            // Not calculated yet: an empty result until the formula engine (step 4).
            cell.value = Value::Text(String::new());
            cell.formula = Some(f);
        }
    }
    Some(cell)
}

/// The cell with its content removed, as the Delete key does: formatting stays.
pub fn cleared(old: Option<&Cell>) -> Option<Cell> {
    let old = old?;
    if !old.bold && old.fill.is_none() {
        return None;
    }
    let mut c = old.clone();
    c.value = Value::Text(String::new());
    c.formula = None;
    Some(c)
}

/// Text for the formula bar or the cell editor.
pub fn input_text(cell: &Cell) -> String {
    match (&cell.formula, &cell.value) {
        (Some(f), _) => f.clone(),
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
        (!changes.is_empty()).then_some(Edit { sheet, changes })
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
        self.redo.push(e);
        self.redo.last()
    }

    pub fn redo(&mut self, book: &mut Workbook) -> Option<&Edit> {
        let e = self.redo.pop()?;
        book.apply(&e, true);
        self.undo.push(e);
        self.undo.last()
    }
}

/// Cells as tab-separated text (one line per row), for copying to other apps.
pub fn to_tsv(sheet: &Sheet, c1: u32, r1: u32, c2: u32, r2: u32) -> String {
    let mut out = String::new();
    for r in r1..=r2 {
        let line: Vec<String> = (c1..=c2)
            .map(|c| match sheet.get(r, c) {
                // A formula not calculated yet copies as the formula.
                Some(cell) if cell.formula.is_some() && cell.value == Value::Text(String::new()) => {
                    cell.formula.clone().unwrap_or_default()
                }
                Some(cell) => cell.value.raw(),
                None => String::new(),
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
        old.bold = true;
        let c = cell_from_input(Some(&old), "12").unwrap();
        assert_eq!(c.value, Value::Number(12.0));
        assert!(c.bold);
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
        assert_eq!(tsv, "Item\tJan\nRent\t8000\n");
        assert_eq!(from_tsv(&tsv), vec![vec!["Item", "Jan"], vec!["Rent", "8000"]]);
        assert_eq!(from_tsv("a\r\nb\r\n"), vec![vec!["a"], vec!["b"]]);
        assert!(from_tsv("").is_empty());
    }
}
