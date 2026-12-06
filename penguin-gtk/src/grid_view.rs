//! The cell grid. Only the visible cells are drawn, so very large sheets stay
//! fast. Column and row headers stay in place while the cells scroll.
//!
//! Step 2 shows sample data and lets you select cells; typing and formulas
//! come in steps 3 and 4.

use crate::theme;
use gtk::{gdk, glib, pango, prelude::*};
use penguin_core::{column_name, format_number, range_name};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

const COLS: usize = 16_384;
const ROWS: usize = 1_048_576;
const COL_W: f64 = 90.0;
const ROW_H: f64 = 24.0;
const HEAD_W: f64 = 48.0;
const HEAD_H: f64 = 24.0;

#[derive(Clone)]
enum Value {
    Text(String),
    Number(f64),
}

#[derive(Clone)]
struct Cell {
    value: Value,
    formula: Option<String>,
    bold: bool,
    tinted: bool,
}

/// What the rest of the window needs after the selection changes.
pub struct SelectionInfo {
    pub name: String,
    pub content: String,
    pub count: usize,
    pub sum: f64,
}

type SelectionCallback = Box<dyn Fn(&SelectionInfo)>;

struct State {
    cells: HashMap<(usize, usize), Cell>,
    anchor: (usize, usize),
    cursor: (usize, usize),
    zoom: f64,
    on_select: Vec<SelectionCallback>,
}

#[derive(Clone)]
pub struct GridView {
    pub widget: gtk::Grid,
    area: gtk::DrawingArea,
    hadj: gtk::Adjustment,
    vadj: gtk::Adjustment,
    state: Rc<RefCell<State>>,
}

fn sample_cells() -> HashMap<(usize, usize), Cell> {
    let mut m = HashMap::new();
    let mut put = |c: usize, r: usize, v: Value, f: Option<String>| {
        let header = r == 0 || r == 4;
        m.insert(
            (c, r),
            Cell {
                value: v,
                formula: f,
                bold: header && c < 5,
                tinted: r == 0 && c < 5,
            },
        );
    };
    for (c, t) in ["Item", "Jan", "Feb", "Mar", "Total"].iter().enumerate() {
        put(c, 0, Value::Text(t.to_string()), None);
    }
    let rows = [
        ("Rent", [8000.0, 8000.0, 8000.0]),
        ("Food", [4500.0, 5200.0, 4800.0]),
        ("Transport", [1200.0, 1100.0, 1350.0]),
    ];
    let mut totals = [0.0; 3];
    for (i, (name, vals)) in rows.iter().enumerate() {
        let r = i + 1;
        put(0, r, Value::Text(name.to_string()), None);
        for (j, v) in vals.iter().enumerate() {
            put(j + 1, r, Value::Number(*v), None);
            totals[j] += v;
        }
        put(4, r, Value::Number(vals.iter().sum()), Some(format!("=SUM(B{0}:D{0})", r + 1)));
    }
    put(0, 4, Value::Text("Total".into()), None);
    for (j, t) in totals.iter().enumerate() {
        let col = column_name(j + 1);
        put(j + 1, 4, Value::Number(*t), Some(format!("=SUM({col}2:{col}4)")));
    }
    put(4, 4, Value::Number(totals.iter().sum()), Some("=SUM(B5:D5)".into()));
    m
}

struct Colors {
    view: (f64, f64, f64),
    head: (f64, f64, f64),
    head_sel: (f64, f64, f64),
    line: (f64, f64, f64),
    text: (f64, f64, f64),
    muted: (f64, f64, f64),
    ink: (f64, f64, f64),
}

const ACCENT: (f64, f64, f64) = (0x3f as f64 / 255.0, 0xde as f64 / 255.0, 0x71 as f64 / 255.0);

fn colors(dark: bool) -> Colors {
    let h = |x: u32| {
        (
            ((x >> 16) & 255) as f64 / 255.0,
            ((x >> 8) & 255) as f64 / 255.0,
            (x & 255) as f64 / 255.0,
        )
    };
    if dark {
        Colors {
            view: h(0x1d2024),
            head: h(0x262a2f),
            head_sel: h(0x1d4a2c),
            line: h(0x33373d),
            text: h(0xe8eaed),
            muted: h(0x9aa1ab),
            ink: h(0x5ee88a),
        }
    } else {
        Colors {
            view: h(0xffffff),
            head: h(0xf4f6f8),
            head_sel: h(0xd4f7df),
            line: h(0xe3e6ea),
            text: h(0x1f2328),
            muted: h(0x6a717b),
            ink: h(0x178a3f),
        }
    }
}

impl GridView {
    pub fn new() -> GridView {
        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_focusable(true);
        area.add_css_class("cell-grid");
        let hadj = gtk::Adjustment::new(0.0, 0.0, COLS as f64 * COL_W, COL_W, COL_W * 5.0, 100.0);
        let vadj = gtk::Adjustment::new(0.0, 0.0, ROWS as f64 * ROW_H, ROW_H, ROW_H * 10.0, 100.0);
        let widget = gtk::Grid::new();
        widget.attach(&area, 0, 0, 1, 1);
        widget.attach(&gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&vadj)), 1, 0, 1, 1);
        widget.attach(&gtk::Scrollbar::new(gtk::Orientation::Horizontal, Some(&hadj)), 0, 1, 1, 1);

        let state = Rc::new(RefCell::new(State {
            cells: sample_cells(),
            anchor: (1, 4),
            cursor: (1, 4),
            zoom: 1.0,
            on_select: Vec::new(),
        }));
        let gv = GridView {
            widget,
            area: area.clone(),
            hadj: hadj.clone(),
            vadj: vadj.clone(),
            state,
        };

        let me = gv.clone();
        area.set_draw_func(move |a, cr, w, h| me.draw(a, cr, w as f64, h as f64));
        let me = gv.clone();
        area.connect_resize(move |_, w, h| me.update_pages(w as f64, h as f64));
        for adj in [&hadj, &vadj] {
            let a = area.clone();
            adj.connect_value_changed(move |_| a.queue_draw());
        }

        // Mouse wheel and touchpad scrolling.
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let me = gv.clone();
        scroll.connect_scroll(move |c, dx, dy| {
            let (mut dx, mut dy) = (dx, dy);
            if c.current_event_state().contains(gdk::ModifierType::SHIFT_MASK) {
                std::mem::swap(&mut dx, &mut dy);
            }
            let step = if c.unit() == gdk::ScrollUnit::Wheel { 3.0 * ROW_H } else { 1.0 };
            me.hadj.set_value(me.hadj.value() + dx * step);
            me.vadj.set_value(me.vadj.value() + dy * step);
            glib::Propagation::Stop
        });
        area.add_controller(scroll);

        // Click and drag to select.
        let drag = gtk::GestureDrag::new();
        let me = gv.clone();
        drag.connect_drag_begin(move |_, x, y| {
            me.area.grab_focus();
            if let Some(cell) = me.hit(x, y) {
                me.select(cell, cell);
            }
        });
        let me = gv.clone();
        drag.connect_drag_update(move |d, ox, oy| {
            if let Some((sx, sy)) = d.start_point() {
                if let Some(cell) = me.hit(sx + ox, sy + oy) {
                    let anchor = me.state.borrow().anchor;
                    me.select(anchor, cell);
                }
            }
        });
        area.add_controller(drag);

        // Arrow keys, Tab and Enter move the active cell.
        let keys = gtk::EventControllerKey::new();
        let me = gv.clone();
        keys.connect_key_pressed(move |_, key, _, mods| {
            let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
            // Shift+arrow moves the far end of the range; other keys move the active cell.
            let (c, r) = if shift {
                me.state.borrow().cursor
            } else {
                me.state.borrow().anchor
            };
            let next = match key {
                gdk::Key::Left => (c.saturating_sub(1), r),
                gdk::Key::Right => ((c + 1).min(COLS - 1), r),
                gdk::Key::Up => (c, r.saturating_sub(1)),
                gdk::Key::Down => (c, (r + 1).min(ROWS - 1)),
                gdk::Key::Tab => ((c + 1).min(COLS - 1), r),
                gdk::Key::ISO_Left_Tab => (c.saturating_sub(1), r),
                gdk::Key::Return | gdk::Key::KP_Enter => (c, if shift { r.saturating_sub(1) } else { (r + 1).min(ROWS - 1) }),
                _ => return glib::Propagation::Proceed,
            };
            let arrows = matches!(key, gdk::Key::Left | gdk::Key::Right | gdk::Key::Up | gdk::Key::Down);
            if shift && arrows {
                let anchor = me.state.borrow().anchor;
                me.select(anchor, next);
            } else {
                me.select(next, next);
            }
            me.scroll_to(next);
            glib::Propagation::Stop
        });
        area.add_controller(keys);

        let a = area.clone();
        theme::on_change(move |_| a.queue_draw());
        gv
    }

    pub fn connect_selection_changed(&self, f: impl Fn(&SelectionInfo) + 'static) {
        f(&self.info());
        self.state.borrow_mut().on_select.push(Box::new(f));
    }

    pub fn set_zoom(&self, zoom: f64) {
        let (hf, vf) = {
            let z = self.state.borrow().zoom;
            (self.hadj.value() / z, self.vadj.value() / z)
        };
        self.state.borrow_mut().zoom = zoom;
        self.hadj.set_upper(COLS as f64 * COL_W * zoom);
        self.vadj.set_upper(ROWS as f64 * ROW_H * zoom);
        self.update_pages(self.area.width() as f64, self.area.height() as f64);
        self.hadj.set_value(hf * zoom);
        self.vadj.set_value(vf * zoom);
        self.area.queue_draw();
    }

    /// Select a cell by name, as typed in the name box. Returns false if the name is not a cell.
    pub fn go_to(&self, name: &str) -> bool {
        match penguin_core::parse_cell_name(name) {
            Some((c, r)) if c < COLS && r < ROWS => {
                self.select((c, r), (c, r));
                self.scroll_to((c, r));
                self.area.grab_focus();
                true
            }
            _ => false,
        }
    }

    pub fn focus(&self) {
        self.area.grab_focus();
    }

    fn update_pages(&self, w: f64, h: f64) {
        self.hadj.set_page_size((w - HEAD_W).max(1.0));
        self.vadj.set_page_size((h - HEAD_H).max(1.0));
        self.hadj.set_page_increment((w - HEAD_W).max(1.0) * 0.9);
        self.vadj.set_page_increment((h - HEAD_H).max(1.0) * 0.9);
    }

    fn sizes(&self) -> (f64, f64) {
        let z = self.state.borrow().zoom;
        (COL_W * z, ROW_H * z)
    }

    fn hit(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let (cw, rh) = self.sizes();
        if x < HEAD_W || y < HEAD_H {
            return None;
        }
        let c = ((x - HEAD_W + self.hadj.value()) / cw) as usize;
        let r = ((y - HEAD_H + self.vadj.value()) / rh) as usize;
        Some((c.min(COLS - 1), r.min(ROWS - 1)))
    }

    fn scroll_to(&self, (c, r): (usize, usize)) {
        let (cw, rh) = self.sizes();
        let (x, y) = (c as f64 * cw, r as f64 * rh);
        if x < self.hadj.value() {
            self.hadj.set_value(x);
        } else if x + cw > self.hadj.value() + self.hadj.page_size() {
            self.hadj.set_value(x + cw - self.hadj.page_size());
        }
        if y < self.vadj.value() {
            self.vadj.set_value(y);
        } else if y + rh > self.vadj.value() + self.vadj.page_size() {
            self.vadj.set_value(y + rh - self.vadj.page_size());
        }
    }

    /// Select from `anchor` (the active cell) to `end`.
    fn select(&self, anchor: (usize, usize), end: (usize, usize)) {
        {
            let mut s = self.state.borrow_mut();
            s.anchor = anchor;
            s.cursor = end;
        }
        self.area.queue_draw();
        let info = self.info();
        let s = self.state.borrow();
        for f in &s.on_select {
            f(&info);
        }
    }

    fn info(&self) -> SelectionInfo {
        let s = self.state.borrow();
        let (a, b) = (s.anchor, s.cursor);
        let (mut count, mut sum) = (0, 0.0);
        for ((c, r), cell) in &s.cells {
            if (a.0.min(b.0)..=a.0.max(b.0)).contains(c) && (a.1.min(b.1)..=a.1.max(b.1)).contains(r) {
                if let Value::Number(n) = cell.value {
                    count += 1;
                    sum += n;
                }
            }
        }
        let content = s.cells.get(&a).map_or(String::new(), |cell| {
            cell.formula.clone().unwrap_or_else(|| match &cell.value {
                Value::Text(t) => t.clone(),
                Value::Number(n) => n.to_string(),
            })
        });
        SelectionInfo {
            name: range_name(a, b),
            content,
            count,
            sum,
        }
    }

    fn draw(&self, area: &gtk::DrawingArea, cr: &gtk::cairo::Context, w: f64, h: f64) {
        let s = self.state.borrow();
        let col = colors(theme::is_dark());
        let (cw, rh) = (COL_W * s.zoom, ROW_H * s.zoom);
        let (ox, oy) = (self.hadj.value(), self.vadj.value());
        let first_c = (ox / cw) as usize;
        let first_r = (oy / rh) as usize;
        let n_c = ((w - HEAD_W) / cw).ceil() as usize + 2;
        let n_r = ((h - HEAD_H) / rh).ceil() as usize + 2;
        let last_c = (first_c + n_c).min(COLS);
        let last_r = (first_r + n_r).min(ROWS);
        let x_of = |c: usize| HEAD_W + c as f64 * cw - ox;
        let y_of = |r: usize| HEAD_H + r as f64 * rh - oy;
        let (a, b) = (s.anchor, s.cursor);
        let (c1, c2, r1, r2) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
        let set = |c: (f64, f64, f64)| cr.set_source_rgb(c.0, c.1, c.2);

        set(col.view);
        let _ = cr.paint();

        // Tinted header row of the sample table.
        for ((c, r), cell) in &s.cells {
            if cell.tinted && (first_c..last_c).contains(c) && (first_r..last_r).contains(r) {
                cr.set_source_rgba(ACCENT.0, ACCENT.1, ACCENT.2, 0.18);
                cr.rectangle(x_of(*c), y_of(*r), cw, rh);
                let _ = cr.fill();
            }
        }
        // Selection fill (not under the active cell).
        if c1 != c2 || r1 != r2 {
            cr.set_source_rgba(ACCENT.0, ACCENT.1, ACCENT.2, 0.20);
            cr.rectangle(x_of(c1), y_of(r1), (c2 - c1 + 1) as f64 * cw, (r2 - r1 + 1) as f64 * rh);
            cr.rectangle(x_of(a.0), y_of(a.1), cw, rh);
            cr.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
            let _ = cr.fill();
            cr.set_fill_rule(gtk::cairo::FillRule::Winding);
        }
        // Grid lines.
        set(col.line);
        cr.set_line_width(1.0);
        for c in first_c..=last_c {
            let x = x_of(c).round() - 0.5;
            cr.move_to(x, HEAD_H);
            cr.line_to(x, h);
        }
        for r in first_r..=last_r {
            let y = y_of(r).round() - 0.5;
            cr.move_to(HEAD_W, y);
            cr.line_to(w, y);
        }
        let _ = cr.stroke();

        // Cell text.
        let font_px = 13.0 * s.zoom;
        let mut fd = pango::FontDescription::new();
        fd.set_absolute_size(font_px * pango::SCALE as f64);
        let mut fd_bold = fd.clone();
        fd_bold.set_weight(pango::Weight::Bold);
        let pad = 6.0 * s.zoom;
        for ((c, r), cell) in &s.cells {
            if !(first_c..last_c).contains(c) || !(first_r..last_r).contains(r) {
                continue;
            }
            let (text, right) = match &cell.value {
                Value::Text(t) => (t.clone(), false),
                Value::Number(n) => (format_number(*n), true),
            };
            let layout = area.create_pango_layout(Some(&text));
            layout.set_font_description(Some(if cell.bold { &fd_bold } else { &fd }));
            let (tw, th) = layout.pixel_size();
            let x = if right { x_of(*c) + cw - pad - tw as f64 } else { x_of(*c) + pad };
            let y = y_of(*r) + (rh - th as f64) / 2.0;
            cr.save().ok();
            cr.rectangle(x_of(*c), y_of(*r), cw, rh);
            cr.clip();
            set(col.text);
            cr.move_to(x, y);
            pangocairo::functions::show_layout(cr, &layout);
            cr.restore().ok();
        }

        // Active cell border and fill handle.
        let (ax, ay) = (x_of(c1), y_of(r1));
        let (bw, bh) = ((c2 - c1 + 1) as f64 * cw, (r2 - r1 + 1) as f64 * rh);
        cr.set_source_rgb(ACCENT.0 * 0.85, ACCENT.1 * 0.85, ACCENT.2 * 0.85);
        cr.set_line_width(2.0);
        cr.rectangle(ax.round(), ay.round(), bw.round() - 1.0, bh.round() - 1.0);
        let _ = cr.stroke();
        let (hx, hy) = ((ax + bw).round() - 4.0, (ay + bh).round() - 4.0);
        set(col.view);
        cr.rectangle(hx - 1.0, hy - 1.0, 8.0, 8.0);
        let _ = cr.fill();
        cr.set_source_rgb(ACCENT.0 * 0.85, ACCENT.1 * 0.85, ACCENT.2 * 0.85);
        cr.rectangle(hx, hy, 6.0, 6.0);
        let _ = cr.fill();

        // Headers, drawn last so they stay on top while scrolling.
        let mut fd_head = pango::FontDescription::new();
        fd_head.set_absolute_size(12.0 * pango::SCALE as f64);
        let mut fd_head_sel = fd_head.clone();
        fd_head_sel.set_weight(pango::Weight::Bold);
        set(col.head);
        cr.rectangle(0.0, 0.0, w, HEAD_H);
        cr.rectangle(0.0, 0.0, HEAD_W, h);
        let _ = cr.fill();
        let header = |label: String, x: f64, y: f64, bw: f64, bh: f64, selected: bool, column: bool| {
            if selected {
                set(col.head_sel);
                cr.rectangle(x, y, bw, bh);
                let _ = cr.fill();
                cr.set_source_rgb(ACCENT.0 * 0.85, ACCENT.1 * 0.85, ACCENT.2 * 0.85);
                if column {
                    cr.rectangle(x, y + bh - 2.0, bw, 2.0);
                } else {
                    cr.rectangle(x + bw - 2.0, y, 2.0, bh);
                }
                let _ = cr.fill();
            }
            let layout = area.create_pango_layout(Some(&label));
            layout.set_font_description(Some(if selected { &fd_head_sel } else { &fd_head }));
            let (tw, th) = layout.pixel_size();
            set(if selected { col.ink } else { col.muted });
            cr.move_to(x + (bw - tw as f64) / 2.0, y + (bh - th as f64) / 2.0);
            pangocairo::functions::show_layout(cr, &layout);
        };
        cr.save().ok();
        cr.rectangle(HEAD_W, 0.0, w, HEAD_H);
        cr.clip();
        for c in first_c..last_c {
            header(column_name(c), x_of(c), 0.0, cw, HEAD_H, (c1..=c2).contains(&c), true);
        }
        cr.restore().ok();
        cr.save().ok();
        cr.rectangle(0.0, HEAD_H, HEAD_W, h);
        cr.clip();
        for r in first_r..last_r {
            header((r + 1).to_string(), 0.0, y_of(r), HEAD_W, rh, (r1..=r2).contains(&r), false);
        }
        cr.restore().ok();
        set(col.line);
        cr.set_line_width(1.0);
        cr.move_to(0.0, HEAD_H - 0.5);
        cr.line_to(w, HEAD_H - 0.5);
        cr.move_to(HEAD_W - 0.5, 0.0);
        cr.line_to(HEAD_W - 0.5, h);
        let _ = cr.stroke();
    }
}
