//! Ready-made workbooks offered in the File view: New.

use crate::{Borders, Cell, HAlign, Line, LineKind, Sheet, Style, Value, Workbook};

/// Template names, as shown on the tiles.
pub const NAMES: [&str; 4] = ["Monthly budget", "Timetable", "Invoice", "To-do list"];

/// A new workbook made from a template, by name.
pub fn make(name: &str) -> Option<Workbook> {
    let mut book = match name {
        "Monthly budget" => Workbook::sample(),
        "Timetable" => timetable(),
        "Invoice" => invoice(),
        "To-do list" => todo(),
        _ => return None,
    };
    book.recalc();
    Some(book)
}

fn header() -> Style {
    Style {
        bold: true,
        fill: Some(0xD4F7DF),
        borders: Borders {
            bottom: Some(Line::new(LineKind::Thin)),
            ..Borders::default()
        },
        ..Style::default()
    }
}

fn title() -> Style {
    Style {
        bold: true,
        size: Some(18.0),
        ..Style::default()
    }
}

fn text(s: &mut Sheet, r: u32, c: u32, t: &str, style: &Style) {
    s.set(
        r,
        c,
        Cell {
            style: style.clone(),
            ..Cell::new(Value::Text(t.into()))
        },
    );
}

fn number(s: &mut Sheet, r: u32, c: u32, v: f64, style: &Style) {
    s.set(
        r,
        c,
        Cell {
            style: style.clone(),
            ..Cell::new(Value::Number(v))
        },
    );
}

fn formula(s: &mut Sheet, r: u32, c: u32, f: &str, style: &Style) {
    s.set(
        r,
        c,
        Cell {
            formula: Some(f.into()),
            style: style.clone(),
            ..Cell::new(Value::Number(0.0))
        },
    );
}

fn timetable() -> Workbook {
    let mut s = Sheet::new("Timetable");
    text(&mut s, 0, 0, "Weekly timetable", &title());
    s.row_heights.insert(0, 24.0);
    let mut h = header();
    h.halign = HAlign::Center;
    for (c, d) in ["Time", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday"].iter().enumerate() {
        text(&mut s, 2, c as u32, d, &h);
    }
    let time = Style {
        bold: true,
        ..Style::default()
    };
    for (i, t) in ["08:30", "09:30", "10:30", "11:30", "12:30", "13:30", "14:30", "15:30"]
        .iter()
        .enumerate()
    {
        let r = 3 + i as u32;
        text(&mut s, r, 0, t, &time);
        if *t == "12:30" {
            let lunch = Style {
                italic: true,
                color: Some(0x6A717B),
                halign: HAlign::Center,
                ..Style::default()
            };
            for c in 1..=5 {
                text(&mut s, r, c, "Lunch", &lunch);
            }
        }
    }
    Workbook { sheets: vec![s] }
}

fn invoice() -> Workbook {
    let mut s = Sheet::new("Invoice");
    let plain = Style::default();
    let bold = Style {
        bold: true,
        ..Style::default()
    };
    let money = Style {
        format: Some("#,##0.00".into()),
        ..Style::default()
    };
    text(&mut s, 0, 0, "INVOICE", &title());
    s.row_heights.insert(0, 24.0);
    text(&mut s, 2, 0, "Invoice no.", &bold);
    text(&mut s, 2, 1, "0001", &plain);
    text(&mut s, 3, 0, "Bill to", &bold);
    text(&mut s, 3, 1, "Customer name", &plain);
    let mut h = header();
    for (c, t) in ["Item", "Quantity", "Unit price", "Amount"].iter().enumerate() {
        if c > 0 {
            h.halign = HAlign::Right;
        }
        text(&mut s, 5, c as u32, t, &h);
    }
    let items = [("Design work", 2.0, 1500.0), ("Printing", 100.0, 12.5), ("Delivery", 1.0, 200.0)];
    for (i, (name, q, p)) in items.iter().enumerate() {
        let r = 6 + i as u32;
        text(&mut s, r, 0, name, &plain);
        number(&mut s, r, 1, *q, &plain);
        number(&mut s, r, 2, *p, &money);
        formula(&mut s, r, 3, &format!("=B{0}*C{0}", r + 1), &money);
    }
    let total = Style {
        bold: true,
        borders: Borders {
            top: Some(Line::new(LineKind::Thin)),
            bottom: Some(Line::new(LineKind::Double)),
            ..Borders::default()
        },
        ..money.clone()
    };
    text(&mut s, 10, 2, "Subtotal", &bold);
    formula(&mut s, 10, 3, "=SUM(D7:D10)", &money);
    text(&mut s, 11, 2, "VAT 7%", &bold);
    formula(&mut s, 11, 3, "=ROUND(D11*0.07,2)", &money);
    text(&mut s, 12, 2, "Total", &bold);
    formula(&mut s, 12, 3, "=D11+D12", &total);
    Workbook { sheets: vec![s] }
}

fn todo() -> Workbook {
    let mut s = Sheet::new("To-do");
    text(&mut s, 0, 0, "To-do list", &title());
    s.row_heights.insert(0, 24.0);
    let h = header();
    for (c, t) in ["Done", "Task", "Due", "Notes"].iter().enumerate() {
        text(&mut s, 2, c as u32, t, &h);
    }
    let date = Style {
        format: Some("d/m/yyyy".into()),
        ..Style::default()
    };
    let center = Style {
        halign: HAlign::Center,
        ..Style::default()
    };
    // 1 January 2027 is serial day 46388.
    for (i, (done, task, due)) in [
        (true, "Plan the week", 46388.0),
        (false, "Pay bills", 46390.0),
        (false, "Call the bank", 46392.0),
    ]
    .iter()
    .enumerate()
    {
        let r = 3 + i as u32;
        s.set(
            r,
            0,
            Cell {
                style: center.clone(),
                ..Cell::new(Value::Bool(*done))
            },
        );
        text(&mut s, r, 1, task, &Style::default());
        number(&mut s, r, 2, *due, &date);
    }
    text(
        &mut s,
        7,
        0,
        "Tasks",
        &Style {
            bold: true,
            ..Style::default()
        },
    );
    formula(&mut s, 7, 1, "=COUNTA(B4:B7)", &Style::default());
    Workbook { sheets: vec![s] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_calculate() {
        for name in NAMES {
            assert!(make(name).is_some(), "{name}");
        }
        let inv = make("Invoice").unwrap();
        // 3000 + 1250 + 200 = 4450; VAT 311.5; total 4761.5
        assert_eq!(inv.sheets[0].get(12, 3).unwrap().value, Value::Number(4761.5));
        let todo = make("To-do list").unwrap();
        let open = &todo.sheets[0].get(7, 1).unwrap().value;
        assert!(matches!(open, Value::Number(n) if *n == 3.0), "{open:?}");
    }
}
