//! The File view: opens over the window when you click File (Esc goes back).

use crate::{document, icons};
use exam_core::templates;
use gtk::{glib, prelude::*};
use std::{path::Path, rc::Rc};

/// Where a button in the left column leads.
enum Target {
    /// A page of the File view.
    Page(&'static str),
    /// A window action (dialogs, Save, Close).
    Action(&'static str),
}

fn nav_button(icon: &str, label: &str) -> gtk::Button {
    let bx = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    bx.append(&icons::image(icon, 18));
    bx.append(&gtk::Label::new(Some(label)));
    let b = gtk::Button::new();
    b.set_child(Some(&bx));
    b
}

fn greeting() -> &'static str {
    match glib::DateTime::now_local().map(|d| d.hour()).unwrap_or(12) {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

fn page_title(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("backstage-title");
    l.set_xalign(0.0);
    l
}

fn subtitle(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("backstage-subtitle");
    l.set_xalign(0.0);
    l
}

fn note(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("backstage-note");
    l.set_xalign(0.0);
    l.set_wrap(true);
    l.set_max_width_chars(70);
    l
}

/// A wide button with an icon, a title and one line saying what it does.
fn card(icon: &str, title: &str, detail: &str, action: &str) -> gtk::Button {
    let bx = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    let img = icons::image(icon, 32);
    img.set_valign(gtk::Align::Center);
    bx.append(&img);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let t = gtk::Label::new(Some(title));
    t.add_css_class("card-title");
    t.set_xalign(0.0);
    let d = gtk::Label::new(Some(detail));
    d.add_css_class("card-detail");
    d.set_xalign(0.0);
    d.set_wrap(true);
    text.append(&t);
    text.append(&d);
    text.set_valign(gtk::Align::Center);
    bx.append(&text);
    let b = gtk::Button::new();
    b.set_child(Some(&bx));
    b.add_css_class("action-card");
    b.set_action_name(Some(action));
    b
}

/// A scrolling page with room around it.
fn page() -> (gtk::ScrolledWindow, gtk::Box) {
    let main = gtk::Box::new(gtk::Orientation::Vertical, 18);
    main.add_css_class("backstage-main");
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_child(Some(&main));
    scroller.set_hexpand(true);
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    (scroller, main)
}

/// Blank workbook and the templates.
fn tiles() -> gtk::Box {
    let tiles = gtk::FlowBox::new();
    tiles.set_selection_mode(gtk::SelectionMode::None);
    tiles.set_homogeneous(true);
    tiles.set_max_children_per_line(6);
    tiles.set_column_spacing(16);
    tiles.set_row_spacing(16);
    tiles.set_halign(gtk::Align::Start);
    let icons = ["budget", "calendar", "receipt", "todo"];
    let mut items = vec![("add", "Blank workbook")];
    items.extend(icons.iter().copied().zip(templates::NAMES));
    for (icon, label) in items {
        let bx = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.add_css_class("tile-preview");
        let img = icons::image(icon, 40);
        img.set_vexpand(true);
        img.set_valign(gtk::Align::Center);
        frame.append(&img);
        bx.append(&frame);
        bx.append(&gtk::Label::new(Some(label)));
        let b = gtk::Button::new();
        b.set_child(Some(&bx));
        b.add_css_class("tile");
        if label == "Blank workbook" {
            b.set_action_name(Some("win.new"));
        } else {
            b.set_action_name(Some("win.template"));
            b.set_action_target_value(Some(&label.to_variant()));
        }
        tiles.insert(&b, -1);
    }
    // The icons expand inside their frames; the row itself keeps its size.
    tiles.set_vexpand(false);
    tiles.set_valign(gtk::Align::Start);
    let bx = gtk::Box::new(gtk::Orientation::Vertical, 0);
    bx.set_vexpand(false);
    bx.append(&tiles);
    bx
}

pub struct Backstage {
    pub root: gtk::Box,
    stack: gtk::Stack,
    nav: Vec<(&'static str, gtk::Button)>,
    recent: gtk::Box,
    info: gtk::Grid,
}

pub fn build() -> Rc<Backstage> {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.add_css_class("backstage");

    let nav_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    nav_box.add_css_class("backstage-nav");
    let sections: &[&[(&str, &str, Target)]] = &[
        &[("back", "Back", Target::Action("win.back"))],
        &[
            ("home", "Home", Target::Page("home")),
            ("newdoc", "New", Target::Page("new")),
            ("open", "Open", Target::Action("win.open")),
        ],
        &[
            ("save", "Save", Target::Action("win.save")),
            ("saveas", "Save As", Target::Action("win.save-as")),
            ("print", "Print", Target::Page("print")),
            ("export", "Export", Target::Page("export")),
            ("share", "Share", Target::Page("share")),
        ],
        &[
            ("info", "Info", Target::Page("info")),
            ("options", "Options", Target::Page("options")),
            ("close", "Close", Target::Action("win.close")),
        ],
    ];
    let mut nav = Vec::new();
    let mut page_buttons = Vec::new();
    for (i, sec) in sections.iter().enumerate() {
        if i > 0 {
            nav_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        for (icon, label, target) in *sec {
            let b = nav_button(icon, label);
            match target {
                Target::Action(a) => b.set_action_name(Some(a)),
                Target::Page(p) => page_buttons.push((*p, b.clone())),
            }
            nav.push((*label, b.clone()));
            nav_box.append(&b);
        }
    }
    root.append(&nav_box);

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(180);
    stack.set_hexpand(true);

    // Home: greeting, new workbook tiles, recent files.
    let (home, main) = page();
    main.append(&page_title(greeting()));
    main.append(&tiles());
    main.append(&subtitle("Recent"));
    let recent = gtk::Box::new(gtk::Orientation::Vertical, 0);
    recent.add_css_class("recent");
    main.append(&recent);
    stack.add_named(&home, Some("home"));

    // New.
    let (new, main) = page();
    main.append(&page_title("New"));
    main.append(&note("Each new workbook opens in its own window."));
    main.append(&tiles());
    stack.add_named(&new, Some("new"));

    // Info.
    let (info_page, main) = page();
    main.append(&page_title("Info"));
    let info = gtk::Grid::new();
    info.add_css_class("info-grid");
    info.set_column_spacing(32);
    info.set_row_spacing(10);
    main.append(&info);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&card(
        "open",
        "Show in Folder",
        "Open the folder that holds this file.",
        "win.show-in-folder",
    ));
    row.append(&card("copy", "Copy Path", "Copy where the file is saved.", "win.copy-path"));
    main.append(&row);
    stack.add_named(&info_page, Some("info"));

    // Print.
    let (print, main) = page();
    main.append(&page_title("Print"));
    main.append(&note(
        "Prints the sheet on screen with its formatting. The print dialog can also \
         save a PDF (choose “Print to File”).",
    ));
    main.append(&card("print", "Print…", "Choose a printer, pages and copies.", "win.print"));
    stack.add_named(&print, Some("print"));

    // Export.
    let (export, main) = page();
    main.append(&page_title("Export"));
    main.append(&card(
        "saveas",
        "Excel Workbook (.xlsx)",
        "Every sheet with values, formulas and formatting.",
        "win.save-as",
    ));
    main.append(&card(
        "csv",
        "CSV (comma separated)",
        "The sheet on screen as plain text, numbers as they are shown.",
        "win.export-csv",
    ));
    main.append(&card(
        "print",
        "PDF",
        "Opens the print dialog: choose “Print to File” and PDF.",
        "win.print",
    ));
    stack.add_named(&export, Some("export"));

    // Share.
    let (share, main) = page();
    main.append(&page_title("Share"));
    main.append(&note("Save the workbook first, then send the file with any app."));
    main.append(&card(
        "open",
        "Show in Folder",
        "Open the folder that holds this file.",
        "win.show-in-folder",
    ));
    main.append(&card("copy", "Copy Path", "Paste it into a chat or an email.", "win.copy-path"));
    main.append(&card(
        "csv",
        "Export as CSV",
        "For apps that cannot read Excel files.",
        "win.export-csv",
    ));
    stack.add_named(&share, Some("share"));

    // Options.
    let (options, main) = page();
    main.append(&page_title("Options"));
    main.append(&crate::options::build());
    stack.add_named(&options, Some("options"));

    root.append(&stack);
    let b = Rc::new(Backstage {
        root,
        stack,
        nav,
        recent,
        info,
    });
    for (p, button) in page_buttons {
        let w = Rc::downgrade(&b);
        button.connect_clicked(move |_| {
            if let Some(b) = w.upgrade() {
                b.show_page(p);
            }
        });
    }
    b.refresh(&[]);
    b
}

impl Backstage {
    /// Show a page and mark its button.
    pub fn show_page(&self, name: &str) {
        self.stack.set_visible_child_name(name);
        for (label, b) in &self.nav {
            let page = match *label {
                "Home" => "home",
                "New" => "new",
                other => &other.to_ascii_lowercase(),
            };
            if page == name {
                b.add_css_class("selected");
            } else {
                b.remove_css_class("selected");
            }
        }
    }

    /// Called when the File view opens: fresh recent files and file facts.
    pub fn refresh(&self, info: &[(&str, String)]) {
        while let Some(c) = self.info.first_child() {
            self.info.remove(&c);
        }
        for (i, (k, v)) in info.iter().enumerate() {
            let key = gtk::Label::new(Some(k));
            key.set_xalign(0.0);
            key.add_css_class("info-key");
            let val = gtk::Label::new(Some(v));
            val.set_xalign(0.0);
            val.set_selectable(true);
            val.set_wrap(true);
            self.info.attach(&key, 0, i as i32, 1, 1);
            self.info.attach(&val, 1, i as i32, 1, 1);
        }
        self.stack.set_transition_type(gtk::StackTransitionType::None);
        self.show_page("home");
        self.stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        self.refresh_recent();
    }

    /// Fill the recent list from the desktop's recently used files.
    fn refresh_recent(&self) {
        while let Some(c) = self.recent.first_child() {
            self.recent.remove(&c);
        }
        let files = document::recent_files(12);
        let head = row(["Name", "Folder", "Modified"]);
        head.add_css_class("recent-head");
        self.recent.append(&head);
        if files.is_empty() {
            let l = gtk::Label::new(Some("Workbooks you open or save show up here."));
            l.set_xalign(0.0);
            l.add_css_class("recent-empty");
            self.recent.append(&l);
        }
        for (path, modified) in files {
            let r = row([&file_name(&path), &folder(&path), &when(&modified)]);
            let b = gtk::Button::new();
            b.set_child(Some(&r));
            b.add_css_class("recent-row");
            b.set_tooltip_text(Some(&path.display().to_string()));
            b.set_action_name(Some("win.open-path"));
            b.set_action_target_value(Some(&path.to_string_lossy().to_variant()));
            self.recent.append(&b);
        }
    }
}

fn row<S: AsRef<str>>(cols: [S; 3]) -> gtk::Box {
    let bx = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bx.set_homogeneous(true);
    for (i, text) in cols.iter().enumerate() {
        let l = gtk::Label::new(Some(text.as_ref()));
        l.set_xalign(0.0);
        l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        if i == 0 {
            l.add_css_class("recent-name");
        }
        bx.append(&l);
    }
    bx
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The folder, with the home folder shown as "~".
fn folder(path: &Path) -> String {
    let dir = path.parent().unwrap_or(path);
    let home = glib::home_dir();
    match dir.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => dir.display().to_string(),
    }
}

fn when(t: &glib::DateTime) -> String {
    let t = t.to_local().unwrap_or_else(|_| t.clone());
    let Ok(now) = glib::DateTime::now_local() else {
        return String::new();
    };
    let fmt = |f: &str| t.format(f).map(|s| s.to_string()).unwrap_or_default();
    let days = (now.ymd().0 as i64 * 400 + now.day_of_year() as i64) - (t.ymd().0 as i64 * 400 + t.day_of_year() as i64);
    match days {
        0 => format!("Today, {}", fmt("%H:%M")),
        1 => format!("Yesterday, {}", fmt("%H:%M")),
        _ => fmt("%-d %b %Y"),
    }
}
