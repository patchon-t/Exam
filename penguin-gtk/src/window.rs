//! The main window: title bar, ribbon, formula bar, cell grid, sheet tabs and status bar.

use crate::{
    backstage,
    desktop::{Profile, TitleBar},
    grid_view::GridView,
    icons,
    ribbon::Ribbon,
    theme,
};
use gtk::{gio, glib, prelude::*};
use penguin_core::format_number;
use std::{cell::Cell, rc::Rc};

const DOC_NAME: &str = "Budget 2027.dfp";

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
        TitleBar::Client => "drawn by Door for Penguin",
        TitleBar::Server => "drawn by the window manager",
        TitleBar::None => "none (tiling)",
    };
    img.set_tooltip_text(Some(&format!(
        "Door for Penguin\nDesktop style: {} ({})\nSession: {}\nTitle bar: {}",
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
    bx.append(&icon_button("save", "Save (Ctrl+S)", Some("Save")));
    bx.append(&icon_button("undo", "Undo (Ctrl+Z)", Some("Undo")));
    bx.append(&icon_button("redo", "Redo (Ctrl+Y)", Some("Redo")));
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

fn title_label() -> gtk::Box {
    let bx = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let t = gtk::Label::new(Some(DOC_NAME));
    t.add_css_class("doc-title");
    let s = gtk::Label::new(Some("— Saved"));
    s.add_css_class("doc-state");
    bx.append(&t);
    bx.append(&s);
    bx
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

fn sheet_tabs() -> gtk::Box {
    let bx = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    bx.add_css_class("sheet-tabs");
    bx.append(&icon_button("chevron_left", "Previous sheet", Some("Previous sheet")));
    bx.append(&icon_button("chevron_right", "Next sheet", Some("Next sheet")));
    let mut first: Option<gtk::ToggleButton> = None;
    for name in ["Budget", "Savings", "Notes"] {
        let t = gtk::ToggleButton::with_label(name);
        t.add_css_class("sheet-tab");
        if let Some(f) = &first {
            t.set_group(Some(f));
        } else {
            t.set_active(true);
            first = Some(t.clone());
        }
        bx.append(&t);
    }
    bx.append(&icon_button("add", "New sheet", Some("New sheet")));
    bx
}

pub fn build(app: &gtk::Application, profile: Profile) -> gtk::ApplicationWindow {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title(format!("{DOC_NAME} — Door for Penguin"))
        .default_width(1400)
        .default_height(860)
        .icon_name(crate::APP_ID)
        .build();
    window.add_css_class("dfp");
    window.add_css_class(&format!("de-{}", profile.desktop.id()));
    window.add_css_class(&format!("family-{}", profile.family.id()));
    let tb_class = match profile.titlebar {
        TitleBar::Client => "titlebar-client",
        TitleBar::Server => "titlebar-server",
        TitleBar::None => "titlebar-none",
    };
    window.add_css_class(tb_class);
    let w = window.clone();
    theme::on_change(move |dark| {
        if dark {
            w.add_css_class("dark");
        } else {
            w.remove_css_class("dark");
        }
    });

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);

    // 1. Title bar.
    match profile.titlebar {
        TitleBar::Client => {
            let header = gtk::HeaderBar::new();
            header.add_css_class("dfp-titlebar");
            header.pack_start(&logo(&profile));
            header.pack_start(&quick_access());
            header.set_title_widget(Some(&title_label()));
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
            bar.add_css_class("dfp-titlebar");
            bar.add_css_class("in-window");
            let start = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            start.append(&logo(&profile));
            start.append(&quick_access());
            bar.set_start_widget(Some(&start));
            if profile.titlebar == TitleBar::None {
                bar.set_center_widget(Some(&title_label()));
            }
            bar.set_end_widget(Some(&search_entry()));
            content.append(&bar);
        }
    }

    // 2–3. Ribbon tabs and ribbon.
    let ribbon = Rc::new(Ribbon::new(profile.family.compact()));
    let sheet_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&ribbon.tab_bar);

    // 4. Formula bar.
    let fbar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    fbar.add_css_class("formula-bar");
    let name_box = gtk::Entry::new();
    name_box.set_width_chars(9);
    name_box.add_css_class("name-box");
    name_box.set_tooltip_text(Some("Name box: type a cell such as C12 and press Enter"));
    let cancel = icon_button("close", "Cancel (Esc)", Some("Cancel edit"));
    let enter = icon_button("enter", "Enter", Some("Enter"));
    let fx = icon_button("fx", "Insert function", Some("Insert Function"));
    fx.add_css_class("fx-button");
    let formula = gtk::Entry::new();
    formula.set_hexpand(true);
    formula.add_css_class("formula-entry");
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
    let grid = GridView::new();
    let grid_frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
    grid_frame.add_css_class("grid-frame");
    grid_frame.append(&grid.widget);
    grid_frame.set_vexpand(true);

    // 7–8. Sheet tabs and status bar.
    let status = Rc::new(StatusBar::new());

    sheet_page.append(&ribbon.body);
    sheet_page.append(&fbar);
    sheet_page.append(&grid_frame);
    sheet_page.append(&sheet_tabs());
    sheet_page.append(&status.root);

    // Selection → name box, formula bar and status bar.
    {
        let (nb, fe, st) = (name_box.clone(), formula.clone(), status.stats.clone());
        grid.connect_selection_changed(move |info| {
            nb.set_text(&info.name);
            fe.set_text(&info.content);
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
                st.message(&format!("“{}” is not a cell name. Try something like B5.", e.text()));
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

    // Main area and File view.
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(150);
    stack.add_named(&sheet_page, Some("sheet"));
    stack.add_named(&backstage::build(), Some("file"));
    stack.set_vexpand(true);
    content.append(&stack);
    window.set_child(Some(&content));

    // Actions.
    let command = gio::SimpleAction::new("command", Some(glib::VariantTy::STRING));
    let st = status.clone();
    command.connect_activate(move |_, p| {
        let name: String = p.and_then(|v| v.get()).unwrap_or_default();
        st.message(&format!("“{name}” is not ready yet. It arrives in a later step of the roadmap."));
    });
    window.add_action(&command);

    let file = gio::SimpleAction::new("file", None);
    let (s, tabs) = (stack.clone(), ribbon.tab_bar.clone());
    file.connect_activate(move |_, _| {
        s.set_visible_child_name("file");
        tabs.set_visible(false);
    });
    window.add_action(&file);

    let back = gio::SimpleAction::new("back", None);
    let (s, tabs, g) = (stack.clone(), ribbon.tab_bar.clone(), grid.clone());
    back.connect_activate(move |_, _| {
        s.set_visible_child_name("sheet");
        tabs.set_visible(true);
        g.focus();
    });
    window.add_action(&back);

    let toggle = gio::SimpleAction::new("toggle-ribbon", None);
    let r = ribbon.clone();
    toggle.connect_activate(move |_, _| r.toggle());
    window.add_action(&toggle);

    app.set_accels_for_action("win.toggle-ribbon", &["<Control>F1"]);
    app.set_accels_for_action("win.back", &["Escape"]);
    app.set_accels_for_action("win.command::Save", &["<Control>s"]);
    app.set_accels_for_action("win.command::Undo", &["<Control>z"]);
    app.set_accels_for_action("win.command::Redo", &["<Control>y", "<Control><Shift>z"]);

    grid.focus();
    window
}
