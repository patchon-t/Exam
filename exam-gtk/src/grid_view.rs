//! The cell grid. Only the visible cells are drawn, so very large sheets stay
//! fast. Column and row headers stay in place while the cells scroll.
//!
//! It shows one sheet of the open workbook and lets you select cells; typing
//! and formulas come in steps 3 and 4.

use crate::theme;
use exam_core::{column_name, range_name, Cell, Sheet, Value, Workbook};
use gtk::{gdk, glib, pango, prelude::*};
use std::{cell::RefCell, rc::Rc};

const COLS: usize = 16_384;
const ROWS: usize = 1_048_576;
const COL_W: f64 = 90.0;
const ROW_H: f64 = 24.0;
const HEAD_W: f64 = 48.0;
const HEAD_H: f64 = 24.0;

/// What the rest of the window needs after the selection changes.
pub struct SelectionInfo {
    pub name: String,
    pub content: String,
    pub count: usize,
    pub sum: f64,
}

type SelectionCallback = Box<dyn Fn(&SelectionInfo)>;

struct State {
    book: Rc<RefCell<Workbook>>,
    sheet: usize,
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
    pub fn new(book: Rc<RefCell<Workbook>>) -> GridView {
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
            book,
            sheet: 0,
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
        match exam_core::parse_cell_name(name) {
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
        let book = s.book.borrow();
        let (a, b) = (s.anchor, s.cursor);
        let (c1, c2, r1, r2) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
        let (mut count, mut sum) = (0, 0.0);
        let mut content = String::new();
        if let Some(sheet) = book.sheets.get(s.sheet) {
            for (_, cell) in cells_in(sheet, r1, r2, c1, c2) {
                if let Value::Number(n) = cell.value {
                    count += 1;
                    sum += n;
                }
            }
            if let Some(cell) = sheet.get(a.1 as u32, a.0 as u32) {
                content = cell.formula.clone().unwrap_or_else(|| cell.value.raw());
            }
        }
        SelectionInfo {
            name: range_name(a, b),
            content,
            count,
            sum,
        }
    }

    /// Show another sheet of the workbook.
    pub fn show_sheet(&self, index: usize) {
        self.state.borrow_mut().sheet = index;
        self.select((0, 0), (0, 0));
        self.hadj.set_value(0.0);
        self.vadj.set_value(0.0);
    }

    /// Call after the workbook was replaced (New, Open): back to the first sheet, cell A1.
    pub fn reload(&self) {
        self.show_sheet(0);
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

        let book = s.book.borrow();
        let empty = Sheet::default();
        let sheet = book.sheets.get(s.sheet).unwrap_or(&empty);
        let visible: Vec<_> = cells_in(sheet, first_r, last_r.saturating_sub(1), first_c, last_c.saturating_sub(1)).collect();
        // Cell background colours from the file.
        for ((c, r), cell) in &visible {
            if let Some(rgb) = cell.fill {
                let (fr, fg, fb) = (
                    (rgb >> 16) as f64 / 255.0,
                    ((rgb >> 8) & 255) as f64 / 255.0,
                    (rgb & 255) as f64 / 255.0,
                );
                if theme::is_dark() {
                    // Keep the colour recognisable without glaring on a dark grid.
                    cr.set_source_rgba(fr, fg, fb, 0.35);
                } else {
                    cr.set_source_rgb(fr, fg, fb);
                }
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
        for (i, ((c, r), cell)) in visible.iter().enumerate() {
            let text = cell.value.display();
            if text.is_empty() {
                continue;
            }
            let right = matches!(cell.value, Value::Number(_));
            let center = matches!(cell.value, Value::Bool(_) | Value::Error(_));
            let layout = area.create_pango_layout(Some(&text));
            layout.set_font_description(Some(if cell.bold { &fd_bold } else { &fd }));
            let (tw, th) = layout.pixel_size();
            let x = if right {
                x_of(*c) + cw - pad - tw as f64
            } else if center {
                x_of(*c) + (cw - tw as f64) / 2.0
            } else {
                x_of(*c) + pad
            };
            let y = y_of(*r) + (rh - th as f64) / 2.0;
            cr.save().ok();
            // Text may run into empty cells to the right, as in Excel; numbers stay inside.
            // Text stops at the next filled cell in the same row.
            let next_x = match visible.get(i + 1) {
                Some(((nc, nr), _)) if nr == r => x_of(*nc),
                _ => w,
            };
            let spill = if right || center { cw } else { (next_x - x_of(*c)).max(cw) };
            cr.rectangle(x_of(*c), y_of(*r), spill, rh);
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

/// Cells in rows r1..=r2 and columns c1..=c2, as ((column, row), cell).
fn cells_in(sheet: &Sheet, r1: usize, r2: usize, c1: usize, c2: usize) -> impl Iterator<Item = ((usize, usize), &Cell)> {
    let (r1, r2) = (r1.min(u32::MAX as usize) as u32, r2.min(u32::MAX as usize) as u32);
    sheet
        .cells
        .range((r1, 0)..=(r2, u32::MAX))
        .filter(move |((_, c), _)| (*c as usize) >= c1 && (*c as usize) <= c2)
        .map(|((r, c), cell)| ((*c as usize, *r as usize), cell))
}
