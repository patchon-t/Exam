//! Printing one sheet: cells with their fonts, fills and borders, light
//! grid lines, all columns fitted to the page width, rows split over pages.

use crate::grid_view::{draw_line, font_desc, h_align, rgb, text_attrs, FONT_PX_PER_PT};
use exam_core::{HAlign, Sheet, VAlign};
use gtk::pango;
use std::cell::{Cell, RefCell};

/// Space between text and the cell edge, in points.
const PAD: f64 = 3.0;

pub struct Layout {
    sheet: Sheet,
    rows: u32,
    cols: u32,
    scale: Cell<f64>,
    /// First and last row of each page.
    pages: RefCell<Vec<(u32, u32)>>,
}

impl Layout {
    pub fn new(sheet: Sheet) -> Layout {
        let (mut rows, mut cols) = (1, 1);
        for &(r, c) in sheet.cells.keys() {
            rows = rows.max(r + 1);
            cols = cols.max(c + 1);
        }
        Layout {
            sheet,
            rows,
            cols,
            scale: Cell::new(1.0),
            pages: RefCell::new(Vec::new()),
        }
    }

    fn col_x(&self, c: u32) -> f64 {
        (0..c).map(|i| self.sheet.col_width(i)).sum()
    }

    /// Split the rows over pages of this size (points). Returns the page count.
    pub fn paginate(&self, width: f64, height: f64) -> i32 {
        let total_w = self.col_x(self.cols);
        let scale = (width / total_w).min(1.0);
        self.scale.set(scale);
        let mut pages = Vec::new();
        let (mut start, mut used) = (0, 0.0);
        for r in 0..self.rows {
            let h = self.sheet.row_height(r) * scale;
            if used + h > height && r > start {
                pages.push((start, r - 1));
                start = r;
                used = 0.0;
            }
            used += h;
        }
        pages.push((start, self.rows - 1));
        let n = pages.len() as i32;
        *self.pages.borrow_mut() = pages;
        n
    }

    pub fn draw_page(&self, ctx: &gtk::PrintContext, page: usize) {
        let Some(&(r1, r2)) = self.pages.borrow().get(page) else { return };
        let cr = ctx.cairo_context();
        let scale = self.scale.get();
        cr.scale(scale, scale);
        let total_w = self.col_x(self.cols);
        let xs: Vec<f64> = (0..=self.cols).map(|c| self.col_x(c)).collect();
        let mut ys = vec![0.0];
        for r in r1..=r2 {
            ys.push(ys.last().unwrap() + self.sheet.row_height(r));
        }
        let total_h = *ys.last().unwrap();

        // Fills.
        for r in r1..=r2 {
            for c in 0..self.cols {
                if let Some(fill) = self.sheet.get(r, c).and_then(|cell| cell.style.fill) {
                    let (red, g, b) = rgb(fill);
                    cr.set_source_rgb(red, g, b);
                    let y = ys[(r - r1) as usize];
                    cr.rectangle(xs[c as usize], y, xs[c as usize + 1] - xs[c as usize], self.sheet.row_height(r));
                    let _ = cr.fill();
                }
            }
        }
        // Light grid lines.
        cr.set_source_rgb(0.82, 0.82, 0.82);
        cr.set_line_width(0.5);
        for x in &xs {
            cr.move_to(*x, 0.0);
            cr.line_to(*x, total_h);
        }
        for y in &ys {
            cr.move_to(0.0, *y);
            cr.line_to(total_w, *y);
        }
        let _ = cr.stroke();

        // Text and borders.
        for r in r1..=r2 {
            let y = ys[(r - r1) as usize];
            let rh = self.sheet.row_height(r);
            for c in 0..self.cols {
                let Some(cell) = self.sheet.get(r, c) else { continue };
                let x = xs[c as usize];
                let cw = xs[c as usize + 1] - x;
                let st = &cell.style;
                let bd = &st.borders;
                for (line, pts) in [
                    (&bd.top, (x, y, x + cw, y)),
                    (&bd.bottom, (x, y + rh, x + cw, y + rh)),
                    (&bd.left, (x, y, x, y + rh)),
                    (&bd.right, (x + cw, y, x + cw, y + rh)),
                ] {
                    if let Some(l) = line {
                        draw_line(&cr, l, pts, (0.0, 0.0, 0.0));
                    }
                }
                let shown = cell.display();
                if shown.text.is_empty() {
                    continue;
                }
                let layout = ctx.create_pango_layout();
                layout.set_font_description(Some(&font_desc(st, 1.0 / FONT_PX_PER_PT)));
                layout.set_attributes(Some(&text_attrs(st)));
                layout.set_text(&shown.text);
                let align = h_align(cell);
                // Left-aligned text runs on over empty cells to the right.
                let mut span = cw;
                if align == HAlign::Left && !st.wrap {
                    let mut n = c + 1;
                    while n < self.cols && self.sheet.get(r, n).is_none_or(|x| !x.has_content()) {
                        span += self.sheet.col_width(n);
                        n += 1;
                    }
                }
                if st.wrap {
                    layout.set_width(((cw - 2.0 * PAD) * pango::SCALE as f64) as i32);
                    layout.set_wrap(pango::WrapMode::WordChar);
                }
                let (tw, th) = layout.pixel_size();
                let (tw, th) = (tw as f64, th as f64);
                let indent = st.indent as f64 * 9.0;
                let tx = match align {
                    HAlign::Center => x + (cw - tw) / 2.0,
                    HAlign::Right => x + cw - PAD - tw - indent,
                    _ => x + PAD + indent,
                };
                let ty = match st.valign {
                    VAlign::Top => y + 1.0,
                    VAlign::Middle => y + (rh - th) / 2.0,
                    VAlign::Bottom => y + rh - th - 1.0,
                };
                let (red, g, b) = shown.color.or(st.color).map(rgb).unwrap_or((0.0, 0.0, 0.0));
                cr.save().ok();
                cr.rectangle(x, y, if align == HAlign::Left { span } else { cw }, rh);
                cr.clip();
                cr.set_source_rgb(red, g, b);
                cr.move_to(tx, ty);
                pangocairo::functions::show_layout(&cr, &layout);
                cr.restore().ok();
            }
        }
    }
}
