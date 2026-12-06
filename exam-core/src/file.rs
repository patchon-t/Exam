//! Opening and saving files. Excel's .xlsx is the default format.
//!
//! Opening works for .xlsx, .xlsm, .xlsb, .xls and .ods (through calamine).
//! Saving always writes .xlsx (through rust_xlsxwriter).
//!
//! What is kept: sheet names, text, numbers, TRUE/FALSE, error values,
//! formulas with their last result. Bold and fill colours are written, but
//! formatting is not read back yet, and charts, pictures and comments in an
//! opened file are not kept.

use crate::{Cell, Sheet, Value, Workbook};
use calamine::{open_workbook_auto, Data, Reader};
use rust_xlsxwriter::{Color, Format, Formula};
use std::{fmt, path::Path};

/// The default extension for saving.
pub const DEFAULT_EXTENSION: &str = "xlsx";

/// File types Exam can open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Xlsx,
    Xlsm,
    Xlsb,
    Xls,
    Ods,
}

impl FileKind {
    pub fn from_path(path: &Path) -> Option<FileKind> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "xlsx" => FileKind::Xlsx,
            "xlsm" => FileKind::Xlsm,
            "xlsb" => FileKind::Xlsb,
            "xls" => FileKind::Xls,
            "ods" => FileKind::Ods,
            _ => return None,
        })
    }

    /// True if Exam can save back to this type (only .xlsx for now).
    pub fn can_save(self) -> bool {
        self == FileKind::Xlsx
    }

    pub const OPEN_PATTERNS: [&'static str; 5] = ["*.xlsx", "*.xlsm", "*.xlsb", "*.xls", "*.ods"];
    pub const OPEN_MIME_TYPES: [&'static str; 5] = [
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "application/vnd.ms-excel.sheet.macroEnabled.12",
        "application/vnd.ms-excel.sheet.binary.macroEnabled.12",
        "application/vnd.ms-excel",
        "application/vnd.oasis.opendocument.spreadsheet",
    ];
}

#[derive(Debug)]
pub struct FileError(pub String);

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FileError {}

impl From<calamine::Error> for FileError {
    fn from(e: calamine::Error) -> Self {
        FileError(e.to_string())
    }
}

impl From<rust_xlsxwriter::XlsxError> for FileError {
    fn from(e: rust_xlsxwriter::XlsxError) -> Self {
        FileError(e.to_string())
    }
}

fn convert(d: &Data) -> Option<Value> {
    Some(match d {
        Data::Empty => return None,
        Data::Int(i) => Value::Number(*i as f64),
        Data::Float(f) => Value::Number(*f),
        Data::String(s) => Value::Text(s.clone()),
        Data::Bool(b) => Value::Bool(*b),
        // Dates are stored as Excel serial numbers until number formats arrive.
        Data::DateTime(dt) => Value::Number(dt.as_f64()),
        Data::DateTimeIso(s) | Data::DurationIso(s) => Value::Text(s.clone()),
        Data::Error(e) => Value::Error(e.to_string()),
    })
}

impl Workbook {
    /// Open a spreadsheet file (.xlsx, .xlsm, .xlsb, .xls or .ods).
    pub fn open(path: &Path) -> Result<Workbook, FileError> {
        if FileKind::from_path(path).is_none() {
            return Err(FileError(format!("Exam cannot open this type of file: {}", path.display())));
        }
        let mut book = open_workbook_auto(path)?;
        let mut sheets = Vec::new();
        for name in book.sheet_names() {
            let mut sheet = Sheet::new(name.clone());
            let range = book.worksheet_range(&name)?;
            if let Some((r0, c0)) = range.start() {
                for (r, c, d) in range.used_cells() {
                    if let Some(v) = convert(d) {
                        sheet.set(r0 + r as u32, c0 + c as u32, Cell::new(v));
                    }
                }
            }
            // Formulas come as a separate range; a missing one is not an error.
            if let Ok(formulas) = book.worksheet_formula(&name) {
                if let Some((r0, c0)) = formulas.start() {
                    for (r, c, f) in formulas.used_cells() {
                        if f.is_empty() {
                            continue;
                        }
                        let key = (r0 + r as u32, c0 + c as u32);
                        let text = if f.starts_with('=') { f.clone() } else { format!("={f}") };
                        sheet
                            .cells
                            .entry(key)
                            .or_insert_with(|| Cell::new(Value::Text(String::new())))
                            .formula = Some(text);
                    }
                }
            }
            sheets.push(sheet);
        }
        if sheets.is_empty() {
            sheets.push(Sheet::new("Sheet1"));
        }
        let mut book = Workbook { sheets };
        // Formulas Exam can calculate are calculated again; the others keep
        // the result saved in the file.
        book.recalc();
        Ok(book)
    }

    /// Save as .xlsx.
    pub fn save_xlsx(&self, path: &Path) -> Result<(), FileError> {
        let mut book = rust_xlsxwriter::Workbook::new();
        for sheet in &self.sheets {
            let ws = book.add_worksheet();
            ws.set_name(&sheet.name)?;
            for (&(r, c), cell) in &sheet.cells {
                let col = u16::try_from(c).map_err(|_| FileError(format!("Column {c} is past the last column Excel allows")))?;
                let mut format = Format::new();
                if cell.bold {
                    format = format.set_bold();
                }
                if let Some(rgb) = cell.fill {
                    format = format.set_background_color(Color::RGB(rgb));
                }
                if let Some(f) = &cell.formula {
                    let result = match &cell.value {
                        Value::Number(n) => n.to_string(),
                        Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
                        Value::Text(t) | Value::Error(t) => t.clone(),
                    };
                    ws.write_formula_with_format(r, col, Formula::new(f.as_str()).set_result(result), &format)?;
                    continue;
                }
                match &cell.value {
                    // A formatted cell with nothing in it.
                    Value::Text(t) if t.is_empty() => ws.write_blank(r, col, &format)?,
                    Value::Text(t) => ws.write_string_with_format(r, col, t, &format)?,
                    Value::Number(n) => ws.write_number_with_format(r, col, *n, &format)?,
                    Value::Bool(b) => ws.write_boolean_with_format(r, col, *b, &format)?,
                    // An error value without its formula cannot be stored as such; keep its text.
                    Value::Error(e) => ws.write_string_with_format(r, col, e, &format)?,
                };
            }
        }
        book.save(path)?;
        Ok(())
    }
}

/// The path ending in .xlsx: another spreadsheet extension is replaced,
/// anything else (such as "Budget 2027" or "report.v2") gets ".xlsx" added.
pub fn with_xlsx_extension(path: &Path) -> std::path::PathBuf {
    match FileKind::from_path(path) {
        Some(FileKind::Xlsx) => path.to_path_buf(),
        Some(_) => path.with_extension(DEFAULT_EXTENSION),
        None => {
            let mut s = path.as_os_str().to_os_string();
            s.push(".");
            s.push(DEFAULT_EXTENSION);
            s.into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("exam-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn sample_round_trips_through_xlsx() {
        let path = temp("sample.xlsx");
        let wb = Workbook::sample();
        wb.save_xlsx(&path).unwrap();
        let back = Workbook::open(&path).unwrap();
        assert_eq!(back.sheets.len(), 3);
        assert_eq!(
            back.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            ["Budget", "Savings", "Notes"]
        );
        let s = &back.sheets[0];
        assert_eq!(s.get(0, 0).unwrap().value, Value::Text("Item".into()));
        assert_eq!(s.get(1, 1).unwrap().value, Value::Number(8000.0));
        let total = s.get(4, 1).unwrap();
        assert_eq!(total.formula.as_deref(), Some("=SUM(B2:B4)"));
        assert_eq!(total.value, Value::Number(13700.0));
        // Every value and formula comes back the same (formatting is not read yet).
        for (k, c) in &wb.sheets[0].cells {
            let b = s.get(k.0, k.1).unwrap();
            assert_eq!((&b.value, &b.formula), (&c.value, &c.formula), "cell {:?}", k);
        }
    }

    #[test]
    fn keeps_bools_text_and_far_cells() {
        let path = temp("misc.xlsx");
        let mut wb = Workbook::blank();
        wb.sheets[0].name = "ข้อมูล".into(); // Thai sheet name
        wb.sheets[0].set(0, 0, Cell::new(Value::Bool(true)));
        wb.sheets[0].set(9, 27, Cell::new(Value::Text("สวัสดี".into())));
        wb.sheets[0].set(2, 3, Cell::new(Value::Number(-1.25)));
        wb.save_xlsx(&path).unwrap();
        let back = Workbook::open(&path).unwrap();
        assert_eq!(back.sheets[0].name, "ข้อมูล");
        assert_eq!(back.sheets[0].get(0, 0).unwrap().value, Value::Bool(true));
        assert_eq!(back.sheets[0].get(9, 27).unwrap().value, Value::Text("สวัสดี".into()));
        assert_eq!(back.sheets[0].get(2, 3).unwrap().value, Value::Number(-1.25));
        assert_eq!(back.sheets[0].cells.len(), 3);
    }

    #[test]
    fn rejects_unknown_types_and_fixes_extensions() {
        assert!(Workbook::open(Path::new("notes.txt")).is_err());
        assert!(Workbook::open(Path::new("/no/such/file.xlsx")).is_err());
        assert_eq!(with_xlsx_extension(Path::new("a/b")), Path::new("a/b.xlsx"));
        assert_eq!(with_xlsx_extension(Path::new("a/b.ods")), Path::new("a/b.xlsx"));
        assert_eq!(with_xlsx_extension(Path::new("a/b.XLSX")), Path::new("a/b.XLSX"));
        assert_eq!(
            with_xlsx_extension(Path::new("a/Budget 2027.v2")),
            Path::new("a/Budget 2027.v2.xlsx")
        );
        assert_eq!(FileKind::from_path(Path::new("x.Ods")), Some(FileKind::Ods));
        assert!(!FileKind::Ods.can_save());
    }
}
