//! Recalculating every formula in a workbook.

use crate::{
    formula::{self, Cells, Expr, CIRCULAR, MAX_COLS, MAX_ROWS, V},
    Value, Workbook,
};
use std::collections::{HashMap, HashSet};

/// How deep a chain of formulas that refer to each other may go.
const MAX_DEPTH: usize = 100_000;

struct Calc<'a> {
    book: &'a Workbook,
    done: HashMap<(usize, u32, u32), V>,
    visiting: HashSet<(usize, u32, u32)>,
}

fn from_value(v: &Value) -> V {
    match v {
        Value::Text(t) if t.is_empty() => V::Empty,
        Value::Text(t) => V::Text(t.clone()),
        Value::Number(n) => V::Num(*n),
        Value::Bool(b) => V::Bool(*b),
        Value::Error(e) => V::Err(e.clone()),
    }
}

fn to_value(v: V) -> Value {
    match v {
        V::Num(n) => Value::Number(n),
        V::Text(t) => Value::Text(t),
        V::Bool(b) => Value::Bool(b),
        V::Err(e) => Value::Error(e),
        V::Empty => Value::Number(0.0),
        V::Unsupported | V::Range { .. } => Value::Error("#VALUE!".into()),
    }
}

impl Calc<'_> {
    fn formula_value(&mut self, sheet: usize, row: u32, col: u32) -> V {
        let key = (sheet, row, col);
        if let Some(v) = self.done.get(&key) {
            return v.clone();
        }
        let book = self.book;
        let Some(cell) = book.sheets.get(sheet).and_then(|s| s.get(row, col)) else {
            return V::Empty;
        };
        let Some(text) = &cell.formula else {
            return from_value(&cell.value);
        };
        if self.visiting.contains(&key) || self.visiting.len() > MAX_DEPTH {
            return V::Err(CIRCULAR.into());
        }
        self.visiting.insert(key);
        let result = match formula::parse(text) {
            Ok(e) => self.eval_cell(&e, sheet),
            Err(_) => V::Unsupported,
        };
        self.visiting.remove(&key);
        let v = match result {
            // Something Exam cannot calculate yet: keep the result saved with
            // the file (a formula typed in Exam has #NAME? there).
            V::Unsupported => from_value(&cell.value),
            V::Empty => V::Num(0.0),
            other => other,
        };
        self.done.insert(key, v.clone());
        v
    }

    fn eval_cell(&mut self, e: &Expr, sheet: usize) -> V {
        match formula::eval(e, sheet, self) {
            V::Range { sheet, c1, r1, c2, r2 } if c1 == c2 && r1 == r2 => self.value(sheet, c1, r1),
            V::Range { .. } => V::Err("#VALUE!".into()),
            v => v,
        }
    }
}

impl Cells for Calc<'_> {
    fn sheet_index(&self, name: Option<&str>, home: usize) -> Option<usize> {
        match name {
            None => Some(home),
            Some(n) => self.book.sheets.iter().position(|s| s.name.eq_ignore_ascii_case(n)),
        }
    }

    fn value(&mut self, sheet: usize, col: usize, row: usize) -> V {
        if col >= MAX_COLS || row >= MAX_ROWS {
            return V::Err("#REF!".into());
        }
        let book = self.book;
        match book.sheets.get(sheet).and_then(|s| s.get(row as u32, col as u32)) {
            None => V::Empty,
            Some(c) if c.formula.is_some() => self.formula_value(sheet, row as u32, col as u32),
            Some(c) => from_value(&c.value),
        }
    }

    fn range_values(&mut self, sheet: usize, c1: usize, r1: usize, c2: usize, r2: usize) -> Vec<V> {
        let book = self.book;
        let Some(s) = book.sheets.get(sheet) else { return Vec::new() };
        let (c1, c2) = (c1 as u32, c2 as u32);
        s.cells
            .range((r1 as u32, 0)..=(r2 as u32, u32::MAX))
            .filter(|((_, c), _)| *c >= c1 && *c <= c2)
            .map(|(&(r, c), _)| (r, c))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|(r, c)| self.value(sheet, c as usize, r as usize))
            .collect()
    }
}

impl Workbook {
    /// Calculate every formula again.
    pub fn recalc(&mut self) {
        let results = {
            let book = &*self;
            // Long chains of formulas recurse deeply: give them room.
            std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(1 << 30)
                    .spawn_scoped(scope, move || {
                        let mut calc = Calc {
                            book,
                            done: HashMap::new(),
                            visiting: HashSet::new(),
                        };
                        let mut out = Vec::new();
                        for (si, sheet) in book.sheets.iter().enumerate() {
                            // Row by row, so a column of running totals stays shallow.
                            for (&(r, c), cell) in &sheet.cells {
                                if cell.formula.is_some() {
                                    out.push((si, r, c, to_value(calc.formula_value(si, r, c))));
                                }
                            }
                        }
                        out
                    })
                    .expect("start the calculation")
                    .join()
                    .expect("calculation finished")
            })
        };
        for (s, r, c, v) in results {
            if let Some(cell) = self.sheets[s].cells.get_mut(&(r, c)) {
                cell.value = v;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{edit::cell_from_input, Sheet, Value, Workbook};

    fn book(cells: &[(u32, u32, &str)]) -> Workbook {
        let mut s = Sheet::new("Sheet1");
        for (r, c, t) in cells {
            s.set(*r, *c, cell_from_input(None, t).unwrap());
        }
        let mut b = Workbook {
            sheets: vec![s, Sheet::new("Two")],
        };
        b.recalc();
        b
    }

    fn v(b: &Workbook, r: u32, c: u32) -> Value {
        b.sheets[0].get(r, c).unwrap().value.clone()
    }

    #[test]
    fn formulas_follow_their_cells() {
        let mut b = book(&[
            (0, 0, "2"),
            (1, 0, "3"),
            (2, 0, "=A1*A2"),
            (3, 0, "=A3+1"),
            (0, 1, "=A4&\" apples\""),
        ]);
        assert_eq!(v(&b, 2, 0), Value::Number(6.0));
        assert_eq!(v(&b, 3, 0), Value::Number(7.0));
        assert_eq!(v(&b, 0, 1), Value::Text("7 apples".into()));
        // Change A1: everything that depends on it follows.
        let e = b.set_cells(0, vec![(0, 0, cell_from_input(None, "10"))]);
        assert!(e.is_some());
        assert_eq!(v(&b, 3, 0), Value::Number(31.0));
    }

    #[test]
    fn circular_references_are_caught() {
        let b = book(&[(0, 0, "=B1"), (0, 1, "=A1+1"), (1, 0, "=A2")]);
        assert_eq!(v(&b, 0, 0), Value::Error("#CIRC!".into()));
        assert_eq!(v(&b, 1, 0), Value::Error("#CIRC!".into()));
    }

    #[test]
    fn unknown_functions_keep_the_saved_result() {
        let mut s = Sheet::new("Sheet1");
        let mut from_file = cell_from_input(None, "=VLOOKUP(1,B1:C3,2)").unwrap();
        from_file.value = Value::Number(42.0); // as saved by Excel
        s.set(0, 0, from_file);
        s.set(1, 0, cell_from_input(None, "=A1*2").unwrap());
        s.set(2, 0, cell_from_input(None, "=NOSUCH(1)").unwrap()); // typed in Exam
        let mut b = Workbook { sheets: vec![s] };
        b.recalc();
        assert_eq!(v(&b, 0, 0), Value::Number(42.0));
        assert_eq!(v(&b, 1, 0), Value::Number(84.0));
        assert_eq!(v(&b, 2, 0), Value::Error("#NAME?".into()));
    }

    #[test]
    fn other_sheets_and_empty_results() {
        let mut b = book(&[(0, 0, "=Two!A1+1"), (1, 0, "=Z9"), (2, 0, "=Gone!A1")]);
        assert_eq!(v(&b, 0, 0), Value::Number(1.0));
        assert_eq!(v(&b, 1, 0), Value::Number(0.0));
        assert_eq!(v(&b, 2, 0), Value::Error("#REF!".into()));
        b.set_cells(1, vec![(0, 0, cell_from_input(None, "41"))]);
        assert_eq!(v(&b, 0, 0), Value::Number(42.0));
    }

    #[test]
    fn long_chains_do_not_overflow() {
        // A1 = 1, A2 = A1+1, … in reverse order so each needs the one below it.
        let mut s = Sheet::new("Sheet1");
        let n = 20_000;
        s.set(n, 0, cell_from_input(None, "1").unwrap());
        for r in 0..n {
            s.set(r, 0, cell_from_input(None, &format!("=A{}+1", r + 2)).unwrap());
        }
        let mut b = Workbook { sheets: vec![s] };
        b.recalc();
        assert_eq!(v(&b, 0, 0), Value::Number(n as f64 + 1.0));
    }

    #[test]
    fn sample_totals_are_right() {
        let mut b = Workbook::sample();
        let before = b.clone();
        b.recalc();
        assert_eq!(b, before);
    }
}
