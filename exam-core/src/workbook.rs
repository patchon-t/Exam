//! Workbook, sheets and cells.

use std::collections::BTreeMap;

/// The value shown in a cell. For a formula cell this is its last result.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number(f64),
    Bool(bool),
    /// An error result such as #DIV/0!.
    Error(String),
}

impl Value {
    /// Text as shown in the grid.
    pub fn display(&self) -> String {
        match self {
            Value::Text(t) => t.clone(),
            Value::Number(n) => crate::format_number(*n),
            Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
            Value::Error(e) => e.clone(),
        }
    }

    /// Text as typed in the formula bar.
    pub fn raw(&self) -> String {
        match self {
            Value::Number(n) => crate::plain_number(*n),
            other => other.display(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub value: Value,
    /// Formula including the leading "=", for example "=SUM(B2:B4)".
    pub formula: Option<String>,
    pub bold: bool,
    /// Background colour as 0xRRGGBB.
    pub fill: Option<u32>,
}

impl Cell {
    pub fn new(value: Value) -> Cell {
        Cell {
            value,
            formula: None,
            bold: false,
            fill: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub name: String,
    /// Cells by 0-based (row, column). Empty cells are not stored.
    pub cells: BTreeMap<(u32, u32), Cell>,
}

impl Sheet {
    pub fn new(name: impl Into<String>) -> Sheet {
        Sheet {
            name: name.into(),
            cells: BTreeMap::new(),
        }
    }

    pub fn get(&self, row: u32, col: u32) -> Option<&Cell> {
        self.cells.get(&(row, col))
    }

    pub fn set(&mut self, row: u32, col: u32, cell: Cell) {
        self.cells.insert((row, col), cell);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Workbook {
    pub sheets: Vec<Sheet>,
}

impl Default for Workbook {
    fn default() -> Workbook {
        Workbook::blank()
    }
}

impl Workbook {
    /// A new workbook with one empty sheet.
    pub fn blank() -> Workbook {
        Workbook {
            sheets: vec![Sheet::new("Sheet1")],
        }
    }

    /// The small budget shown when the app starts without a file.
    pub fn sample() -> Workbook {
        let mut s = Sheet::new("Budget");
        let header_fill = Some(0xD4F7DF);
        for (c, t) in ["Item", "Jan", "Feb", "Mar", "Total"].iter().enumerate() {
            s.set(
                0,
                c as u32,
                Cell {
                    value: Value::Text(t.to_string()),
                    formula: None,
                    bold: true,
                    fill: header_fill,
                },
            );
        }
        let rows = [
            ("Rent", [8000.0, 8000.0, 8000.0]),
            ("Food", [4500.0, 5200.0, 4800.0]),
            ("Transport", [1200.0, 1100.0, 1350.0]),
        ];
        let mut totals = [0.0; 3];
        for (i, (name, vals)) in rows.iter().enumerate() {
            let r = i as u32 + 1;
            s.set(r, 0, Cell::new(Value::Text(name.to_string())));
            for (j, v) in vals.iter().enumerate() {
                s.set(r, j as u32 + 1, Cell::new(Value::Number(*v)));
                totals[j] += v;
            }
            let mut total = Cell::new(Value::Number(vals.iter().sum()));
            total.formula = Some(format!("=SUM(B{0}:D{0})", r + 1));
            s.set(r, 4, total);
        }
        let bold = |value: Value, formula: Option<String>| Cell {
            value,
            formula,
            bold: true,
            fill: None,
        };
        s.set(4, 0, bold(Value::Text("Total".into()), None));
        for (j, t) in totals.iter().enumerate() {
            let col = crate::column_name(j + 1);
            s.set(4, j as u32 + 1, bold(Value::Number(*t), Some(format!("=SUM({col}2:{col}4)"))));
        }
        s.set(4, 4, bold(Value::Number(totals.iter().sum()), Some("=SUM(B5:D5)".into())));
        Workbook {
            sheets: vec![s, Sheet::new("Savings"), Sheet::new("Notes")],
        }
    }
}
