//! The cell grid. Only the visible cells are drawn, so very large sheets stay
//! fast. Column and row headers stay in place while the cells scroll.
//!
//! Type to fill a cell (Enter, Tab or an arrow key keeps it, Esc cancels),
//! F2 or a double-click edits what is there, Delete clears, Ctrl+Z undoes.
//! While typing a formula, clicking or dragging over cells puts their
//! reference into it.

use crate::theme;
use exam_core::{
    column_name,
    edit::{self, Edit, History},
    formula, range_name, Borders, Cell, HAlign, Line, LineKind, Sheet, Style, Underline, VAlign, Value, Workbook,
};
use gtk::{gdk, glib, pango, prelude::*};
use std::{cell::RefCell, rc::Rc};

const COLS: usize = 16_384;
const ROWS: usize = 1_048_576;
const COL_W: f64 = 90.0;
const ROW_H: f64 = 24.0;
const HEAD_W: f64 = 48.0;
const HEAD_H: f64 = 24.0;
/// Pixels per point of row height at zoom 1 (a 15 pt row is 24 px).
const PX_PER_PT: f64 = ROW_H / exam_core::DEFAULT_ROW_HEIGHT;
/// Pixels per point of font size at zoom 1 (11 pt text is 13 px).
pub(crate) const FONT_PX_PER_PT: f64 = 13.0 / exam_core::DEFAULT_FONT_SIZE;
/// Space between the text and the edge of its cell, at zoom 1.
const PAD: f64 = 6.0;
/// Formatting a bigger selection (such as the whole sheet) changes only
/// the cells that already exist.
const MAX_FORMAT_CELLS: usize = 200_000;

/// Distance in pixels from the start of the sheet to row or column `i`,
/// where `sizes` holds the ones (in points) that are not `base` pixels.
fn axis_start(sizes: &std::collections::BTreeMap<u32, f64>, base: f64, i: usize, zoom: f64) -> f64 {
    let base = base * zoom;
    let mut v = i as f64 * base;
    for &size in sizes.range(..i.min(u32::MAX as usize) as u32).map(|(_, h)| h) {
        v += size * PX_PER_PT * zoom - base;
    }
    v
}

/// The row or column at a distance in pixels from the start of the sheet.
fn axis_at(sizes: &std::collections::BTreeMap<u32, f64>, base: f64, pos: f64, zoom: f64, count: usize) -> usize {
    let base = base * zoom;
    let (mut start, mut i) = (0.0, 0usize);
    for (&k, &size) in sizes {
        let k = k as usize;
        let plain_end = start + (k - i) as f64 * base;
        if pos < plain_end {
            return i + ((pos - start) / base).max(0.0) as usize;
        }
        start = plain_end;
        let px = size * PX_PER_PT * zoom;
        if pos < start + px {
            return k;
        }
        start += px;
        i = k + 1;
    }
    (i + ((pos - start) / base).max(0.0) as usize).min(count - 1)
}

/// Height of a row in pixels.
fn row_px(sheet: &Sheet, r: usize, zoom: f64) -> f64 {
    sheet.row_height(r.min(u32::MAX as usize) as u32) * PX_PER_PT * zoom
}

/// Distance from the top of the sheet to the top of a row, in pixels.
fn row_top(sheet: &Sheet, r: usize, zoom: f64) -> f64 {
    axis_start(&sheet.row_heights, ROW_H, r, zoom)
}

/// The row at a distance from the top of the sheet.
fn row_at(sheet: &Sheet, y: f64, zoom: f64) -> usize {
    axis_at(&sheet.row_heights, ROW_H, y, zoom, ROWS)
}

/// Width of a column in pixels.
fn col_px(sheet: &Sheet, c: usize, zoom: f64) -> f64 {
    sheet.col_width(c.min(u32::MAX as usize) as u32) * PX_PER_PT * zoom
}

/// Distance from the left of the sheet to the left of a column, in pixels.
fn col_left(sheet: &Sheet, c: usize, zoom: f64) -> f64 {
    axis_start(&sheet.col_widths, COL_W, c, zoom)
}

/// The column at a distance from the left of the sheet.
fn col_at(sheet: &Sheet, x: f64, zoom: f64) -> usize {
    axis_at(&sheet.col_widths, COL_W, x, zoom, COLS)
}

pub(crate) fn rgb(c: u32) -> (f64, f64, f64) {
    (
        ((c >> 16) & 255) as f64 / 255.0,
        ((c >> 8) & 255) as f64 / 255.0,
        (c & 255) as f64 / 255.0,
    )
}

/// The font of a cell.
pub(crate) fn font_desc(st: &Style, zoom: f64) -> pango::FontDescription {
    let mut fd = pango::FontDescription::new();
    if let Some(f) = &st.font {
        fd.set_family(f);
    }
    fd.set_absolute_size(st.font_size() * FONT_PX_PER_PT * zoom * pango::SCALE as f64);
    if st.bold {
        fd.set_weight(pango::Weight::Bold);
    }
    if st.italic {
        fd.set_style(pango::Style::Italic);
    }
    fd
}

/// Underline and strikethrough of a cell.
pub(crate) fn text_attrs(st: &Style) -> pango::AttrList {
    let attrs = pango::AttrList::new();
    match st.underline {
        Underline::None => {}
        Underline::Single => attrs.insert(pango::AttrInt::new_underline(pango::Underline::Single)),
        Underline::Double => attrs.insert(pango::AttrInt::new_underline(pango::Underline::Double)),
    }
    if st.strike {
        attrs.insert(pango::AttrInt::new_strikethrough(true));
    }
    attrs
}

/// Where the text of a cell goes across it.
pub(crate) fn h_align(cell: &Cell) -> HAlign {
    match (cell.style.halign, &cell.value) {
        (HAlign::General, Value::Number(_)) => HAlign::Right,
        (HAlign::General, Value::Bool(_) | Value::Error(_)) => HAlign::Center,
        (HAlign::General, _) => HAlign::Left,
        (a, _) => a,
    }
}

/// Draw one side of a cell border from (x1, y1) to (x2, y2).
pub(crate) fn draw_line(cr: &gtk::cairo::Context, l: &Line, (x1, y1, x2, y2): (f64, f64, f64, f64), auto: (f64, f64, f64)) {
    let (r, g, b) = l.color.map(rgb).unwrap_or(auto);
    let horizontal = y1 == y2;
    let (width, alpha, dash): (f64, f64, &[f64]) = match l.kind {
        LineKind::Thin | LineKind::Double => (1.0, 1.0, &[]),
        LineKind::Hair => (1.0, 0.5, &[]),
        LineKind::Medium => (2.0, 1.0, &[]),
        LineKind::Thick => (3.0, 1.0, &[]),
        LineKind::Dashed => (1.0, 1.0, &[4.0, 2.0]),
        LineKind::Dotted => (1.0, 1.0, &[1.0, 2.0]),
    };
    cr.set_source_rgba(r, g, b, alpha);
    cr.set_line_width(width);
    cr.set_dash(dash, 0.0);
    // Sharp lines: odd widths sit on half pixels, like the grid lines.
    let snap = |v: f64| if width as i32 % 2 == 1 { v.round() - 0.5 } else { v.round() };
    let offsets: &[f64] = if l.kind == LineKind::Double { &[-1.0, 1.0] } else { &[0.0] };
    for o in offsets {
        if horizontal {
            let y = snap(y1) + o;
            cr.move_to(x1.round() - 1.0, y);
            cr.line_to(x2.round(), y);
        } else {
            let x = snap(x1) + o;
            cr.move_to(x, y1.round() - 1.0);
            cr.line_to(x, y2.round());
        }
        let _ = cr.stroke();
    }
    cr.set_dash(&[], 0.0);
}

/// How Paste Special puts copied cells down.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PasteMode {
    All,
    Values,
    Formulas,
    Formatting,
}

/// What the rest of the window needs after the selection changes.
pub struct SelectionInfo {
    pub name: String,
    pub content: String,
    pub count: usize,
    pub sum: f64,
    /// Formatting of the active cell, for the ribbon.
    pub style: Style,
}

/// How the cell editor was opened, as in Excel: by typing ("Enter" mode:
/// arrow keys keep the text and move on) or with F2 or a double-click
/// ("Edit" mode: arrow keys move inside the text).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Enter,
    Edit,
}

struct Editing {
    cell: (usize, usize),
    mode: Mode,
    original: String,
}

struct State {
    book: Rc<RefCell<Workbook>>,
    sheet: usize,
    anchor: (usize, usize),
    cursor: (usize, usize),
    zoom: f64,
    history: History,
    editing: Option<Editing>,
    /// A reference being pointed at with the mouse while typing a formula.
    point: Option<Point>,
    /// True while the grid changes the editor's text itself.
    programmatic: bool,
    clip: Option<Clip>,
    /// Formatting picked up by the Format Painter, put on the next selection.
    painter: Option<Style>,
    /// A column or row edge being dragged, and its size in points when the drag began.
    resizing: Option<(Edge, f64)>,
    /// Dragging over the column (true) or row (false) headers selects whole ones.
    header_drag: Option<bool>,
}

/// A reference put into a formula by clicking cells: where it is in the
/// editor's text (in characters) and which cells it names.
#[derive(Clone, Copy)]
struct Point {
    start: i32,
    len: i32,
    from: (usize, usize),
    to: (usize, usize),
    dragging: bool,
}

/// What was last copied in Exam, so pasting moves formulas the way Excel does.
struct Clip {
    text: String,
    origin: (usize, usize),
    cells: Vec<(usize, usize, Option<Cell>)>,
    cut: bool,
}

/// A list of listeners for one kind of event.
type Listeners<T> = RefCell<Vec<Box<T>>>;

/// Listeners, kept apart from `State` so they can call back into the grid.
#[derive(Default)]
struct Callbacks {
    select: Listeners<dyn Fn(&SelectionInfo)>,
    changed: Listeners<dyn Fn()>,
    edit_text: Listeners<dyn Fn(&str)>,
    message: Listeners<dyn Fn(&str)>,
    show_sheet: Listeners<dyn Fn(usize)>,
}

#[derive(Clone)]
pub struct GridView {
    pub widget: gtk::Grid,
    area: gtk::DrawingArea,
    editor: gtk::Entry,
    hadj: gtk::Adjustment,
    vadj: gtk::Adjustment,
    state: Rc<RefCell<State>>,
    callbacks: Rc<Callbacks>,
}

/// The right edge of a column or the bottom edge of a row, in the headers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Col(usize),
    Row(usize),
}

/// Time and cell of the last button press, to notice a double click.
type LastPress = Rc<std::cell::Cell<Option<(i64, (usize, usize))>>>;

struct Colors {
    view: (f64, f64, f64),
    head: (f64, f64, f64),
    head_sel: (f64, f64, f64),
    line: (f64, f64, f64),
    text: (f64, f64, f64),
    muted: (f64, f64, f64),
    ink: (f64, f64, f64),
    accent: (f64, f64, f64),
}

/// "#RRGGBB" as red, green, blue from 0 to 1.
fn hex(s: &str) -> (f64, f64, f64) {
    rgb(u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0))
}

/// Grid colours, with the accent colour chosen in File → Options.
fn colors(dark: bool) -> Colors {
    let (main, _, ink_light, ink_dark) = crate::settings::get().accent.colors();
    let accent = hex(main);
    let mix = |a: (f64, f64, f64), b: (f64, f64, f64), t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t);
    let mut c = base_colors(dark);
    c.accent = accent;
    c.ink = hex(if dark { ink_dark } else { ink_light });
    c.head_sel = mix(c.head, accent, if dark { 0.3 } else { 0.25 });
    c
}

fn base_colors(dark: bool) -> Colors {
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
            accent: h(0x3fde71),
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
            accent: h(0x3fde71),
        }
    }
}

/// True if the cell holds something (not only formatting).
fn filled(cell: &Cell) -> bool {
    cell.has_content()
}

impl GridView {
    pub fn new(book: Rc<RefCell<Workbook>>) -> GridView {
        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_focusable(true);
        area.add_css_class("cell-grid");
        let editor = gtk::Entry::new();
        editor.add_css_class("cell-editor");
        editor.set_halign(gtk::Align::Start);
        editor.set_valign(gtk::Align::Start);
        editor.set_has_frame(false);
        editor.set_visible(false);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&area));
        overlay.add_overlay(&editor);
        overlay.set_clip_overlay(&editor, true);

        let hadj = gtk::Adjustment::new(0.0, 0.0, COLS as f64 * COL_W, COL_W, COL_W * 5.0, 100.0);
        let vadj = gtk::Adjustment::new(0.0, 0.0, ROWS as f64 * ROW_H, ROW_H, ROW_H * 10.0, 100.0);
        let widget = gtk::Grid::new();
        widget.attach(&overlay, 0, 0, 1, 1);
        widget.attach(&gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&vadj)), 1, 0, 1, 1);
        widget.attach(&gtk::Scrollbar::new(gtk::Orientation::Horizontal, Some(&hadj)), 0, 1, 1, 1);

        let state = Rc::new(RefCell::new(State {
            book,
            sheet: 0,
            anchor: (1, 4),
            cursor: (1, 4),
            zoom: 1.0,
            history: History::default(),
            editing: None,
            point: None,
            programmatic: false,
            clip: None,
            painter: None,
            resizing: None,
            header_drag: None,
        }));
        let gv = GridView {
            widget,
            area: area.clone(),
            editor: editor.clone(),
            hadj: hadj.clone(),
            vadj: vadj.clone(),
            state,
            callbacks: Rc::new(Callbacks::default()),
        };

        let me = gv.clone();
        area.set_draw_func(move |a, cr, w, h| me.draw(a, cr, w as f64, h as f64));
        let me = gv.clone();
        area.connect_resize(move |_, w, h| me.update_pages(w as f64, h as f64));
        for adj in [&hadj, &vadj] {
            let me = gv.clone();
            adj.connect_value_changed(move |_| {
                me.area.queue_draw();
                me.place_editor();
            });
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

        // Click and drag to select; double-click to edit.
        let drag = gtk::GestureDrag::new();
        let me = gv.clone();
        // The drag gesture sees every press first, so a double-click is
        // recognised here: two presses on the same cell within the
        // desktop's double-click time.
        let last_press: LastPress = Rc::default();
        let last_edge: Rc<std::cell::Cell<Option<(i64, Edge)>>> = Rc::default();
        drag.connect_drag_begin(move |d, x, y| {
            let now = glib::monotonic_time();
            let limit = gtk::Settings::default().map_or(400, |s| s.gtk_double_click_time()) as i64 * 1000;
            // Header edges: drag to resize, double-click to fit the contents.
            if let Some(edge) = me.edge_at(x, y) {
                me.commit_edit();
                let double = matches!(last_edge.get(), Some((t, e)) if e == edge && now - t <= limit);
                last_edge.set(if double { None } else { Some((now, edge)) });
                if double {
                    me.autofit(edge);
                } else {
                    let size = me.with_sheet(|sh, _| match edge {
                        Edge::Col(c) => sh.col_width(c as u32),
                        Edge::Row(r) => sh.row_height(r as u32),
                    });
                    me.state.borrow_mut().resizing = Some((edge, size));
                }
                return;
            }
            // Headers: select whole columns or rows.
            if x < HEAD_W || y < HEAD_H {
                me.commit_edit();
                me.area.grab_focus();
                me.header_press(x, y, d.current_event_state().contains(gdk::ModifierType::SHIFT_MASK));
                return;
            }
            let Some(cell) = me.hit(x, y) else { return };
            let double = matches!(last_press.get(), Some((t, c)) if c == cell && now - t <= limit);
            last_press.set(if double { None } else { Some((now, cell)) });
            if double && !me.can_point() && !me.is_editing() && me.state.borrow().painter.is_none() {
                me.select(cell, cell);
                me.begin_edit(None, Mode::Edit);
                return;
            }
            if me.can_point() {
                me.point_at(cell, cell, true);
                return;
            }
            me.commit_edit();
            me.area.grab_focus();
            // Shift+click extends the selection from the active cell.
            if d.current_event_state().contains(gdk::ModifierType::SHIFT_MASK) {
                let anchor = me.state.borrow().anchor;
                me.select(anchor, cell);
            } else {
                me.select(cell, cell);
            }
        });
        let me = gv.clone();
        drag.connect_drag_update(move |d, ox, oy| {
            let resizing = me.state.borrow().resizing;
            if let Some((edge, start)) = resizing {
                let z = me.state.borrow().zoom;
                let delta = if matches!(edge, Edge::Col(_)) { ox } else { oy };
                me.resize(edge, start + delta / (PX_PER_PT * z));
                return;
            }
            let header = me.state.borrow().header_drag;
            if let (Some(column), Some((sx, sy))) = (header, d.start_point()) {
                me.header_extend(column, sx + ox, sy + oy);
                return;
            }
            if let Some((sx, sy)) = d.start_point() {
                if let Some(cell) = me.hit(sx + ox, sy + oy) {
                    let pointing = me.state.borrow().point.filter(|p| p.dragging);
                    if let Some(p) = pointing {
                        me.point_at(p.from, cell, true);
                    } else if !me.is_editing() {
                        let anchor = me.state.borrow().anchor;
                        me.select(anchor, cell);
                    }
                }
            }
        });
        let me = gv.clone();
        drag.connect_drag_end(move |_, _, _| {
            me.state.borrow_mut().header_drag = None;
            let resizing = me.state.borrow_mut().resizing.take();
            if let Some((edge, _)) = resizing {
                me.resized(edge);
                return;
            }
            if let Some(p) = me.state.borrow_mut().point.as_mut() {
                p.dragging = false;
            }
            let painter = me.state.borrow_mut().painter.take();
            if let Some(style) = painter {
                me.format_cells(move |st, _, _| *st = style.clone());
                me.message("Formatting painted.");
            }
        });
        area.add_controller(drag);

        // A resize pointer over the edges between headers.
        let motion = gtk::EventControllerMotion::new();
        let me = gv.clone();
        motion.connect_motion(move |_, x, y| {
            let name = match me.state.borrow().resizing.map(|r| r.0).or_else(|| me.edge_at(x, y)) {
                Some(Edge::Col(_)) => Some("col-resize"),
                Some(Edge::Row(_)) => Some("row-resize"),
                None => None,
            };
            me.area.set_cursor_from_name(name);
        });
        area.add_controller(motion);

        // Typed text goes through an input method, so Thai and other
        // keyboards and IBus/Fcitx input work. Typing starts the editor.
        let im = gtk::IMMulticontext::new();
        im.set_client_widget(Some(&area));
        let me = gv.clone();
        im.connect_commit(move |_, text| {
            if !text.chars().any(char::is_control) {
                me.begin_edit(Some(text), Mode::Enter);
            }
        });
        let focus = gtk::EventControllerFocus::new();
        let i = im.clone();
        focus.connect_enter(move |_| i.focus_in());
        let i = im.clone();
        focus.connect_leave(move |_| i.focus_out());
        area.add_controller(focus);

        let keys = gtk::EventControllerKey::new();
        keys.set_im_context(Some(&im));
        let me = gv.clone();
        keys.connect_key_pressed(move |_, key, _, mods| me.grid_key(key, mods));
        area.add_controller(keys);

        // The cell editor.
        let ekeys = gtk::EventControllerKey::new();
        ekeys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = gv.clone();
        ekeys.connect_key_pressed(move |_, key, _, mods| me.editor_key(key, mods));
        editor.add_controller(ekeys);
        let me = gv.clone();
        editor.connect_changed(move |e| {
            if !me.state.borrow().programmatic {
                me.state.borrow_mut().point = None;
            }
            if me.state.borrow().editing.is_some() {
                me.fit_editor();
                for f in me.callbacks.edit_text.borrow().iter() {
                    f(&e.text());
                }
            }
        });
        let efocus = gtk::EventControllerFocus::new();
        let me = gv.clone();
        efocus.connect_leave(move |_| {
            // Clicking somewhere else keeps what was typed, as in Excel.
            if me.state.borrow().editing.is_some() {
                glib::idle_add_local_once(glib::clone!(
                    #[strong]
                    me,
                    move || {
                        if !me.editor.has_focus() {
                            me.finish_edit(false);
                        }
                    }
                ));
            }
        });
        editor.add_controller(efocus);

        let a = area.clone();
        theme::on_change(move |_| a.queue_draw());
        gv
    }

    pub fn connect_selection_changed(&self, f: impl Fn(&SelectionInfo) + 'static) {
        f(&self.info());
        self.callbacks.select.borrow_mut().push(Box::new(f));
    }

    /// Called after every change to the cells (typing, Delete, paste, undo).
    pub fn connect_changed(&self, f: impl Fn() + 'static) {
        self.callbacks.changed.borrow_mut().push(Box::new(f));
    }

    /// Called while typing in a cell, with the text so far (for the formula bar).
    pub fn connect_edit_text(&self, f: impl Fn(&str) + 'static) {
        self.callbacks.edit_text.borrow_mut().push(Box::new(f));
    }

    /// Short messages for the status bar.
    pub fn connect_message(&self, f: impl Fn(&str) + 'static) {
        self.callbacks.message.borrow_mut().push(Box::new(f));
    }

    /// Asked to show another sheet (undo of a change on that sheet).
    pub fn connect_show_sheet(&self, f: impl Fn(usize) + 'static) {
        self.callbacks.show_sheet.borrow_mut().push(Box::new(f));
    }

    fn message(&self, text: &str) {
        for f in self.callbacks.message.borrow().iter() {
            f(text);
        }
    }

    fn emit_changed(&self) {
        for f in self.callbacks.changed.borrow().iter() {
            f();
        }
    }

    pub fn can_undo(&self) -> bool {
        self.state.borrow().history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.state.borrow().history.can_redo()
    }

    pub fn is_editing(&self) -> bool {
        self.state.borrow().editing.is_some()
    }

    pub fn set_zoom(&self, zoom: f64) {
        let (hf, vf) = {
            let z = self.state.borrow().zoom;
            (self.hadj.value() / z, self.vadj.value() / z)
        };
        self.state.borrow_mut().zoom = zoom;
        self.update_extent();
        self.update_pages(self.area.width() as f64, self.area.height() as f64);
        self.hadj.set_value(hf * zoom);
        self.vadj.set_value(vf * zoom);
        self.area.queue_draw();
        self.place_editor();
    }

    /// Select a cell or range by name, as typed in the name box ("C12",
    /// "B3:D5"). Returns false if the name is not a cell or range.
    pub fn go_to(&self, name: &str) -> bool {
        let (a, b) = name.split_once(':').unwrap_or((name, name));
        let ok = |n: &str| exam_core::parse_cell_name(n).filter(|&(c, r)| c < COLS && r < ROWS);
        match (ok(a), ok(b)) {
            (Some(a), Some(b)) => {
                self.commit_edit();
                self.select(a, b);
                self.scroll_to(a);
                self.area.grab_focus();
                true
            }
            _ => false,
        }
    }

    pub fn focus(&self) {
        if self.is_editing() {
            self.editor.grab_focus();
        } else {
            self.area.grab_focus();
        }
    }

    fn update_pages(&self, w: f64, h: f64) {
        self.hadj.set_page_size((w - HEAD_W).max(1.0));
        self.vadj.set_page_size((h - HEAD_H).max(1.0));
        self.hadj.set_page_increment((w - HEAD_W).max(1.0) * 0.9);
        self.vadj.set_page_increment((h - HEAD_H).max(1.0) * 0.9);
    }

    /// Height of a plain row at this zoom.
    fn row_h(&self) -> f64 {
        ROW_H * self.state.borrow().zoom
    }

    /// Left edge and width of a column, in pixels from the start of the sheet.
    fn col_span(&self, c: usize) -> (f64, f64) {
        self.with_sheet(|sh, z| (col_left(sh, c, z), col_px(sh, c, z)))
    }

    /// Run `f` with the sheet on show and the zoom.
    fn with_sheet<R>(&self, f: impl FnOnce(&Sheet, f64) -> R) -> R {
        let s = self.state.borrow();
        let book = s.book.borrow();
        let empty = Sheet::default();
        f(book.sheets.get(s.sheet).unwrap_or(&empty), s.zoom)
    }

    /// The scrollable height follows the row heights.
    fn update_extent(&self) {
        let (w, h) = self.with_sheet(|sh, z| (col_left(sh, COLS, z), row_top(sh, ROWS, z)));
        self.hadj.set_upper(w);
        self.vadj.set_upper(h);
    }

    fn hit(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        if x < HEAD_W || y < HEAD_H {
            return None;
        }
        let c = self.with_sheet(|sh, z| col_at(sh, x - HEAD_W + self.hadj.value(), z));
        let r = self.with_sheet(|sh, z| row_at(sh, y - HEAD_H + self.vadj.value(), z));
        Some((c.min(COLS - 1), r.min(ROWS - 1)))
    }

    fn scroll_to(&self, (c, r): (usize, usize)) {
        let (x, cw) = self.col_span(c);
        let (y, rh) = self.with_sheet(|sh, z| (row_top(sh, r, z), row_px(sh, r, z)));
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
        self.emit_selection();
    }

    fn emit_selection(&self) {
        let info = self.info();
        for f in self.callbacks.select.borrow().iter() {
            f(&info);
        }
    }

    /// (first column, first row, last column, last row) of the selection.
    fn selection(&self) -> (usize, usize, usize, usize) {
        let s = self.state.borrow();
        let (a, b) = (s.anchor, s.cursor);
        (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
    }

    fn info(&self) -> SelectionInfo {
        let s = self.state.borrow();
        let book = s.book.borrow();
        let (a, b) = (s.anchor, s.cursor);
        let (c1, c2, r1, r2) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
        let (mut count, mut sum) = (0, 0.0);
        let mut content = String::new();
        let mut style = Style::default();
        if let Some(sheet) = book.sheets.get(s.sheet) {
            for (_, cell) in cells_in(sheet, r1, r2, c1, c2) {
                if let Value::Number(n) = cell.value {
                    count += 1;
                    sum += n;
                }
            }
            if let Some(cell) = sheet.get(a.1 as u32, a.0 as u32) {
                content = edit::input_text(cell);
                style = cell.style.clone();
            }
        }
        SelectionInfo {
            name: range_name(a, b),
            content,
            count,
            sum,
            style,
        }
    }

    /// The header edge under the pointer, if it is within a few pixels of one.
    fn edge_at(&self, x: f64, y: f64) -> Option<Edge> {
        const NEAR: f64 = 4.0;
        if y < HEAD_H && x > HEAD_W {
            let sx = x - HEAD_W + self.hadj.value();
            let c = self.with_sheet(|sh, z| col_at(sh, sx, z));
            let (left, w) = self.col_span(c);
            if sx - left <= NEAR && c > 0 {
                return Some(Edge::Col(c - 1));
            }
            if left + w - sx <= NEAR {
                return Some(Edge::Col(c));
            }
        } else if x < HEAD_W && y > HEAD_H {
            let sy = y - HEAD_H + self.vadj.value();
            let (r, top, h) = self.with_sheet(|sh, z| {
                let r = row_at(sh, sy, z);
                (r, row_top(sh, r, z), row_px(sh, r, z))
            });
            if sy - top <= NEAR && r > 0 {
                return Some(Edge::Row(r - 1));
            }
            if top + h - sy <= NEAR {
                return Some(Edge::Row(r));
            }
        }
        None
    }

    /// Columns or rows that a resize changes: all selected whole columns
    /// (or rows) if the dragged one is among them, otherwise just that one.
    fn resize_targets(&self, edge: Edge) -> Vec<usize> {
        let (c1, r1, c2, r2) = self.selection();
        match edge {
            Edge::Col(c) if r1 == 0 && r2 == ROWS - 1 && (c1..=c2).contains(&c) => (c1..=c2).collect(),
            Edge::Row(r) if c1 == 0 && c2 == COLS - 1 && (r1..=r2).contains(&r) => (r1..=r2).collect(),
            Edge::Col(c) | Edge::Row(c) => vec![c],
        }
    }

    /// Set the width (points) of a column or height of a row, while dragging.
    fn resize(&self, edge: Edge, size: f64) {
        // Excel steps: widths in whole pixels, heights in 0.75 pt.
        let size = match edge {
            Edge::Col(_) => (size.max(2.0) / 0.75).round() * 0.75,
            Edge::Row(_) => (size.max(2.25) / 0.75).round() * 0.75,
        };
        let targets = self.resize_targets(edge);
        {
            let s = self.state.borrow();
            let mut book = s.book.borrow_mut();
            let Some(sheet) = book.sheets.get_mut(s.sheet) else { return };
            for i in targets {
                let i = i as u32;
                match edge {
                    Edge::Col(_) => {
                        if (size - exam_core::DEFAULT_COL_WIDTH).abs() < 0.01 {
                            sheet.col_widths.remove(&i);
                        } else {
                            sheet.col_widths.insert(i, size);
                        }
                    }
                    Edge::Row(_) => {
                        sheet.row_heights.insert(i, size);
                        sheet.manual_rows.insert(i);
                    }
                }
            }
        }
        self.update_extent();
        self.area.queue_draw();
        self.place_editor();
        let text = match edge {
            Edge::Col(_) => format!(
                "Width: {:.2} ({} pixels)",
                (size * 4.0 / 3.0 - 5.0) / 7.0,
                (size * 4.0 / 3.0).round()
            ),
            Edge::Row(_) => format!("Height: {size:.2} ({} pixels)", (size * 4.0 / 3.0).round()),
        };
        self.message(&text);
    }

    /// A resize ended: the workbook changed.
    fn resized(&self, _edge: Edge) {
        self.emit_changed();
    }

    /// Double-click on a header edge: fit the column to its widest text,
    /// or the row to its tallest text.
    fn autofit(&self, edge: Edge) {
        let targets = self.resize_targets(edge);
        match edge {
            Edge::Col(_) => {
                for c in targets {
                    let widest = self.with_sheet(|sh, _| {
                        let mut widest: f64 = 0.0;
                        for (&(_, cc), cell) in sh.cells.iter() {
                            if cc as usize != c || !cell.has_content() || cell.style.wrap {
                                continue;
                            }
                            let layout = self.area.create_pango_layout(Some(&cell.display().text));
                            layout.set_font_description(Some(&font_desc(&cell.style, 1.0)));
                            layout.set_attributes(Some(&text_attrs(&cell.style)));
                            let indent = cell.style.indent as f64 * 9.0;
                            widest = widest.max(layout.pixel_size().0 as f64 + 2.0 * PAD + indent + 2.0);
                        }
                        widest
                    });
                    let pt = if widest > 0.0 {
                        widest / PX_PER_PT
                    } else {
                        exam_core::DEFAULT_COL_WIDTH
                    };
                    self.resize(Edge::Col(c), pt);
                }
            }
            Edge::Row(_) => {
                {
                    let s = self.state.borrow();
                    let mut book = s.book.borrow_mut();
                    if let Some(sheet) = book.sheets.get_mut(s.sheet) {
                        for &r in &targets {
                            sheet.manual_rows.remove(&(r as u32));
                            sheet.row_heights.remove(&(r as u32));
                        }
                    }
                }
                for &r in &targets {
                    self.fit_rows(r, r);
                }
                self.update_extent();
                self.area.queue_draw();
                self.place_editor();
            }
        }
        self.emit_changed();
    }

    /// A press on the headers: select a whole column, a whole row, or (in
    /// the corner) everything.
    fn header_press(&self, x: f64, y: f64, shift: bool) {
        let column = y < HEAD_H;
        if x < HEAD_W && y < HEAD_H {
            self.select((0, 0), (COLS - 1, ROWS - 1));
            return;
        }
        self.state.borrow_mut().header_drag = Some(column);
        let at = self.header_index(column, x, y);
        let anchor = self.state.borrow().anchor;
        if column {
            let from = if shift { anchor.0 } else { at };
            self.select((from, 0), (at, ROWS - 1));
        } else {
            let from = if shift { anchor.1 } else { at };
            self.select((0, from), (COLS - 1, at));
        }
    }

    fn header_index(&self, column: bool, x: f64, y: f64) -> usize {
        self.with_sheet(|sh, z| {
            if column {
                col_at(sh, (x - HEAD_W).max(0.0) + self.hadj.value(), z)
            } else {
                row_at(sh, (y - HEAD_H).max(0.0) + self.vadj.value(), z)
            }
        })
    }

    fn header_extend(&self, column: bool, x: f64, y: f64) {
        let at = self.header_index(column, x, y);
        let anchor = self.state.borrow().anchor;
        if column {
            self.select(anchor, (at, ROWS - 1));
        } else {
            self.select(anchor, (COLS - 1, at));
        }
    }

    /// The sheet on screen (0-based).
    pub fn sheet_index(&self) -> usize {
        self.state.borrow().sheet
    }

    /// Show another sheet of the workbook.
    pub fn show_sheet(&self, index: usize) {
        self.commit_edit();
        self.state.borrow_mut().sheet = index;
        self.fit_rows(0, ROWS - 1);
        self.select((0, 0), (0, 0));
        self.hadj.set_value(0.0);
        self.vadj.set_value(0.0);
    }

    /// Call after the workbook was replaced (New, Open): back to the first
    /// sheet, cell A1, and nothing to undo.
    pub fn reload(&self) {
        {
            let mut s = self.state.borrow_mut();
            s.editing = None;
            s.history.clear();
        }
        self.editor.set_visible(false);
        self.show_sheet(0);
    }

    // ----- Keyboard -------------------------------------------------------

    fn grid_key(&self, key: gdk::Key, mods: gdk::ModifierType) -> glib::Propagation {
        let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
        let alt = mods.contains(gdk::ModifierType::ALT_MASK);
        if alt {
            if key == gdk::Key::equal {
                self.auto_function("SUM");
                return glib::Propagation::Stop;
            }
            return glib::Propagation::Proceed;
        }
        if ctrl {
            let lower = key.to_lower();
            match lower {
                gdk::Key::z if shift => self.redo(),
                gdk::Key::z => self.undo(),
                gdk::Key::y => self.redo(),
                gdk::Key::c => self.copy(false),
                gdk::Key::x => self.copy(true),
                gdk::Key::v => self.paste(),
                gdk::Key::b => self.toggle_style(|s| s.bold, |s, on| s.bold = on),
                gdk::Key::i => self.toggle_style(|s| s.italic, |s, on| s.italic = on),
                gdk::Key::u => self.toggle_style(
                    |s| s.underline != Underline::None,
                    |s, on| s.underline = if on { Underline::Single } else { Underline::None },
                ),
                gdk::Key::_5 => self.toggle_style(|s| s.strike, |s, on| s.strike = on),
                gdk::Key::a => self.select((0, 0), (COLS - 1, ROWS - 1)),
                gdk::Key::Home => self.move_to((0, 0), shift),
                gdk::Key::End => {
                    let end = self.used_end();
                    self.move_to(end, shift);
                }
                gdk::Key::Left | gdk::Key::Right | gdk::Key::Up | gdk::Key::Down => {
                    let from = self.moving_end(shift);
                    let to = self.edge(from, key);
                    self.move_to(to, shift);
                }
                _ => return glib::Propagation::Proceed,
            }
            return glib::Propagation::Stop;
        }
        match key {
            gdk::Key::Escape if self.state.borrow().painter.is_some() => {
                self.state.borrow_mut().painter = None;
                self.message("Format Painter cancelled.");
            }
            gdk::Key::F2 => self.begin_edit(None, Mode::Edit),
            gdk::Key::Delete | gdk::Key::KP_Delete => self.clear_selection(),
            gdk::Key::BackSpace => self.begin_edit(Some(""), Mode::Enter),
            gdk::Key::Home => {
                let (_, r) = self.moving_end(shift);
                self.move_to((0, r), shift);
            }
            gdk::Key::Page_Up | gdk::Key::Page_Down => {
                let rh = self.row_h();
                let rows = ((self.vadj.page_size() / rh) as usize).max(1);
                // Rows that are taller than usual make a page a few rows shorter; good enough.
                let (c, r) = self.moving_end(shift);
                let r = if key == gdk::Key::Page_Up {
                    r.saturating_sub(rows)
                } else {
                    (r + rows).min(ROWS - 1)
                };
                self.vadj
                    .set_value(self.vadj.value() + if key == gdk::Key::Page_Up { -1.0 } else { 1.0 } * rows as f64 * rh);
                self.move_to((c, r), shift);
            }
            gdk::Key::Left | gdk::Key::Right | gdk::Key::Up | gdk::Key::Down => {
                let (c, r) = self.moving_end(shift);
                self.move_to(step((c, r), key), shift);
            }
            gdk::Key::Tab | gdk::Key::ISO_Left_Tab | gdk::Key::Return | gdk::Key::KP_Enter => self.advance(key, shift),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }

    /// Shift+key moves the far end of the range; other keys move the active cell.
    fn moving_end(&self, shift: bool) -> (usize, usize) {
        let s = self.state.borrow();
        if shift {
            s.cursor
        } else {
            s.anchor
        }
    }

    fn move_to(&self, to: (usize, usize), extend: bool) {
        if extend {
            let anchor = self.state.borrow().anchor;
            self.select(anchor, to);
        } else {
            self.select(to, to);
        }
        self.scroll_to(to);
    }

    /// Enter/Tab after a cell: down/right (Shift: up/left).
    fn advance(&self, key: gdk::Key, shift: bool) {
        let (c, r) = self.state.borrow().anchor;
        let next = match key {
            gdk::Key::Tab => ((c + 1).min(COLS - 1), r),
            gdk::Key::ISO_Left_Tab => (c.saturating_sub(1), r),
            _ if shift => (c, r.saturating_sub(1)),
            _ => (c, (r + 1).min(ROWS - 1)),
        };
        self.move_to(next, false);
    }

    /// Ctrl+arrow: to the edge of the block of filled cells, or to the next filled cell.
    fn edge(&self, (c, r): (usize, usize), key: gdk::Key) -> (usize, usize) {
        let s = self.state.borrow();
        let book = s.book.borrow();
        let Some(sheet) = book.sheets.get(s.sheet) else { return (c, r) };
        let vertical = matches!(key, gdk::Key::Up | gdk::Key::Down);
        let forward = matches!(key, gdk::Key::Down | gdk::Key::Right);
        // Positions of filled cells along this row or column.
        let line: std::collections::BTreeSet<usize> = sheet
            .cells
            .iter()
            .filter(|(_, cell)| filled(cell))
            .filter_map(|(&(rr, cc), _)| {
                if vertical {
                    (cc as usize == c).then_some(rr as usize)
                } else {
                    (rr as usize == r).then_some(cc as usize)
                }
            })
            .collect();
        let (pos, last) = if vertical { (r, ROWS - 1) } else { (c, COLS - 1) };
        let next = |p: usize| if forward { (p < last).then(|| p + 1) } else { p.checked_sub(1) };
        let to = match next(pos) {
            None => pos,
            Some(n) if line.contains(&pos) && line.contains(&n) => {
                // Inside a block: go to its last cell.
                let mut p = n;
                while let Some(q) = next(p).filter(|q| line.contains(q)) {
                    p = q;
                }
                p
            }
            Some(_) => {
                // Jump to the next filled cell, or to the edge of the sheet.
                let found = if forward {
                    line.range(pos + 1..).next().copied()
                } else {
                    line.range(..pos).next_back().copied()
                };
                found.unwrap_or(if forward { last } else { 0 })
            }
        };
        if vertical {
            (c, to)
        } else {
            (to, r)
        }
    }

    /// The last row and column with something in them (Ctrl+End).
    fn used_end(&self) -> (usize, usize) {
        let s = self.state.borrow();
        let book = s.book.borrow();
        let mut end = (0, 0);
        if let Some(sheet) = book.sheets.get(s.sheet) {
            for (&(r, c), cell) in &sheet.cells {
                if filled(cell) {
                    end = (end.0.max(c as usize), end.1.max(r as usize));
                }
            }
        }
        end
    }

    // ----- Editing --------------------------------------------------------

    /// Open the cell editor on the active cell. With `initial`, typing replaces
    /// what is there; without, the cell's content is edited.
    pub fn begin_edit(&self, initial: Option<&str>, mode: Mode) {
        if self.is_editing() {
            return;
        }
        let (cell, original) = {
            let s = self.state.borrow();
            let book = s.book.borrow();
            let text = book
                .sheets
                .get(s.sheet)
                .and_then(|sh| sh.get(s.anchor.1 as u32, s.anchor.0 as u32))
                .map(edit::input_text)
                .unwrap_or_default();
            (s.anchor, text)
        };
        // Editing one cell of a range: the range goes, as in Excel.
        self.select(cell, cell);
        self.scroll_to(cell);
        let text = initial.map(str::to_string).unwrap_or_else(|| original.clone());
        self.state.borrow_mut().editing = Some(Editing { cell, mode, original });
        self.editor.set_text(&text);
        self.place_editor();
        self.editor.set_visible(true);
        self.editor.grab_focus();
        self.editor.set_position(-1);
        self.editor.select_region(-1, -1);
        for f in self.callbacks.edit_text.borrow().iter() {
            f(&text);
        }
        self.area.queue_draw();
    }

    fn editor_key(&self, key: gdk::Key, mods: gdk::ModifierType) -> glib::Propagation {
        let Some(mode) = self.state.borrow().editing.as_ref().map(|e| e.mode) else {
            return glib::Propagation::Proceed;
        };
        let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
        match key {
            gdk::Key::Escape => self.cancel_edit(),
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::Tab | gdk::Key::ISO_Left_Tab => {
                if self.try_finish_edit() {
                    self.advance(key, shift);
                }
            }
            gdk::Key::F2 => {
                // Switch between Enter and Edit mode, as in Excel.
                if let Some(e) = self.state.borrow_mut().editing.as_mut() {
                    e.mode = if e.mode == Mode::Enter { Mode::Edit } else { Mode::Enter };
                }
            }
            gdk::Key::Left | gdk::Key::Right | gdk::Key::Up | gdk::Key::Down if mode == Mode::Enter && !ctrl => {
                if self.try_finish_edit() {
                    let (c, r) = self.state.borrow().anchor;
                    self.move_to(step((c, r), key), false);
                }
            }
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }

    /// Keep what was typed (a formula with a mistake is kept too, showing
    /// #NAME?). Returns false if nothing was being edited.
    pub fn commit_edit(&self) -> bool {
        self.finish_edit(true)
    }

    /// Enter or Tab: keep what was typed, but stay in the cell if a formula
    /// has a mistake, and say what it is. Returns true if the edit is done.
    fn try_finish_edit(&self) -> bool {
        if let Err(m) = check_formula(&self.editor.text()) {
            self.message(&format!("This formula has a mistake: {m}"));
            return false;
        }
        self.finish_edit(true);
        true
    }

    fn finish_edit(&self, refocus: bool) -> bool {
        let Some(editing) = self.state.borrow_mut().editing.take() else {
            return false;
        };
        self.state.borrow_mut().point = None;
        let text = self.editor.text().to_string();
        self.editor.set_visible(false);
        if refocus {
            self.area.grab_focus();
        }
        if text != editing.original {
            self.write_input(editing.cell, &text);
        } else {
            self.emit_selection();
        }
        self.area.queue_draw();
        true
    }

    pub fn cancel_edit(&self) {
        self.state.borrow_mut().point = None;
        if self.state.borrow_mut().editing.take().is_some() {
            self.editor.set_visible(false);
            self.area.grab_focus();
            self.emit_selection();
            self.area.queue_draw();
        }
    }

    /// Put `text` into the active cell (from the formula bar). Returns false,
    /// changing nothing, if it is a formula with a mistake.
    pub fn set_active_input(&self, text: &str) -> bool {
        if let Err(m) = check_formula(text) {
            self.message(&format!("This formula has a mistake: {m}"));
            return false;
        }
        self.cancel_edit();
        let cell = self.state.borrow().anchor;
        self.write_input(cell, text);
        true
    }

    fn write_input(&self, (c, r): (usize, usize), text: &str) {
        let edit = {
            let s = self.state.borrow();
            let mut book = s.book.borrow_mut();
            let old = book.sheets.get(s.sheet).and_then(|sh| sh.get(r as u32, c as u32).cloned());
            let new = edit::cell_from_input(old.as_ref(), text);
            book.set_cells(s.sheet, vec![(r as u32, c as u32, new)])
        };
        self.push(edit);
        self.explain_result((c, r), text);
    }

    /// After a formula is entered: say why it shows an error Exam caused.
    fn explain_result(&self, (c, r): (usize, usize), text: &str) {
        let edit::Input::Formula(f) = edit::parse_input(text) else { return };
        let value = {
            let s = self.state.borrow();
            let book = s.book.borrow();
            book.sheets
                .get(s.sheet)
                .and_then(|sh| sh.get(r as u32, c as u32))
                .map(|c| c.value.clone())
        };
        let unknown = formula::parse(&formula::complete(&f))
            .map(|e| formula::unknown_functions(&e))
            .unwrap_or_default();
        if !unknown.is_empty() {
            self.message(&format!(
                "Exam can't calculate {} yet, so the cell shows #NAME?. The formula is kept, and Excel calculates it when it opens the file.",
                unknown.join(", ")
            ));
        } else if value == Some(Value::Error(formula::CIRCULAR.into())) {
            self.message("This formula refers to its own cell, directly or through other cells (a circular reference).");
        }
    }

    // ----- Pointing at cells while typing a formula -------------------------

    /// True if a click now should put a reference into the formula being typed:
    /// the text is a formula and the caret is after an operator, a bracket or a
    /// comma, or right after a reference put in by clicking.
    fn can_point(&self) -> bool {
        if !self.is_editing() {
            return false;
        }
        let text = self.editor.text();
        if !text.starts_with('=') {
            return false;
        }
        let pos = self.editor.position();
        if let Some(p) = self.state.borrow().point {
            if p.start + p.len == pos {
                return true;
            }
        }
        let before: String = text.chars().take(pos.max(0) as usize).collect();
        before.trim_end().chars().last().is_some_and(|c| "=(,;+-*/^&<>:".contains(c))
    }

    /// Put the reference for `from`..`to` into the formula at the caret,
    /// replacing the one put in by the previous click.
    fn point_at(&self, from: (usize, usize), to: (usize, usize), dragging: bool) {
        let name = range_name(from, to);
        let previous = self.state.borrow().point;
        let mut start = self.editor.position();
        self.state.borrow_mut().programmatic = true;
        if let Some(p) = previous.filter(|p| p.start + p.len == start) {
            self.editor.delete_text(p.start, p.start + p.len);
            start = p.start;
        }
        let mut pos = start;
        self.editor.insert_text(&name, &mut pos);
        self.editor.set_position(pos);
        self.state.borrow_mut().programmatic = false;
        self.state.borrow_mut().point = Some(Point {
            start,
            len: name.chars().count() as i32,
            from,
            to,
            dragging,
        });
        self.editor.grab_focus_without_selecting();
        self.area.queue_draw();
    }

    /// AutoSum (Alt+=) and its menu: SUM, AVERAGE, COUNT, MAX or MIN of the
    /// numbers above the active cell (or to its left). With a range selected,
    /// the result goes under each column.
    pub fn auto_function(&self, func: &str) {
        self.commit_edit();
        let (c1, r1, c2, r2) = self.selection();
        let sheet_cells = {
            let s = self.state.borrow();
            let book = s.book.borrow();
            book.sheets.get(s.sheet).cloned().unwrap_or_default()
        };
        let is_number =
            |c: usize, r: usize| matches!(sheet_cells.get(r as u32, c as u32), Some(cell) if matches!(cell.value, Value::Number(_)));
        if c1 != c2 || r1 != r2 {
            if r2 + 1 >= ROWS {
                return;
            }
            let cells: Vec<_> = (c1..=c2)
                .filter(|&c| (r1..=r2).any(|r| is_number(c, r)))
                .map(|c| {
                    let text = format!("={func}({})", range_name((c, r1), (c, r2)));
                    (
                        r2 as u32 + 1,
                        c as u32,
                        edit::cell_from_input(sheet_cells.get(r2 as u32 + 1, c as u32), &text),
                    )
                })
                .collect();
            let edit = {
                let s = self.state.borrow();
                let mut book = s.book.borrow_mut();
                book.set_cells(s.sheet, cells)
            };
            self.push(edit);
            return;
        }
        let (c, r) = (c1, r1);
        // The block of numbers right above, or else right to the left.
        let mut top = r;
        while top > 0 && is_number(c, top - 1) {
            top -= 1;
        }
        let range = if top < r {
            Some(((c, top), (c, r - 1)))
        } else {
            let mut left = c;
            while left > 0 && is_number(left - 1, r) {
                left -= 1;
            }
            (left < c).then(|| ((left, r), (c - 1, r)))
        };
        let prefix = format!("={func}(");
        self.begin_edit(Some(&prefix), Mode::Edit);
        if let Some((from, to)) = range {
            self.point_at(from, to, false);
        }
        self.state.borrow_mut().programmatic = true;
        let mut pos = self.editor.position();
        self.editor.insert_text(")", &mut pos);
        self.state.borrow_mut().programmatic = false;
        self.message("Press Enter to keep the formula, or drag over other cells to change the range.");
    }

    fn push(&self, edit: Option<Edit>) {
        if let Some(e) = edit {
            if let Some((_, r1, _, r2)) = e.bounds() {
                self.fit_rows(r1 as usize, r2 as usize);
            }
            self.state.borrow_mut().history.push(e);
            self.area.queue_draw();
            self.emit_selection();
            self.emit_changed();
        } else {
            self.emit_selection();
        }
    }

    /// Delete: clear the selected cells (formatting stays).
    pub fn clear_selection(&self) {
        let (c1, r1, c2, r2) = self.selection();
        let edit = {
            let s = self.state.borrow();
            let mut book = s.book.borrow_mut();
            let Some(sheet) = book.sheets.get(s.sheet) else { return };
            let cells: Vec<_> = cells_in(sheet, r1, r2, c1, c2)
                .map(|((c, r), cell)| (r as u32, c as u32, edit::cleared(Some(cell))))
                .collect();
            book.set_cells(s.sheet, cells)
        };
        self.push(edit);
    }

    pub fn undo(&self) {
        if self.is_editing() {
            self.cancel_edit();
            return;
        }
        self.step_history(true);
    }

    pub fn redo(&self) {
        self.commit_edit();
        self.step_history(false);
    }

    fn step_history(&self, undo: bool) {
        let done = {
            let mut s = self.state.borrow_mut();
            let s = &mut *s;
            let mut book = s.book.borrow_mut();
            let e = if undo {
                s.history.undo(&mut book)
            } else {
                s.history.redo(&mut book)
            };
            e.map(|e| (e.sheet, e.bounds()))
        };
        let Some((sheet, bounds)) = done else {
            self.message(if undo { "Nothing to undo." } else { "Nothing to redo." });
            return;
        };
        if sheet != self.state.borrow().sheet {
            for f in self.callbacks.show_sheet.borrow().iter() {
                f(sheet);
            }
        }
        if let Some((c1, r1, c2, r2)) = bounds {
            let (a, b) = ((c1 as usize, r1 as usize), (c2 as usize, r2 as usize));
            self.fit_rows(a.1, b.1);
            self.select(a, b);
            self.scroll_to(a);
        }
        self.area.queue_draw();
        self.emit_changed();
    }

    // ----- Clipboard ------------------------------------------------------

    /// Ctrl+C / Ctrl+X: copy the selection as tab-separated text, which other
    /// spreadsheets and text editors understand. Cut clears the cells right away.
    pub fn copy(&self, cut: bool) {
        let (c1, r1, c2, r2) = self.selection();
        let end = self.used_end();
        // Copying a whole sheet copies only the part that has something in it.
        let (c2, r2) = (c2.min(end.0.max(c1)), r2.min(end.1.max(r1)));
        let text = {
            let s = self.state.borrow();
            let book = s.book.borrow();
            match book.sheets.get(s.sheet) {
                Some(sheet) => edit::to_tsv(sheet, c1 as u32, r1 as u32, c2 as u32, r2 as u32),
                None => return,
            }
        };
        self.area.clipboard().set_text(&text);
        let cells = {
            let s = self.state.borrow();
            let book = s.book.borrow();
            let mut v = Vec::new();
            if let Some(sheet) = book.sheets.get(s.sheet) {
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        v.push((c - c1, r - r1, sheet.get(r as u32, c as u32).cloned()));
                    }
                }
            }
            v
        };
        self.state.borrow_mut().clip = Some(Clip {
            text: text.clone(),
            origin: (c1, r1),
            cells,
            cut,
        });
        let n = (c2 - c1 + 1) * (r2 - r1 + 1);
        if cut {
            self.clear_selection();
            self.message(&format!("Cut {n} cell(s). Paste with Ctrl+V."));
        } else {
            self.message(&format!("Copied {n} cell(s)."));
        }
    }

    /// Ctrl+V: paste text, filling cells from the top-left of the selection.
    pub fn paste(&self) {
        self.paste_special(PasteMode::All);
    }

    /// Paste only values, only formulas or only formatting of cells copied
    /// in Exam (text from other apps is pasted as values).
    pub fn paste_special(&self, mode: PasteMode) {
        let clipboard = self.area.clipboard();
        let me = self.clone();
        glib::spawn_future_local(async move {
            let text = match clipboard.read_text_future().await {
                Ok(Some(t)) => t.to_string(),
                _ => {
                    me.message("There is no text to paste.");
                    return;
                }
            };
            let (c1, r1, _, _) = me.selection();
            if me.paste_own(&text, (c1, r1), mode) {
                return;
            }
            if mode == PasteMode::Formatting {
                me.message("Copy cells in Exam first to paste their formatting.");
                return;
            }
            let rows = edit::from_tsv(&text);
            if rows.is_empty() {
                return;
            }
            let edit = {
                let s = me.state.borrow();
                let mut book = s.book.borrow_mut();
                let Some(sheet) = book.sheets.get(s.sheet) else { return };
                let mut cells = Vec::new();
                for (dr, row) in rows.iter().enumerate() {
                    for (dc, text) in row.iter().enumerate() {
                        let (c, r) = (c1 + dc, r1 + dr);
                        if c >= COLS || r >= ROWS {
                            continue;
                        }
                        let old = sheet.get(r as u32, c as u32);
                        cells.push((r as u32, c as u32, edit::cell_from_input(old, text)));
                    }
                }
                book.set_cells(s.sheet, cells)
            };
            let w = rows.iter().map(Vec::len).max().unwrap_or(1);
            let end = ((c1 + w - 1).min(COLS - 1), (r1 + rows.len() - 1).min(ROWS - 1));
            me.push(edit);
            me.select((c1, r1), end);
        });
    }

    /// Paste cells copied in Exam: formulas move with the cells (copy) or stay
    /// as they were (cut), and formatting comes along.
    fn paste_own(&self, text: &str, (c1, r1): (usize, usize), mode: PasteMode) -> bool {
        let edit = {
            let s = self.state.borrow();
            let Some(clip) = s.clip.as_ref().filter(|c| c.text == text) else {
                return false;
            };
            let Some(sheet) = s.book.borrow().sheets.get(s.sheet).cloned() else {
                return false;
            };
            let (dc, dr) = (c1 as i64 - clip.origin.0 as i64, r1 as i64 - clip.origin.1 as i64);
            let cells: Vec<_> = clip
                .cells
                .iter()
                .filter(|(x, y, _)| c1 + x < COLS && r1 + y < ROWS)
                .map(|(x, y, cell)| {
                    let (r, c) = ((r1 + y) as u32, (c1 + x) as u32);
                    let mut from = cell.clone().map(|mut cell| {
                        if let (Some(f), false) = (&cell.formula, clip.cut) {
                            cell.formula = Some(formula::shift(f, dc, dr));
                        }
                        cell
                    });
                    let target = sheet.get(r, c);
                    if mode != PasteMode::All {
                        let mut out = target.cloned().unwrap_or_else(|| Cell::styled(Style::default()));
                        let src = from.clone().unwrap_or_else(|| Cell::styled(Style::default()));
                        match mode {
                            PasteMode::Formatting => out.style = src.style,
                            PasteMode::Values => {
                                out.value = src.value;
                                out.formula = None;
                            }
                            _ => {
                                out.value = src.value;
                                out.formula = src.formula;
                            }
                        }
                        from = (out.has_content() || out.style != Style::default()).then_some(out);
                    }
                    (r, c, from)
                })
                .collect();
            let w = clip.cells.iter().map(|c| c.0).max().unwrap_or(0);
            let h = clip.cells.iter().map(|c| c.1).max().unwrap_or(0);
            let mut book = s.book.borrow_mut();
            (book.set_cells(s.sheet, cells), ((c1 + w).min(COLS - 1), (r1 + h).min(ROWS - 1)))
        };
        let (edit, end) = edit;
        self.push(edit);
        self.select((c1, r1), end);
        true
    }

    // ----- Formatting -----------------------------------------------------

    /// The formatting of the active cell.
    pub fn active_style(&self) -> Style {
        let s = self.state.borrow();
        let book = s.book.borrow();
        let (c, r) = s.anchor;
        book.sheets
            .get(s.sheet)
            .and_then(|sh| sh.get(r as u32, c as u32))
            .map(|cell| cell.style.clone())
            .unwrap_or_default()
    }

    /// The value of the active cell, if it has one.
    pub fn active_value(&self) -> Option<Value> {
        let s = self.state.borrow();
        let book = s.book.borrow();
        let (c, r) = s.anchor;
        book.sheets
            .get(s.sheet)
            .and_then(|sh| sh.get(r as u32, c as u32))
            .map(|cell| cell.value.clone())
    }

    /// Change the formatting of the selected cells (one undo step). `f` gets
    /// each cell's style, its (column, row), and the selection as
    /// (first column, first row, last column, last row).
    pub fn format_cells(&self, f: impl Fn(&mut Style, (usize, usize), (usize, usize, usize, usize))) {
        self.commit_edit();
        let (c1, r1, c2, r2) = self.selection();
        let bounds = (c1, r1, c2, r2);
        let big = (c2 - c1 + 1).saturating_mul(r2 - r1 + 1) > MAX_FORMAT_CELLS;
        let edit = {
            let s = self.state.borrow();
            let mut book = s.book.borrow_mut();
            let Some(sheet) = book.sheets.get(s.sheet) else { return };
            let change = |old: Option<&Cell>, c: usize, r: usize| {
                let mut cell = old.cloned().unwrap_or_else(|| Cell::styled(Style::default()));
                f(&mut cell.style, (c, r), bounds);
                let keep = cell.has_content() || cell.style != Style::default();
                (r as u32, c as u32, keep.then_some(cell))
            };
            let cells: Vec<_> = if big {
                cells_in(sheet, r1, r2, c1, c2)
                    .map(|((c, r), cell)| change(Some(cell), c, r))
                    .collect()
            } else {
                (r1..=r2)
                    .flat_map(|r| (c1..=c2).map(move |c| (c, r)))
                    .map(|(c, r)| change(sheet.get(r as u32, c as u32), c, r))
                    .collect()
            };
            book.set_cells(s.sheet, cells)
        };
        self.push(edit);
        if big {
            self.message("The selection is very large, so only cells that already have something in them were formatted.");
        }
    }

    /// Bold, italic and the like: turn on for all selected cells, or off if
    /// the active cell has it already, as Excel does.
    pub fn toggle_style(&self, get: impl Fn(&Style) -> bool, set: impl Fn(&mut Style, bool)) {
        let on = !get(&self.active_style());
        self.format_cells(|st, _, _| set(st, on));
    }

    /// Borders, from the Borders menu.
    pub fn set_borders(&self, which: &str) {
        let thin = Some(Line::new(LineKind::Thin));
        let which = which.to_string();
        self.format_cells(move |st, (c, r), (c1, r1, c2, r2)| {
            let b = &mut st.borders;
            match which.as_str() {
                "Bottom Border" if r == r2 => b.bottom = thin,
                "Top Border" if r == r1 => b.top = thin,
                "Left Border" if c == c1 => b.left = thin,
                "Right Border" if c == c2 => b.right = thin,
                "No Border" => *b = Borders::default(),
                "All Borders" => {
                    *b = Borders {
                        top: thin,
                        bottom: thin,
                        left: thin,
                        right: thin,
                    }
                }
                "Outside Borders" | "Thick Box Border" => {
                    let l = if which == "Thick Box Border" {
                        Some(Line::new(LineKind::Thick))
                    } else {
                        thin
                    };
                    if r == r1 {
                        b.top = l;
                    }
                    if r == r2 {
                        b.bottom = l;
                    }
                    if c == c1 {
                        b.left = l;
                    }
                    if c == c2 {
                        b.right = l;
                    }
                }
                "Bottom Double Border" if r == r2 => b.bottom = Some(Line::new(LineKind::Double)),
                "Thick Bottom Border" if r == r2 => b.bottom = Some(Line::new(LineKind::Thick)),
                "Top and Bottom Border" => {
                    if r == r1 {
                        b.top = thin;
                    }
                    if r == r2 {
                        b.bottom = thin;
                    }
                }
                _ => {}
            }
        });
    }

    /// Clear All: content and formatting.
    pub fn clear_all(&self) {
        let (c1, r1, c2, r2) = self.selection();
        let edit = {
            let s = self.state.borrow();
            let mut book = s.book.borrow_mut();
            let Some(sheet) = book.sheets.get(s.sheet) else { return };
            let cells: Vec<_> = cells_in(sheet, r1, r2, c1, c2)
                .map(|((c, r), _)| (r as u32, c as u32, None))
                .collect();
            book.set_cells(s.sheet, cells)
        };
        self.push(edit);
    }

    /// Format Painter: pick up the active cell's formatting; the next cells
    /// selected get it.
    pub fn start_format_painter(&self) {
        self.commit_edit();
        let st = self.active_style();
        self.state.borrow_mut().painter = Some(st);
        self.area.grab_focus();
        self.message("Click or drag over the cells to paint the formatting on. Esc cancels.");
    }

    /// Make rows tall enough for their fonts and wrapped text, as Excel does.
    fn fit_rows(&self, r1: usize, r2: usize) {
        let changed = {
            let s = self.state.borrow();
            let mut book = s.book.borrow_mut();
            let Some(sheet) = book.sheets.get_mut(s.sheet) else { return };
            let (a, b) = (r1.min(u32::MAX as usize) as u32, r2.min(u32::MAX as usize) as u32);
            let mut rows: std::collections::BTreeSet<u32> = sheet.row_heights.range(a..=b).map(|(&r, _)| r).collect();
            rows.extend(sheet.cells.range((a, 0)..=(b, u32::MAX)).map(|(&(r, _), _)| r));
            let mut changed = false;
            for r in rows {
                // A height set by hand stays.
                if sheet.manual_rows.contains(&r) {
                    continue;
                }
                let mut px: f64 = 0.0;
                for (&(_, c), cell) in sheet.cells.range((r, 0)..=(r, u32::MAX)) {
                    let st = &cell.style;
                    if st.size.is_none() && st.font.is_none() && !st.wrap {
                        continue;
                    }
                    let text = cell.display().text;
                    let layout = self.area.create_pango_layout(Some(if text.is_empty() { "Ag" } else { &text }));
                    layout.set_font_description(Some(&font_desc(st, 1.0)));
                    if st.wrap && cell.has_content() {
                        let cw = col_px(sheet, c as usize, 1.0);
                        layout.set_width(((cw - 2.0 * PAD) * pango::SCALE as f64) as i32);
                        layout.set_wrap(pango::WrapMode::WordChar);
                    }
                    px = px.max(layout.pixel_size().1 as f64 + 8.0);
                }
                // Points, in steps of 0.75 as Excel uses.
                let pt = (px / PX_PER_PT / 0.75).ceil() * 0.75;
                let old = sheet.row_heights.get(&r).copied();
                let new = (pt > exam_core::DEFAULT_ROW_HEIGHT).then_some(pt);
                if old != new {
                    changed = true;
                    match new {
                        Some(h) => sheet.row_heights.insert(r, h),
                        None => sheet.row_heights.remove(&r),
                    };
                }
            }
            changed
        };
        if changed {
            self.update_extent();
            self.area.queue_draw();
            self.place_editor();
        }
    }

    // ----- Editor placement -----------------------------------------------

    fn place_editor(&self) {
        let Some(((c, r), style)) = ({
            let s = self.state.borrow();
            s.editing.as_ref().map(|e| {
                let book = s.book.borrow();
                let style = book
                    .sheets
                    .get(s.sheet)
                    .and_then(|sh| sh.get(e.cell.1 as u32, e.cell.0 as u32))
                    .map(|c| c.style.clone())
                    .unwrap_or_default();
                (e.cell, style)
            })
        }) else {
            return;
        };
        let (left, cw) = self.col_span(c);
        let (top, rh) = self.with_sheet(|sh, z| (row_top(sh, r, z), row_px(sh, r, z)));
        let x = HEAD_W + left - self.hadj.value();
        let y = HEAD_H + top - self.vadj.value();
        let z = self.state.borrow().zoom;
        let attrs = text_attrs(&style);
        attrs.insert(pango::AttrFontDesc::new(&font_desc(&style, z)));
        self.editor.set_attributes(&attrs);
        // Hide it while its cell is scrolled out of view.
        let visible = x + cw > HEAD_W && y + rh > HEAD_H;
        self.editor.set_opacity(if visible { 1.0 } else { 0.0 });
        self.editor.set_margin_start(x.max(0.0) as i32);
        self.editor.set_margin_top(y.max(0.0) as i32);
        self.fit_editor();
    }

    /// Grow the editor with its text, up to the right edge of the grid.
    fn fit_editor(&self) {
        let Some(c) = self.state.borrow().editing.as_ref().map(|e| e.cell.0) else {
            return;
        };
        let Some(r) = self.state.borrow().editing.as_ref().map(|e| e.cell.1) else {
            return;
        };
        let (left, cw) = self.col_span(c);
        let rh = self.with_sheet(|sh, z| row_px(sh, r, z));
        let x = HEAD_W + left - self.hadj.value();
        let layout = self.editor.create_pango_layout(Some(&self.editor.text()));
        layout.set_attributes(self.editor.attributes().as_ref());
        let text_w = layout.pixel_size().0 as f64 + 16.0;
        let max_w = (self.area.width() as f64 - x).max(cw);
        let w = text_w.max(cw + 1.0).min(max_w);
        self.editor.set_size_request(w as i32, rh as i32 + 1);
    }

    fn draw(&self, area: &gtk::DrawingArea, cr: &gtk::cairo::Context, w: f64, h: f64) {
        let s = self.state.borrow();
        let dark = theme::is_dark();
        let col = colors(dark);
        let z = s.zoom;
        let (ox, oy) = (self.hadj.value(), self.vadj.value());
        let book = s.book.borrow();
        let empty = Sheet::default();
        let sheet = book.sheets.get(s.sheet).unwrap_or(&empty);
        // Columns on screen: (left on screen, width).
        let first_c = col_at(sheet, ox, z);
        let mut cols = Vec::new();
        let mut x = HEAD_W + col_left(sheet, first_c, z) - ox;
        let mut c = first_c;
        while c < COLS && x < w {
            let cw = col_px(sheet, c, z);
            cols.push((x, cw));
            x += cw;
            c += 1;
        }
        let last_c = c;
        // Rows on screen: (row, top on screen, height).
        let first_r = row_at(sheet, oy, z);
        let mut rows = Vec::new();
        let mut y = HEAD_H + row_top(sheet, first_r, z) - oy;
        let mut r = first_r;
        while r < ROWS && y < h {
            let rh = row_px(sheet, r, z);
            rows.push((r, y, rh));
            y += rh;
            r += 1;
        }
        let last_r = r;
        let x_of = |c: usize| match c.checked_sub(first_c).and_then(|i| cols.get(i)) {
            Some(&(x, _)) => x,
            None => HEAD_W + col_left(sheet, c, z) - ox,
        };
        let cw_of = |c: usize| col_px(sheet, c, z);
        // Width from the left of column `c1` to the right of `c2`.
        let width = |c1: usize, c2: usize| x_of(c2) + cw_of(c2) - x_of(c1);
        let y_of = |r: usize| match r.checked_sub(first_r).and_then(|i| rows.get(i)) {
            Some(&(_, y, _)) => y,
            None => HEAD_H + row_top(sheet, r, z) - oy,
        };
        let rh_of = |r: usize| row_px(sheet, r, z);
        let (a, b) = (s.anchor, s.cursor);
        let (c1, c2, r1, r2) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
        let set = |c: (f64, f64, f64)| cr.set_source_rgb(c.0, c.1, c.2);
        // From the top of row `r1` to the bottom of row `r2`, clamped to the view.
        let span = |r1: usize, r2: usize| {
            let top = y_of(r1).max(-10.0);
            let bottom = if r2 + 1 >= last_r { h + 10.0 } else { y_of(r2) + rh_of(r2) };
            (top, (bottom - top).max(0.0))
        };

        set(col.view);
        let _ = cr.paint();

        let visible: Vec<_> = cells_in(sheet, first_r, last_r.saturating_sub(1), first_c, last_c.saturating_sub(1)).collect();
        // Cell background colours.
        for ((c, r), cell) in &visible {
            if let Some(fill) = cell.style.fill {
                let (fr, fg, fb) = rgb(fill);
                if dark {
                    // Keep the colour recognisable without glaring on a dark grid.
                    cr.set_source_rgba(fr, fg, fb, 0.35);
                } else {
                    cr.set_source_rgb(fr, fg, fb);
                }
                cr.rectangle(x_of(*c), y_of(*r), cw_of(*c), rh_of(*r));
                let _ = cr.fill();
            }
        }
        // Selection fill (not under the active cell).
        if c1 != c2 || r1 != r2 {
            let (sy, sh) = span(r1, r2);
            cr.set_source_rgba(col.accent.0, col.accent.1, col.accent.2, 0.20);
            cr.rectangle(x_of(c1), sy, width(c1, c2), sh);
            cr.rectangle(x_of(a.0), y_of(a.1), cw_of(a.0), rh_of(a.1));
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
        for &(_, ry, rh) in &rows {
            for yy in [ry, ry + rh] {
                let yy = yy.round() - 0.5;
                cr.move_to(HEAD_W, yy);
                cr.line_to(w, yy);
            }
        }
        let _ = cr.stroke();

        // Cell borders.
        let auto = if dark { col.text } else { (0.0, 0.0, 0.0) };
        for ((c, r), cell) in &visible {
            let bd = &cell.style.borders;
            if *bd == Borders::default() {
                continue;
            }
            let (x, y, rh, cw) = (x_of(*c), y_of(*r), rh_of(*r), cw_of(*c));
            let sides = [
                (bd.top, (x, y, x + cw, y)),
                (bd.bottom, (x, y + rh, x + cw, y + rh)),
                (bd.left, (x, y, x, y + rh)),
                (bd.right, (x + cw, y, x + cw, y + rh)),
            ];
            for (l, pos) in sides {
                if let Some(l) = l {
                    draw_line(cr, &l, pos, auto);
                }
            }
        }

        // Cell text.
        let pad = PAD * z;
        let editing = s.editing.as_ref().map(|e| e.cell);
        for (i, ((c, r), cell)) in visible.iter().enumerate() {
            if editing == Some((*c, *r)) || !cell.has_content() {
                continue;
            }
            let st = &cell.style;
            let shown = cell.display();
            if shown.text.is_empty() {
                continue;
            }
            let (x0, y0, rh, cw) = (x_of(*c), y_of(*r), rh_of(*r), cw_of(*c));
            let fd = font_desc(st, z);
            let attrs = text_attrs(st);
            let make = |t: &str| {
                let l = area.create_pango_layout(Some(t));
                l.set_font_description(Some(&fd));
                l.set_attributes(Some(&attrs));
                l
            };
            let number = matches!(cell.value, Value::Number(_));
            let align = h_align(cell);
            let indent = st.indent as f64 * 9.0 * z;
            let avail = cw - 2.0 * pad;
            let mut fill = shown.fill.filter(|_| !st.wrap);
            let layout = make(&shown.text);
            if st.wrap {
                layout.set_width(((avail - indent).max(1.0) * pango::SCALE as f64) as i32);
                layout.set_wrap(pango::WrapMode::WordChar);
                layout.set_alignment(match align {
                    HAlign::Center => pango::Alignment::Center,
                    HAlign::Right => pango::Alignment::Right,
                    _ => pango::Alignment::Left,
                });
            }
            let (mut tw, th) = layout.pixel_size();
            // A number too wide for its cell shows ####, as in Excel.
            if number && !st.wrap && tw as f64 > avail + 1.0 {
                let one = make("#").pixel_size().0.max(1) as f64;
                layout.set_text(&"#".repeat((avail / one).floor().max(1.0) as usize));
                tw = layout.pixel_size().0;
                fill = None;
            }
            let (tw, th) = (tw as f64, th as f64);
            let ty = match st.valign {
                VAlign::Top => y0 + 2.0 * z,
                VAlign::Middle => y0 + (rh - th) / 2.0,
                VAlign::Bottom => y0 + rh - th - ((ROW_H * z - th) / 2.0).max(2.0 * z),
            };
            // Text may run into empty cells to the right, as in Excel, up to
            // the next cell with something in it. Numbers stay inside.
            let spills = matches!(cell.value, Value::Text(_)) && align == HAlign::Left && !st.wrap;
            let clip_w = if spills {
                let next_x = visible[i + 1..]
                    .iter()
                    .take_while(|((_, nr), _)| nr == r)
                    .find(|(_, nc)| nc.has_content())
                    .map_or(w, |((nc, _), _)| x_of(*nc));
                (next_x - x0).max(cw)
            } else {
                cw
            };
            cr.save().ok();
            cr.rectangle(x0, y0, clip_w, rh);
            cr.clip();
            set(shown.color.or(st.color).map(rgb).unwrap_or(col.text));
            if let Some(at) = fill {
                // Accounting: the sign on the left, the number on the right.
                let (left, right) = shown.text.split_at(at);
                let l = make(left);
                cr.move_to(x0 + pad, ty);
                pangocairo::functions::show_layout(cr, &l);
                let rl = make(right);
                cr.move_to(x0 + cw - pad - rl.pixel_size().0 as f64, ty);
                pangocairo::functions::show_layout(cr, &rl);
            } else {
                let x = match (st.wrap, align) {
                    (true, _) | (false, HAlign::Left | HAlign::General) => x0 + pad + indent,
                    (false, HAlign::Center) => x0 + (cw - tw) / 2.0,
                    (false, HAlign::Right) => x0 + cw - pad - tw - indent,
                };
                cr.move_to(x, ty);
                pangocairo::functions::show_layout(cr, &layout);
            }
            cr.restore().ok();
        }

        // The cells being pointed at while typing a formula: a dashed border.
        if let Some(p) = s.point {
            let (pc1, pr1) = (p.from.0.min(p.to.0), p.from.1.min(p.to.1));
            let (pc2, pr2) = (p.from.0.max(p.to.0), p.from.1.max(p.to.1));
            let (py, ph) = span(pr1, pr2);
            cr.set_source_rgb(col.accent.0 * 0.7, col.accent.1 * 0.7, col.accent.2 * 0.7);
            cr.set_line_width(2.0);
            cr.set_dash(&[5.0, 3.0], 0.0);
            cr.rectangle(
                x_of(pc1).round() + 1.0,
                py.round() + 1.0,
                width(pc1, pc2).round() - 2.0,
                ph.round() - 2.0,
            );
            let _ = cr.stroke();
            cr.set_dash(&[], 0.0);
        }

        // Active cell border and fill handle.
        let (ay, bh) = span(r1, r2);
        let ax = x_of(c1);
        let bw = width(c1, c2);
        let ink = (col.accent.0 * 0.85, col.accent.1 * 0.85, col.accent.2 * 0.85);
        set(ink);
        cr.set_line_width(2.0);
        if s.painter.is_some() {
            cr.set_dash(&[4.0, 3.0], 0.0);
        }
        cr.rectangle(ax.round(), ay.round(), bw.round() - 1.0, bh.round() - 1.0);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
        let (hx, hy) = ((ax + bw).round() - 4.0, (ay + bh).round() - 4.0);
        set(col.view);
        cr.rectangle(hx - 1.0, hy - 1.0, 8.0, 8.0);
        let _ = cr.fill();
        set(ink);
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
                set(ink);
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
            header(column_name(c), x_of(c), 0.0, cw_of(c), HEAD_H, (c1..=c2).contains(&c), true);
        }
        cr.restore().ok();
        cr.save().ok();
        cr.rectangle(0.0, HEAD_H, HEAD_W, h);
        cr.clip();
        set(col.line);
        cr.set_line_width(1.0);
        for &(r, ry, rh) in &rows {
            header((r + 1).to_string(), 0.0, ry, HEAD_W, rh, (r1..=r2).contains(&r), false);
            set(col.line);
            let yy = (ry + rh).round() - 0.5;
            cr.move_to(0.0, yy);
            cr.line_to(HEAD_W, yy);
            let _ = cr.stroke();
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

/// Ok unless `text` is a formula that cannot be read (after the closing
/// brackets Excel would add); the error says what is wrong.
fn check_formula(text: &str) -> Result<(), String> {
    match edit::parse_input(text) {
        edit::Input::Formula(f) => formula::parse(&formula::complete(&f)).map(|_| ()),
        _ => Ok(()),
    }
}

/// The cell one step in the arrow's direction.
fn step((c, r): (usize, usize), key: gdk::Key) -> (usize, usize) {
    match key {
        gdk::Key::Left => (c.saturating_sub(1), r),
        gdk::Key::Right => ((c + 1).min(COLS - 1), r),
        gdk::Key::Up => (c, r.saturating_sub(1)),
        _ => (c, (r + 1).min(ROWS - 1)),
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
