//! Column widths and hand-set row heights from an .xlsx file. calamine reads
//! values, formulas and styles; this reads the `<col>` and `<row>` sizes.

use std::{collections::BTreeMap, io::Read, path::Path};

/// Sizes of one sheet, in points.
#[derive(Debug, Default, PartialEq)]
pub struct SheetLayout {
    pub col_widths: BTreeMap<u32, f64>,
    pub row_heights: BTreeMap<u32, f64>,
}

/// Each tag `<name ...>` (or `<name .../>`) in the text, as its attribute text.
fn tags<'a>(xml: &'a str, name: &str) -> impl Iterator<Item = &'a str> + 'a {
    let open = format!("<{name}");
    let mut rest = xml;
    std::iter::from_fn(move || loop {
        let at = rest.find(&open)?;
        let after = &rest[at + open.len()..];
        let end = after.find('>')?;
        rest = &after[end..];
        // `<col` must not match `<cols`.
        if after.starts_with([' ', '\t', '\n', '\r', '/', '>']) {
            return Some(&after[..end]);
        }
    })
}

/// The value of `name="..."` in a tag's attribute text.
fn attr(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    loop {
        let at = rest.find(name)?;
        let before_ok = at == 0 || rest[..at].ends_with([' ', '\t', '\n', '\r', ':']);
        let after = rest[at + name.len()..].trim_start();
        if before_ok {
            if let Some(after) = after.strip_prefix('=') {
                let after = after.trim_start();
                let quote = after.chars().next()?;
                if quote == '"' || quote == '\'' {
                    let body = &after[1..];
                    let end = body.find(quote)?;
                    return Some(unescape(&body[..end]));
                }
            }
        }
        rest = &rest[at + name.len()..];
    }
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn yes(v: Option<String>) -> bool {
    matches!(v.as_deref(), Some("1" | "true"))
}

/// Excel column width (characters of the default font) to points.
pub fn width_to_points(chars: f64) -> f64 {
    let px = (((256.0 * chars + 18.0) / 256.0) * 7.0).floor();
    px * 0.75
}

/// Points to Excel's pixel width (96 dpi).
pub fn points_to_pixels(pt: f64) -> u32 {
    (pt * 4.0 / 3.0).round().max(0.0) as u32
}

/// Read the sheet sizes, by sheet name. Any problem gives an empty map.
pub fn read(path: &Path) -> BTreeMap<String, SheetLayout> {
    read_inner(path).unwrap_or_default()
}

fn read_inner(path: &Path) -> Option<BTreeMap<String, SheetLayout>> {
    let file = std::fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let mut text = |name: &str| -> Option<String> {
        let mut s = String::new();
        zip.by_name(name).ok()?.read_to_string(&mut s).ok()?;
        Some(s)
    };
    let workbook = text("xl/workbook.xml")?;
    let rels = text("xl/_rels/workbook.xml.rels")?;
    let targets: BTreeMap<String, String> = tags(&rels, "Relationship")
        .filter_map(|t| Some((attr(t, "Id")?, attr(t, "Target")?)))
        .collect();
    let mut out = BTreeMap::new();
    for t in tags(&workbook, "sheet") {
        let (Some(name), Some(id)) = (attr(t, "name"), attr(t, "r:id").or_else(|| attr(t, "id"))) else {
            continue;
        };
        let Some(target) = targets.get(&id) else { continue };
        let part = match target.strip_prefix('/') {
            Some(abs) => abs.to_string(),
            None => format!("xl/{target}"),
        };
        let Some(xml) = text(&part) else { continue };
        out.insert(name, parse_sheet(&xml));
    }
    Some(out)
}

fn parse_sheet(xml: &str) -> SheetLayout {
    let mut layout = SheetLayout::default();
    // Columns live before the cell data; stop there so `<c` cells are not scanned twice.
    let head = xml.split("<sheetData").next().unwrap_or(xml);
    for t in tags(head, "col") {
        let (Some(min), Some(max), Some(width)) = (attr(t, "min"), attr(t, "max"), attr(t, "width")) else {
            continue;
        };
        let (Ok(min), Ok(max), Ok(width)) = (min.parse::<u32>(), max.parse::<u32>(), width.parse::<f64>()) else {
            continue;
        };
        if yes(attr(t, "hidden")) || min == 0 || max < min {
            continue;
        }
        let pt = width_to_points(width);
        if (pt - crate::DEFAULT_COL_WIDTH).abs() < 0.01 {
            continue;
        }
        // A range up to the last column sets the default width; keep it short.
        for c in min..=max.min(min + 1024) {
            layout.col_widths.insert(c - 1, pt);
        }
    }
    for t in tags(xml, "row") {
        if !yes(attr(t, "customHeight")) {
            continue;
        }
        let (Some(r), Some(ht)) = (attr(t, "r"), attr(t, "ht")) else {
            continue;
        };
        if let (Ok(r), Ok(ht)) = (r.parse::<u32>(), ht.parse::<f64>()) {
            if r > 0 && ht > 0.0 {
                layout.row_heights.insert(r - 1, ht);
            }
        }
    }
    layout
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cols_and_rows() {
        let xml = r#"<worksheet><cols><col min="1" max="1" width="20.7109375" customWidth="1"/>
            <col min="3" max="4" width="5" customWidth="1"/></cols>
            <sheetData><row r="2" ht="30" customHeight="1"><c r="A2"/></row><row r="3" ht="18"/></sheetData></worksheet>"#;
        let l = parse_sheet(xml);
        assert_eq!(l.col_widths.len(), 3);
        assert_eq!(l.col_widths[&0], width_to_points(20.7109375));
        assert!(l.col_widths.contains_key(&3));
        assert_eq!(l.row_heights.get(&1), Some(&30.0));
        assert!(!l.row_heights.contains_key(&2));
    }

    #[test]
    fn widths_match_excel_pixels() {
        // 8.43 characters is Excel's 64-pixel default column.
        assert_eq!(points_to_pixels(width_to_points(9.140625)), 64);
        assert_eq!(attr(r#" name="A &amp; B" r:id="rId1""#, "name").as_deref(), Some("A & B"));
        assert_eq!(attr(r#" name="x" r:id="rId7""#, "r:id").as_deref(), Some("rId7"));
    }
}
