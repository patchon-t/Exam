//! The main window: title bar, ribbon, formula bar, cell grid, sheet tabs and status bar.

use crate::{
    backstage,
    desktop::{Profile, TitleBar},
    document::Document,
    grid_view::{GridView, PasteMode},
    icons,
    ribbon::{self, Ribbon},
    theme,
};
use exam_core::{format_number, Workbook};
use gtk::{gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

fn icon_button(icon: &str, tip: &str, command: Option<&str>) -> gtk::Button {
    let b = gtk::Button::new();
    b.set_child(Some(&icons::widget(icon, 18)));
    b.set_tooltip_text(Some(tip));
    if let Some(cmd) = command {
        b.set_action_name(Some("win.command"));
        b.set_action_target_value(Some(&cmd.to_variant()));
    }
    b
}

fn logo(profile: &Profile) -> gtk::Image {
    let img = gtk::Image::from_icon_name(crate::APP_ID);
    img.set_pixel_size(24);
    img.add_css_class("logo");
    let titlebar = match profile.titlebar {
        TitleBar::Client => "drawn by Exam",
        TitleBar::Server => "drawn by the window manager",
        TitleBar::None => "none (tiling)",
    };
    img.set_tooltip_text(Some(&format!(
        "Exam — a Door for Penguin project\nDesktop style: {} ({})\nSession: {}\nTitle bar: {}",
        profile.desktop.display_name(),
        profile.family.id(),
        if profile.wayland { "Wayland" } else { "X11" },
        titlebar
    )));
    img
}

fn quick_access() -> gtk::Box {
    let bx = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bx.add_css_class("quick-access");
    let save = icon_button("save", "Save (Ctrl+S)", None);
    save.set_action_name(Some("win.save"));
    bx.append(&save);
    for (icon, tip, action) in [("undo", "Undo (Ctrl+Z)", "win.undo"), ("redo", "Redo (Ctrl+Y)", "win.redo")] {
        let b = icon_button(icon, tip, None);
        b.set_action_name(Some(action));
        // Keep the keyboard focus in the cell being edited.
        b.set_focus_on_click(false);
        bx.append(&b);
    }
    bx
}

fn search_entry() -> gtk::SearchEntry {
    let e = gtk::SearchEntry::new();
    e.set_placeholder_text(Some("Search commands and cells (Alt+Q)"));
    e.set_width_chars(30);
    e.add_css_class("command-search");
    e.set_valign(gtk::Align::Center);
    e
}

/// The document name and its state ("— Saved"); `Document` keeps them up to date.
fn title_label() -> (gtk::Box, gtk::Label, gtk::Label) {
    let bx = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let t = gtk::Label::new(None);
    t.add_css_class("doc-title");
    t.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let s = gtk::Label::new(None);
    s.add_css_class("doc-state");
    bx.append(&t);
    bx.append(&s);
    (bx, t, s)
}

struct StatusBar {
    root: gtk::CenterBox,
    mode: gtk::Label,
    stats: gtk::Label,
    zoom: gtk::Scale,
    message_id: Rc<Cell<u32>>,
}

impl StatusBar {
    fn new() -> StatusBar {
        let root = gtk::CenterBox::new();
        root.add_css_class("status-bar");
        let mode = gtk::Label::new(Some("Ready"));
        mode.set_xalign(0.0);
        mode.set_ellipsize(gtk::pango::EllipsizeMode::End);
        mode.set_max_width_chars(70);
        let stats = gtk::Label::new(None);
        stats.set_use_markup(true);
        let end = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        for (icon, tip) in [
            ("normal", "Normal"),
            ("pagelay", "Page Layout"),
            ("pagebreak", "Page Break Preview"),
        ] {
            end.append(&icon_button(icon, tip, Some(tip)));
        }
        let minus = icon_button("minus", "Zoom out", None);
        let plus = icon_button("add", "Zoom in", None);
        let zoom = gtk::Scale::with_range(gtk::Orientation::Horizontal, 50.0, 200.0, 10.0);
        zoom.set_value(100.0);
        zoom.set_size_request(120, -1);
        zoom.set_draw_value(false);
        let zl = gtk::Label::new(Some("100%"));
        zl.add_css_class("zoom-label");
        zl.set_width_chars(5);
        let z = zoom.clone();
        minus.connect_clicked(move |_| z.set_value(z.value() - 10.0));
        let z = zoom.clone();
        plus.connect_clicked(move |_| z.set_value(z.value() + 10.0));
        let zl2 = zl.clone();
        zoom.connect_value_changed(move |s| zl2.set_text(&format!("{:.0}%", s.value())));
        end.append(&minus);
        end.append(&zoom);
        end.append(&plus);
        end.append(&zl);
        root.set_start_widget(Some(&mode));
        root.set_center_widget(Some(&stats));
        root.set_end_widget(Some(&end));
        StatusBar {
            root,
            mode,
            stats,
            zoom,
            message_id: Rc::new(Cell::new(0)),
        }
    }

    /// Show a message for a few seconds, then go back to "Ready".
    fn message(&self, text: &str) {
        self.mode.set_text(text);
        let id = self.message_id.get() + 1;
        self.message_id.set(id);
        let (mode, mid) = (self.mode.clone(), self.message_id.clone());
        glib::timeout_add_seconds_local_once(5, move || {
            if mid.get() == id {
                mode.set_text("Ready");
            }
        });
    }
}

/// Build a window; with `file`, open that file in it.
/// Home tab formatting commands. Returns false if `name` is not one.
fn format_command(g: &GridView, name: &str, win: &glib::WeakRef<gtk::ApplicationWindow>) -> bool {
    use exam_core::{numfmt, HAlign, Underline, VAlign};
    // A colour: "Fill colour=RRGGBB", "=none", or "=more" for the colour chooser.
    if let Some((which, value)) = name.split_once('=') {
        let fill = which == "Fill colour";
        if value == "more" {
            let (g, win) = (g.clone(), win.clone());
            glib::spawn_future_local(async move {
                let dialog = gtk::ColorDialog::new();
                dialog.set_with_alpha(false);
                let parent = win.upgrade();
                if let Ok(c) = dialog.choose_rgba_future(parent.as_ref(), None).await {
                    let to8 = |v: f32| (v * 255.0).round() as u32;
                    let rgb = to8(c.red()) << 16 | to8(c.green()) << 8 | to8(c.blue());
                    g.format_cells(move |st, _, _| {
                        if fill {
                            st.fill = Some(rgb);
                        } else {
                            st.color = Some(rgb);
                        }
                    });
                }
            });
            return true;
        }
        let rgb = u32::from_str_radix(value, 16).ok();
        g.format_cells(move |st, _, _| {
            if fill {
                st.fill = rgb;
            } else {
                st.color = rgb;
            }
        });
        return true;
    }
    if let Some(font) = name.strip_prefix("font:") {
        let font = font.to_string();
        g.format_cells(move |st, _, _| st.font = Some(font.clone()));
        return true;
    }
    if let Some(size) = name.strip_prefix("size:") {
        if let Ok(size) = size.parse::<f64>() {
            let size = (size != exam_core::DEFAULT_FONT_SIZE).then_some(size);
            g.format_cells(move |st, _, _| st.size = size);
        }
        return true;
    }
    if let Some(fmt) = name.strip_prefix("format:") {
        if let Some((_, code)) = numfmt::NAMED.iter().find(|(n, _)| *n == fmt) {
            let code = (*code != "General").then(|| code.to_string());
            g.format_cells(move |st, _, _| st.format = code.clone());
        }
        return true;
    }
    if let Some((_, sym)) = ribbon::CURRENCIES.iter().find(|(n, _)| *n == name) {
        let code = numfmt::currency(sym, true);
        g.format_cells(move |st, _, _| st.format = Some(code.clone()));
        return true;
    }
    if let Some((_, style)) = ribbon::cell_styles().into_iter().find(|(n, _)| *n == name) {
        g.format_cells(move |st, _, _| {
            // A cell style keeps the number format, as in Excel.
            let format = st.format.take();
            *st = style.clone();
            st.format = format;
        });
        return true;
    }
    let size_step = |up: bool| {
        let now = g.active_style().font_size();
        let sizes: Vec<f64> = ribbon::SIZES.iter().filter_map(|s| s.parse().ok()).collect();
        let next = if up {
            sizes.iter().copied().find(|&s| s > now).unwrap_or(now + 12.0)
        } else {
            sizes.iter().rev().copied().find(|&s| s < now).unwrap_or(now.max(2.0) - 1.0)
        };
        let next = (next != exam_core::DEFAULT_FONT_SIZE).then_some(next);
        g.format_cells(move |st, _, _| st.size = next);
    };
    let halign = |a: HAlign| {
        let a = if g.active_style().halign == a { HAlign::General } else { a };
        g.format_cells(move |st, _, _| st.halign = a);
    };
    match name {
        "Bold (Ctrl+B)" => g.toggle_style(|s| s.bold, |s, on| s.bold = on),
        "Italic (Ctrl+I)" => g.toggle_style(|s| s.italic, |s, on| s.italic = on),
        "Underline (Ctrl+U)" => g.toggle_style(
            |s| s.underline == Underline::Single,
            |s, on| s.underline = if on { Underline::Single } else { Underline::None },
        ),
        "Double underline" => g.toggle_style(
            |s| s.underline == Underline::Double,
            |s, on| s.underline = if on { Underline::Double } else { Underline::None },
        ),
        "Strikethrough" => g.toggle_style(|s| s.strike, |s, on| s.strike = on),
        "Increase font size" => size_step(true),
        "Decrease font size" => size_step(false),
        "Top align" => g.format_cells(|st, _, _| st.valign = VAlign::Top),
        "Middle align" => g.format_cells(|st, _, _| st.valign = VAlign::Middle),
        "Bottom align" => g.format_cells(|st, _, _| st.valign = VAlign::Bottom),
        "Align left" => halign(HAlign::Left),
        "Centre" => halign(HAlign::Center),
        "Align right" => halign(HAlign::Right),
        "Increase indent" => g.format_cells(|st, _, _| st.indent = st.indent.saturating_add(1).min(15)),
        "Decrease indent" => g.format_cells(|st, _, _| st.indent = st.indent.saturating_sub(1)),
        "Wrap Text" => g.toggle_style(|s| s.wrap, |s, on| s.wrap = on),
        "Percent style" => g.format_cells(|st, _, _| st.format = Some("0%".into())),
        "Thousands separator" => g.format_cells(|st, _, _| st.format = Some("#,##0.00".into())),
        "More decimals" | "Fewer decimals" => {
            let delta = if name == "More decimals" { 1 } else { -1 };
            let value = match g.active_value() {
                Some(exam_core::Value::Number(n)) => Some(n),
                _ => None,
            };
            let code = numfmt::change_decimals(g.active_style().format_code(), delta, value);
            let code = (code != "General").then_some(code);
            g.format_cells(move |st, _, _| st.format = code.clone());
        }
        "Bottom Border"
        | "Top Border"
        | "Left Border"
        | "Right Border"
        | "No Border"
        | "All Borders"
        | "Outside Borders"
        | "Thick Box Border"
        | "Bottom Double Border"
        | "Thick Bottom Border"
        | "Top and Bottom Border" => g.set_borders(name),
        "Format Painter" => g.start_format_painter(),
        "Clear All" => g.clear_all(),
        "Clear Formats" => g.format_cells(|st, _, _| *st = exam_core::Style::default()),
        "Paste Values" => g.paste_special(PasteMode::Values),
        "Paste Formulas" => g.paste_special(PasteMode::Formulas),
        "Paste Formatting" => g.paste_special(PasteMode::Formatting),
        _ => return false,
    }
    true
}

/// What a new window starts with.
pub enum Start {
    /// The sample budget (when Exam starts without a file).
    Sample,
    /// A new empty workbook.
    Blank,
    /// A file to open.
    File(PathBuf),
    /// A template from File → New, by name.
    Template(String),
}

thread_local! {
    /// The desktop profile of this run, so other windows can be opened later.
    static PROFILE: Cell<Option<Profile>> = const { Cell::new(None) };
}

/// Open another window, as New and Open do when this window has work in it.
pub fn open_window(app: &gtk::Application, start: Start) {
    if let Some(profile) = PROFILE.with(Cell::get) {
        build(app, profile, start).present();
    }
}

/// File → Options → Window style: restyle every window. A desktop's own
/// window buttons are used when a style was chosen.
pub fn apply_style(choice: Option<crate::desktop::Desktop>) {
    let detected = crate::desktop::detect(|k| std::env::var(k).ok());
    let d = choice.unwrap_or(detected);
    PROFILE.with(|p| {
        if let Some(mut prof) = p.get() {
            prof.desktop = d;
            prof.family = d.family();
            prof.forced = choice.is_some();
            prof.titlebar = crate::desktop::choose_titlebar(d, prof.wayland, None);
            p.set(Some(prof));
        }
    });
    theme::set_family(d.family());
    for w in exam_windows() {
        for c in w.css_classes() {
            if c.starts_with("de-") || c.starts_with("family-") {
                w.remove_css_class(&c);
            }
        }
        w.add_css_class(&format!("de-{}", d.id()));
        w.add_css_class(&format!("family-{}", d.family().id()));
        if let Some(h) = w.titlebar().and_downcast::<gtk::HeaderBar>() {
            h.set_decoration_layout(choice.map(|_| d.family().native_button_layout()));
        }
    }
}

/// File → Options → Icons.
pub fn apply_plain_icons(plain: bool) {
    for w in exam_windows() {
        if plain {
            w.add_css_class("plain-icons");
        } else {
            w.remove_css_class("plain-icons");
        }
    }
}

fn exam_windows() -> Vec<gtk::Window> {
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .filter(|w| w.has_css_class("exam"))
        .collect()
}

pub fn build(app: &gtk::Application, profile: Profile, start: Start) -> gtk::ApplicationWindow {
    PROFILE.with(|p| p.set(Some(profile)));
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Exam")
        .default_width(1400)
        .default_height(860)
        .icon_name(crate::APP_ID)
        .build();
    window.add_css_class("exam");
    window.add_css_class(&format!("de-{}", profile.desktop.id()));
    window.add_css_class(&format!("family-{}", profile.family.id()));
    let tb_class = match profile.titlebar {
        TitleBar::Client => "titlebar-client",
        TitleBar::Server => "titlebar-server",
        TitleBar::None => "titlebar-none",
    };
    window.add_css_class(tb_class);
    if crate::settings::get().plain_icons {
        window.add_css_class("plain-icons");
    }
    let w = window.clone();
    theme::on_change(move |dark| {
        if dark {
            w.add_css_class("dark");
        } else {
            w.remove_css_class("dark");
        }
    });

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let mut title = None;

    // 1. Title bar.
    match profile.titlebar {
        TitleBar::Client => {
            let header = gtk::HeaderBar::new();
            header.add_css_class("exam-titlebar");
            header.pack_start(&logo(&profile));
            header.pack_start(&quick_access());
            let (bx, t, st) = title_label();
            header.set_title_widget(Some(&bx));
            title = Some((t, st));
            header.pack_end(&search_entry());
            if profile.forced {
                // Previewing another desktop: use that desktop's usual window buttons.
                header.set_decoration_layout(Some(profile.family.native_button_layout()));
            }
            window.set_titlebar(Some(&header));
        }
        TitleBar::Server | TitleBar::None => {
            // The window manager shows the title (or there is none), so this row
            // only holds the logo, quick access and search.
            if profile.titlebar == TitleBar::None {
                window.set_decorated(false);
            }
            let bar = gtk::CenterBox::new();
            bar.add_css_class("exam-titlebar");
            bar.add_css_class("in-window");
            let start = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            start.append(&logo(&profile));
            start.append(&quick_access());
            bar.set_start_widget(Some(&start));
            if profile.titlebar == TitleBar::None {
                let (bx, t, st) = title_label();
                bar.set_center_widget(Some(&bx));
                title = Some((t, st));
            }
            bar.set_end_widget(Some(&search_entry()));
            content.append(&bar);
        }
    }

    // 2–3. Ribbon tabs and ribbon.
    let ribbon = Rc::new(Ribbon::new(profile.family.compact()));
    let sheet_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // The tab row slides away while the File view is open.
    let tab_reveal = gtk::Revealer::new();
    tab_reveal.set_transition_type(gtk::RevealerTransitionType::SlideDown);
    tab_reveal.set_transition_duration(220);
    tab_reveal.set_reveal_child(true);
    tab_reveal.set_child(Some(&ribbon.tab_bar));
    content.append(&tab_reveal);

    // 4. Formula bar.
    let fbar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    fbar.add_css_class("formula-bar");
    let name_box = gtk::Entry::new();
    name_box.set_width_chars(9);
    name_box.add_css_class("name-box");
    name_box.set_tooltip_text(Some("Name box: type a cell such as C12 and press Enter"));
    let cancel = icon_button("close", "Cancel (Esc)", None);
    let enter = icon_button("enter", "Enter", None);
    cancel.set_focus_on_click(false);
    enter.set_focus_on_click(false);
    let fx = icon_button("fx", "Insert function", Some("Insert Function"));
    fx.add_css_class("fx-button");
    let formula = gtk::Entry::new();
    formula.set_hexpand(true);
    formula.add_css_class("formula-entry");
    formula.set_tooltip_text(Some("Type a value or formula for the active cell, then press Enter"));
    for wdg in [
        name_box.upcast_ref::<gtk::Widget>(),
        cancel.upcast_ref(),
        enter.upcast_ref(),
        fx.upcast_ref(),
        formula.upcast_ref(),
    ] {
        fbar.append(wdg);
    }

    // 5–6. Cell grid.
    let book = Rc::new(RefCell::new(Workbook::sample()));
    let grid = GridView::new(book.clone());
    let grid_frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
    grid_frame.add_css_class("grid-frame");
    grid_frame.append(&grid.widget);
    grid_frame.set_vexpand(true);

    // 7–8. Sheet tabs and status bar.
    let status = Rc::new(StatusBar::new());
    let st = status.clone();
    let doc = Document::new(&window, book, grid.clone(), title, move |m| st.message(m));

    sheet_page.append(&ribbon.body);
    sheet_page.append(&fbar);
    sheet_page.append(&grid_frame);
    sheet_page.append(&doc.sheet_tabs());
    sheet_page.append(&status.root);

    // Selection → name box, formula bar and status bar.
    let content_now = Rc::new(RefCell::new(String::new()));
    {
        let (nb, fe, st, mode, cn) = (
            name_box.clone(),
            formula.clone(),
            status.stats.clone(),
            status.mode.clone(),
            content_now.clone(),
        );
        let r = ribbon.clone();
        grid.connect_selection_changed(move |info| {
            r.show_style(&info.style);
            nb.set_text(&info.name);
            fe.set_text(&info.content);
            *cn.borrow_mut() = info.content.clone();
            if mode.text() == "Enter" {
                mode.set_text("Ready");
            }
            if info.count > 0 {
                let avg = info.sum / info.count as f64;
                st.set_markup(&format!(
                    "Average: <b>{}</b>    Count: <b>{}</b>    Sum: <b>{}</b>",
                    format_number(avg),
                    info.count,
                    format_number(info.sum)
                ));
            } else {
                st.set_markup("");
            }
        });
    }
    {
        let (g, st) = (grid.clone(), status.clone());
        name_box.connect_activate(move |e| {
            if !g.go_to(&e.text()) {
                st.message(&format!("“{}” is not a cell or range. Try something like B5 or B2:D4.", e.text()));
            }
        });
        let g = grid.clone();
        status.zoom.connect_value_changed(move |s| g.set_zoom(s.value() / 100.0));
        let st = status.clone();
        formula.connect_has_focus_notify(move |e| {
            if e.has_focus() {
                st.mode.set_text("Edit");
            } else {
                st.mode.set_text("Ready");
            }
        });
    }
    // Typing: the formula bar shows what is typed in the cell, and Enter in
    // the formula bar puts its text into the active cell.
    {
        let (fe, mode) = (formula.clone(), status.mode.clone());
        grid.connect_edit_text(move |t| {
            fe.set_text(t);
            mode.set_text("Enter");
        });
        let st = status.clone();
        grid.connect_message(move |m| st.message(m));
        let g = grid.clone();
        formula.connect_activate(move |e| {
            // A formula with a mistake stays in the formula bar to be fixed.
            if g.set_active_input(&e.text()) {
                g.focus();
            }
        });
        let fkeys = gtk::EventControllerKey::new();
        let (g, fe, cn) = (grid.clone(), formula.clone(), content_now.clone());
        fkeys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape {
                fe.set_text(&cn.borrow());
                g.focus();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        formula.add_controller(fkeys);
        let (g, fe, cn) = (grid.clone(), formula.clone(), content_now.clone());
        cancel.connect_clicked(move |_| {
            if g.is_editing() {
                g.cancel_edit();
            } else {
                fe.set_text(&cn.borrow());
                g.focus();
            }
        });
        let (g, fe) = (grid.clone(), formula.clone());
        enter.connect_clicked(move |_| {
            if g.is_editing() {
                g.commit_edit();
            } else if fe.has_focus() && g.set_active_input(&fe.text()) {
                g.focus();
            }
        });
    }

    // Main area and File view.
    let stack = gtk::Stack::new();
    stack.set_transition_duration(260);
    stack.add_named(&sheet_page, Some("sheet"));
    let file_view = backstage::build();
    stack.add_named(&file_view.root, Some("file"));
    stack.set_vexpand(true);
    content.append(&stack);
    window.set_child(Some(&content));

    // Actions.
    let command = gio::SimpleAction::new("command", Some(glib::VariantTy::STRING));
    let (st, g, win) = (status.clone(), grid.clone(), window.downgrade());
    command.connect_activate(move |_, p| {
        let name: String = p.and_then(|v| v.get()).unwrap_or_default();
        if format_command(&g, &name, &win) {
            g.focus();
            return;
        }
        // Ribbon commands that work already; the rest arrive in later steps.
        match name.as_str() {
            "Sum" | "AutoSum" => g.auto_function("SUM"),
            "Average" => g.auto_function("AVERAGE"),
            "Count Numbers" => g.auto_function("COUNT"),
            "Max" => g.auto_function("MAX"),
            "Min" => g.auto_function("MIN"),
            "Cut (Ctrl+X)" => g.copy(true),
            "Copy (Ctrl+C)" | "Copy" => g.copy(false),
            "Paste" => g.paste(),
            "Clear Contents" => g.clear_selection(),
            _ => {
                st.message(&format!("“{name}” is not ready yet. It arrives in a later step of the roadmap."));
                return;
            }
        }
        g.focus();
    });
    window.add_action(&command);

    // Esc leaves the File view. It is only enabled there, so in the sheet
    // Esc still reaches the cell editor and the formula bar.
    let back = gio::SimpleAction::new("back", None);
    back.set_enabled(false);
    let file = gio::SimpleAction::new("file", None);
    let (s, tabs, b, g, d) = (stack.clone(), tab_reveal.clone(), back.clone(), grid.clone(), doc.clone());
    file.connect_activate(move |_, _| {
        g.commit_edit();
        b.set_enabled(true);
        file_view.refresh(&d.info());
        // The File view slides in from the left, as in Excel.
        s.set_visible_child_full("file", gtk::StackTransitionType::OverRight);
        tabs.set_reveal_child(false);
    });
    window.add_action(&file);

    let (s, tabs, g) = (stack.clone(), tab_reveal.clone(), grid.clone());
    back.connect_activate(move |b, _| {
        b.set_enabled(false);
        s.set_visible_child_full("sheet", gtk::StackTransitionType::UnderLeft);
        tabs.set_reveal_child(true);
        g.focus();
    });
    window.add_action(&back);

    let toggle = gio::SimpleAction::new("toggle-ribbon", None);
    let r = ribbon.clone();
    toggle.connect_activate(move |_, _| r.toggle());
    window.add_action(&toggle);

    app.set_accels_for_action("win.toggle-ribbon", &["<Control>F1"]);
    app.set_accels_for_action("win.back", &["Escape"]);
    // File actions. Exam saves Excel workbooks (.xlsx).
    let add = |name: &str, f: fn(&Rc<Document>)| {
        let a = gio::SimpleAction::new(name, None);
        let d = doc.clone();
        a.connect_activate(move |_, _| f(&d));
        window.add_action(&a);
    };
    add("new", Document::new_blank);
    add("sample", Document::new_sample);
    add("open", Document::open);
    add("save", Document::save);
    add("save-as", Document::save_as);
    add("print", Document::print);
    add("export-csv", Document::export_csv);
    add("show-in-folder", |d| d.show_in_folder());
    add("copy-path", |d| d.copy_path());
    let template = gio::SimpleAction::new("template", Some(glib::VariantTy::STRING));
    let d = doc.clone();
    template.connect_activate(move |_, p| {
        if let Some(name) = p.and_then(|v| v.get::<String>()) {
            d.new_template(&name);
        }
    });
    window.add_action(&template);
    let open_path = gio::SimpleAction::new("open-path", Some(glib::VariantTy::STRING));
    let d = doc.clone();
    open_path.connect_activate(move |_, p| {
        if let Some(path) = p.and_then(|v| v.get::<String>()) {
            d.open_path(path.into());
        }
    });
    window.add_action(&open_path);

    app.set_accels_for_action("win.new", &["<Control>n"]);
    app.set_accels_for_action("win.open", &["<Control>o"]);
    app.set_accels_for_action("win.save", &["<Control>s"]);
    app.set_accels_for_action("win.save-as", &["<Control><Shift>s"]);
    app.set_accels_for_action("win.print", &["<Control>p"]);
    // Undo and redo. Ctrl+Z and Ctrl+Y are handled by the grid itself, so in
    // the formula bar and the cell editor they undo typing instead.
    let undo = gio::SimpleAction::new("undo", None);
    let redo = gio::SimpleAction::new("redo", None);
    let g = grid.clone();
    undo.connect_activate(move |_, _| g.undo());
    let g = grid.clone();
    redo.connect_activate(move |_, _| g.redo());
    undo.set_enabled(false);
    redo.set_enabled(false);
    let (g, u, r) = (grid.clone(), undo.clone(), redo.clone());
    let update_history = move || {
        u.set_enabled(g.can_undo());
        r.set_enabled(g.can_redo());
    };
    let uh = update_history.clone();
    grid.connect_changed(uh);
    // New and Open clear the history: the selection moves to A1 then.
    grid.connect_selection_changed(move |_| update_history());
    window.add_action(&undo);
    window.add_action(&redo);

    let close = gio::SimpleAction::new("close", None);
    let w = window.clone();
    close.connect_activate(move |_, _| w.close());
    window.add_action(&close);
    app.set_accels_for_action("win.close", &["<Control>w"]);

    // Ask before closing a window with unsaved changes.
    let d = doc.clone();
    window.connect_close_request(move |w| {
        if !d.is_modified() && !d.commit_pending_edit() {
            return glib::Propagation::Proceed;
        }
        let (d, w) = (d.clone(), w.clone());
        glib::spawn_future_local(async move {
            if d.confirm_discard().await {
                d.forget_changes();
                w.close();
            }
        });
        glib::Propagation::Stop
    });

    match start {
        Start::Sample => {}
        Start::Blank => doc.show_blank(),
        Start::File(path) => doc.load(path),
        Start::Template(name) => doc.show_template(&name),
    }
    grid.focus();
    window
}
