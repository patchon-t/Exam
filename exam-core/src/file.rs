//! Opening and saving files. Excel's .xlsx is the default format.
//!
//! Opening works for .xlsx, .xlsm, .xlsb, .xls and .ods (through calamine).
//! Saving always writes .xlsx (through rust_xlsxwriter).
//!
//! What is kept: sheet names, text, numbers, TRUE/FALSE, error values,
//! formulas with their last result, and cell formatting (fonts, colours,
//! borders, alignment, number formats; formatting is read from .xlsx only).
//! Charts, pictures and comments in an opened file are not kept.

use crate::{Borders, Cell, HAlign, Line, LineKind, Sheet, Style, Underline, VAlign, Value, Workbook};
use calamine::{open_workbook_auto, Data, Reader};
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, FormatUnderline, Formula};
use std::{collections::HashMap, fmt, path::Path};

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

/// The rust_xlsxwriter format for a cell style.
fn xlsx_format(st: &Style) -> Format {
    let mut f = Format::new();
    if let Some(name) = &st.font {
        f = f.set_font_name(name.as_str());
    }
    if let Some(size) = st.size {
        f = f.set_font_size(size);
    }
    if st.bold {
        f = f.set_bold();
    }
    if st.italic {
        f = f.set_italic();
    }
    match st.underline {
        Underline::None => {}
        Underline::Single => f = f.set_underline(FormatUnderline::Single),
        Underline::Double => f = f.set_underline(FormatUnderline::Double),
    }
    if st.strike {
        f = f.set_font_strikethrough();
    }
    if let Some(c) = st.color {
        f = f.set_font_color(Color::RGB(c));
    }
    if let Some(c) = st.fill {
        f = f.set_background_color(Color::RGB(c));
    }
    match st.halign {
        HAlign::General => {}
        HAlign::Left => f = f.set_align(FormatAlign::Left),
        HAlign::Center => f = f.set_align(FormatAlign::Center),
        HAlign::Right => f = f.set_align(FormatAlign::Right),
    }
    match st.valign {
        VAlign::Bottom => {}
        VAlign::Middle => f = f.set_align(FormatAlign::VerticalCenter),
        VAlign::Top => f = f.set_align(FormatAlign::Top),
    }
    if st.wrap {
        f = f.set_text_wrap();
    }
    if st.indent > 0 {
        f = f.set_indent(st.indent);
    }
    if let Some(code) = &st.format {
        f = f.set_num_format(code.as_str());
    }
    let kind = |l: &Line| match l.kind {
        LineKind::Thin => FormatBorder::Thin,
        LineKind::Medium => FormatBorder::Medium,
        LineKind::Thick => FormatBorder::Thick,
        LineKind::Double => FormatBorder::Double,
        LineKind::Dashed => FormatBorder::Dashed,
        LineKind::Dotted => FormatBorder::Dotted,
        LineKind::Hair => FormatBorder::Hair,
    };
    let b = &st.borders;
    if let Some(l) = &b.top {
        f = f.set_border_top(kind(l));
        if let Some(c) = l.color {
            f = f.set_border_top_color(Color::RGB(c));
        }
    }
    if let Some(l) = &b.bottom {
        f = f.set_border_bottom(kind(l));
        if let Some(c) = l.color {
            f = f.set_border_bottom_color(Color::RGB(c));
        }
    }
    if let Some(l) = &b.left {
        f = f.set_border_left(kind(l));
        if let Some(c) = l.color {
            f = f.set_border_left_color(Color::RGB(c));
        }
    }
    if let Some(l) = &b.right {
        f = f.set_border_right(kind(l));
        if let Some(c) = l.color {
            f = f.set_border_right_color(Color::RGB(c));
        }
    }
    f
}

fn rgb(c: &calamine::Color) -> u32 {
    c.to_argb() & 0xFF_FFFF
}

/// A colour from a file, or `None` for black (Excel's automatic colour).
fn non_black(c: Option<calamine::Color>) -> Option<u32> {
    c.map(|c| rgb(&c)).filter(|&c| c != 0)
}

fn line(b: &calamine::Border) -> Option<Line> {
    use calamine::BorderStyle as B;
    let kind = match b.style {
        B::None => return None,
        B::Thin => LineKind::Thin,
        B::Medium => LineKind::Medium,
        B::Thick => LineKind::Thick,
        B::Double => LineKind::Double,
        B::Hair => LineKind::Hair,
        B::Dotted => LineKind::Dotted,
        _ => LineKind::Dashed,
    };
    Some(Line {
        kind,
        color: non_black(b.color),
    })
}

/// The font name and size most cells use: the workbook's default font.
type FontKey = (Option<String>, Option<u64>);

fn font_key(s: &calamine::Style) -> FontKey {
    match &s.font {
        Some(f) => (f.name.clone(), f.size.map(f64::to_bits)),
        None => (None, None),
    }
}

/// A cell style from a file. The default font is left out, so cells look
/// the same as Exam's own.
fn from_xlsx_style(s: &calamine::Style, default_font: &FontKey) -> Style {
    let mut st = Style::default();
    if let Some(f) = &s.font {
        if f.name != default_font.0 {
            st.font = f.name.clone();
        }
        if f.size.map(f64::to_bits) != default_font.1 {
            st.size = f.size;
        }
        st.bold = f.is_bold();
        st.italic = f.is_italic();
        st.underline = match f.underline {
            calamine::UnderlineStyle::None => Underline::None,
            calamine::UnderlineStyle::Double | calamine::UnderlineStyle::DoubleAccounting => Underline::Double,
            _ => Underline::Single,
        };
        st.strike = f.strikethrough;
        st.color = non_black(f.color);
    }
    if let Some(fill) = s.fill.as_ref().filter(|f| f.is_visible()) {
        st.fill = fill.get_color().map(|c| rgb(&c));
    }
    if let Some(a) = &s.alignment {
        use calamine::{HorizontalAlignment as H, VerticalAlignment as V};
        st.halign = match a.horizontal {
            H::Left | H::Justify => HAlign::Left,
            H::Center | H::CenterContinuous => HAlign::Center,
            H::Right => HAlign::Right,
            _ => HAlign::General,
        };
        st.valign = match a.vertical {
            V::Top | V::Justify | V::Distributed => VAlign::Top,
            V::Center => VAlign::Middle,
            _ => VAlign::Bottom,
        };
        st.wrap = a.wrap_text;
        st.indent = a.indent.unwrap_or(0);
    }
    if let Some(n) = &s.number_format {
        if !n.format_code.is_empty() && !n.format_code.eq_ignore_ascii_case("General") {
            st.format = Some(n.format_code.clone());
        }
    }
    if let Some(b) = &s.borders {
        st.borders = Borders {
            top: line(&b.top),
            bottom: line(&b.bottom),
            left: line(&b.left),
            right: line(&b.right),
        };
    }
    st
}

/// Put the formatting from a file on the sheet's cells.
fn apply_styles(sheet: &mut Sheet, styles: &calamine::StyleRange) {
    let mut fonts: HashMap<FontKey, usize> = HashMap::new();
    for (_, _, s) in styles.cells() {
        *fonts.entry(font_key(s)).or_default() += 1;
    }
    let Some(default_font) = fonts.into_iter().max_by_key(|(_, n)| *n).map(|(k, _)| k) else {
        return;
    };
    for (r, c, s) in styles.cells() {
        let st = from_xlsx_style(s, &default_font);
        if st == Style::default() {
            continue;
        }
        match sheet.cells.get_mut(&(r, c)) {
            Some(cell) => cell.style = st,
            None => sheet.set(r, c, Cell::styled(st)),
        }
    }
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
            if let Ok(styles) = book.worksheet_style(&name) {
                apply_styles(&mut sheet, &styles);
            }
            sheets.push(sheet);
        }
        if sheets.is_empty() {
            sheets.push(Sheet::new("Sheet1"));
        }
        if matches!(FileKind::from_path(path), Some(FileKind::Xlsx | FileKind::Xlsm)) {
            let mut sizes = crate::layout::read(path);
            for sheet in &mut sheets {
                if let Some(l) = sizes.remove(&sheet.name) {
                    sheet.col_widths = l.col_widths;
                    sheet.manual_rows = l.row_heights.keys().copied().collect();
                    sheet.row_heights.extend(l.row_heights);
                }
            }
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
            for (&r, &h) in &sheet.row_heights {
                ws.set_row_height(r, h)?;
            }
            for (&c, &w) in &sheet.col_widths {
                if let Ok(col) = u16::try_from(c) {
                    ws.set_column_width_pixels(col, crate::layout::points_to_pixels(w))?;
                }
            }
            for (&(r, c), cell) in &sheet.cells {
                let col = u16::try_from(c).map_err(|_| FileError(format!("Column {c} is past the last column Excel allows")))?;
                let format = xlsx_format(&cell.style);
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
        // Every value, formula and format comes back the same.
        for (k, c) in &wb.sheets[0].cells {
            let b = s.get(k.0, k.1).unwrap();
            assert_eq!(b, c, "cell {:?}", k);
        }
        assert_eq!(s.cells.len(), wb.sheets[0].cells.len());
    }

    #[test]
    fn formatting_round_trips() {
        let path = temp("styles.xlsx");
        let mut wb = Workbook::blank();
        let fancy = Style {
            font: Some("Sarabun".into()),
            size: Some(18.0),
            bold: true,
            italic: true,
            underline: Underline::Double,
            strike: true,
            color: Some(0xC00000),
            fill: Some(0xFFF2CC),
            halign: HAlign::Center,
            valign: VAlign::Top,
            wrap: true,
            indent: 2,
            format: Some("\"฿\"#,##0.00".into()),
            borders: Borders {
                top: Some(Line::new(LineKind::Thin)),
                bottom: Some(Line::new(LineKind::Double)),
                left: Some(Line {
                    kind: LineKind::Thick,
                    color: Some(0x3FDE71),
                }),
                right: Some(Line::new(LineKind::Dashed)),
            },
        };
        let s = &mut wb.sheets[0];
        s.set(
            0,
            0,
            Cell {
                style: fancy.clone(),
                ..Cell::new(Value::Number(1234.5))
            },
        );
        s.set(1, 0, Cell::new(Value::Text("plain".into())));
        s.set(
            2,
            1,
            Cell::styled(Style {
                fill: Some(0x00B0F0),
                ..Style::default()
            }),
        );
        let d = Style {
            format: Some("d/m/yyyy".into()),
            ..Style::default()
        };
        s.set(
            3,
            0,
            Cell {
                style: d,
                ..Cell::new(Value::Number(46362.0))
            },
        );
        s.row_heights.insert(0, 31.5);
        s.col_widths.insert(0, 120.0);
        s.col_widths.insert(3, 30.0);
        wb.save_xlsx(&path).unwrap();
        let back = Workbook::open(&path).unwrap();
        let b = &back.sheets[0];
        assert_eq!(b.col_widths.get(&0), Some(&120.0));
        assert_eq!(b.col_widths.get(&3), Some(&30.0));
        assert_eq!(b.col_widths.len(), 2);
        assert_eq!(b.row_heights.get(&0), Some(&31.5));
        assert!(b.manual_rows.contains(&0));
        assert_eq!(b.get(0, 0).unwrap().style, fancy);
        assert_eq!(b.get(1, 0).unwrap().style, Style::default());
        assert_eq!(
            b.get(2, 1).unwrap(),
            &Cell::styled(Style {
                fill: Some(0x00B0F0),
                ..Style::default()
            })
        );
        assert_eq!(b.get(3, 0).unwrap().display().text, "6/12/2026");
        assert_eq!(b.cells.len(), 4);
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
