//! Workbook, sheets and cells.

use std::collections::{BTreeMap, BTreeSet};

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
    /// Text as shown in the grid in General format.
    pub fn display(&self) -> String {
        match self {
            Value::Text(t) => t.clone(),
            Value::Number(n) => crate::numfmt::general(*n),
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

/// Underline under the text of a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Underline {
    #[default]
    None,
    Single,
    Double,
}

/// Where the text sits across a cell. `General` puts numbers on the right,
/// text on the left and TRUE/FALSE and errors in the middle, as Excel does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HAlign {
    #[default]
    General,
    Left,
    Center,
    Right,
}

/// Where the text sits from top to bottom of a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Middle,
    #[default]
    Bottom,
}

/// The kind of line of a cell border.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineKind {
    #[default]
    Thin,
    Medium,
    Thick,
    Double,
    Dashed,
    Dotted,
    Hair,
}

/// One side of a cell border. A missing colour means automatic (black, or
/// the text colour on a dark grid).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub kind: LineKind,
    pub color: Option<u32>,
}

impl Line {
    pub fn new(kind: LineKind) -> Line {
        Line { kind, color: None }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Borders {
    pub top: Option<Line>,
    pub bottom: Option<Line>,
    pub left: Option<Line>,
    pub right: Option<Line>,
}

/// The default font size, in points, as in Excel.
pub const DEFAULT_FONT_SIZE: f64 = 11.0;
/// The default row height, in points, as in Excel.
pub const DEFAULT_ROW_HEIGHT: f64 = 15.0;
/// Width of a column in points when it was not changed (75 pixels at 96 dpi,
/// about 10 characters).
pub const DEFAULT_COL_WIDTH: f64 = 56.25;

/// How a cell looks. `Style::default()` is a plain cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    /// Font name; `None` is the default font.
    pub font: Option<String>,
    /// Font size in points; `None` is 11.
    pub size: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    pub underline: Underline,
    pub strike: bool,
    /// Text colour as 0xRRGGBB; `None` is automatic.
    pub color: Option<u32>,
    /// Background colour as 0xRRGGBB.
    pub fill: Option<u32>,
    pub halign: HAlign,
    pub valign: VAlign,
    pub wrap: bool,
    /// Indent from the left (or right) edge, in steps of about one character.
    pub indent: u8,
    /// Number format code such as "#,##0.00" or "d/m/yyyy"; `None` is General.
    pub format: Option<String>,
    pub borders: Borders,
}

impl Style {
    pub fn font_size(&self) -> f64 {
        self.size.unwrap_or(DEFAULT_FONT_SIZE)
    }

    /// The number format code, "General" when none is set.
    pub fn format_code(&self) -> &str {
        self.format.as_deref().unwrap_or("General")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub value: Value,
    /// Formula including the leading "=", for example "=SUM(B2:B4)".
    pub formula: Option<String>,
    pub style: Style,
}

impl Cell {
    pub fn new(value: Value) -> Cell {
        Cell {
            value,
            formula: None,
            style: Style::default(),
        }
    }

    /// An empty cell that only has formatting.
    pub fn styled(style: Style) -> Cell {
        Cell {
            value: Value::Text(String::new()),
            formula: None,
            style,
        }
    }

    /// True if the cell holds something (not only formatting).
    pub fn has_content(&self) -> bool {
        self.formula.is_some() || self.value != Value::Text(String::new())
    }

    /// Text as shown in the grid, with the cell's number format.
    pub fn display(&self) -> crate::numfmt::Shown {
        crate::numfmt::format_value(self.style.format_code(), &self.value)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub name: String,
    /// Cells by 0-based (row, column). Empty cells are not stored.
    pub cells: BTreeMap<(u32, u32), Cell>,
    /// Heights in points of rows that are not 15 points high (taller fonts,
    /// wrapped text).
    pub row_heights: BTreeMap<u32, f64>,
    /// Rows whose height was set by hand: bigger text does not change them.
    pub manual_rows: BTreeSet<u32>,
    /// Widths in points of columns that are not the default width.
    pub col_widths: BTreeMap<u32, f64>,
}

impl Sheet {
    pub fn new(name: impl Into<String>) -> Sheet {
        Sheet {
            name: name.into(),
            cells: BTreeMap::new(),
            row_heights: BTreeMap::new(),
            manual_rows: BTreeSet::new(),
            col_widths: BTreeMap::new(),
        }
    }

    pub fn get(&self, row: u32, col: u32) -> Option<&Cell> {
        self.cells.get(&(row, col))
    }

    pub fn set(&mut self, row: u32, col: u32, cell: Cell) {
        self.cells.insert((row, col), cell);
    }

    /// Width of a column in points.
    pub fn col_width(&self, col: u32) -> f64 {
        self.col_widths.get(&col).copied().unwrap_or(DEFAULT_COL_WIDTH)
    }

    /// Height of a row in points.
    pub fn row_height(&self, row: u32) -> f64 {
        self.row_heights.get(&row).copied().unwrap_or(DEFAULT_ROW_HEIGHT)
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
        let header = Style {
            bold: true,
            fill: Some(0xD4F7DF),
            ..Style::default()
        };
        let money = Style {
            format: Some("#,##0".into()),
            ..Style::default()
        };
        let total = Style {
            bold: true,
            borders: Borders {
                top: Some(Line::new(LineKind::Thin)),
                bottom: Some(Line::new(LineKind::Double)),
                ..Borders::default()
            },
            ..money.clone()
        };
        for (c, t) in ["Item", "Jan", "Feb", "Mar", "Total"].iter().enumerate() {
            let mut style = header.clone();
            if c > 0 {
                style.halign = HAlign::Right;
            }
            s.set(
                0,
                c as u32,
                Cell {
                    style,
                    ..Cell::new(Value::Text(t.to_string()))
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
                s.set(
                    r,
                    j as u32 + 1,
                    Cell {
                        style: money.clone(),
                        ..Cell::new(Value::Number(*v))
                    },
                );
                totals[j] += v;
            }
            s.set(
                r,
                4,
                Cell {
                    value: Value::Number(vals.iter().sum()),
                    formula: Some(format!("=SUM(B{0}:D{0})", r + 1)),
                    style: money.clone(),
                },
            );
        }
        s.set(
            4,
            0,
            Cell {
                style: total.clone(),
                ..Cell::new(Value::Text("Total".into()))
            },
        );
        for (j, t) in totals.iter().enumerate() {
            let col = crate::column_name(j + 1);
            s.set(
                4,
                j as u32 + 1,
                Cell {
                    value: Value::Number(*t),
                    formula: Some(format!("=SUM({col}2:{col}4)")),
                    style: total.clone(),
                },
            );
        }
        s.set(
            4,
            4,
            Cell {
                value: Value::Number(totals.iter().sum()),
                formula: Some("=SUM(B5:D5)".into()),
                style: total,
            },
        );
        Workbook {
            sheets: vec![s, Sheet::new("Savings"), Sheet::new("Notes")],
        }
    }
}
