//! The File view: opens over the window when you click File (Esc goes back).

use crate::{document, icons};
use gtk::{glib, prelude::*};
use std::path::Path;

fn nav_button(icon: &str, label: &str, action: &str) -> gtk::Button {
    let bx = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    bx.append(&icons::image(icon, 18));
    bx.append(&gtk::Label::new(Some(label)));
    let b = gtk::Button::new();
    b.set_child(Some(&bx));
    if action == "win.command" {
        b.set_action_name(Some(action));
        b.set_action_target_value(Some(&label.to_variant()));
    } else {
        b.set_action_name(Some(action));
    }
    b
}

fn greeting() -> &'static str {
    match glib::DateTime::now_local().map(|d| d.hour()).unwrap_or(12) {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

pub struct Backstage {
    pub root: gtk::Box,
    recent: gtk::Box,
}

pub fn build() -> Backstage {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.add_css_class("backstage");

    let nav = gtk::Box::new(gtk::Orientation::Vertical, 0);
    nav.add_css_class("backstage-nav");
    let sections: &[&[(&str, &str)]] = &[
        &[("back", "Back")],
        &[("home", "Home"), ("newdoc", "New"), ("open", "Open")],
        &[
            ("save", "Save"),
            ("saveas", "Save As"),
            ("print", "Print"),
            ("export", "Export"),
            ("share", "Share"),
        ],
        &[("info", "Info"), ("options", "Options")],
    ];
    for (i, sec) in sections.iter().enumerate() {
        if i > 0 {
            nav.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        for (icon, label) in *sec {
            let action = match *label {
                "Back" => "win.back",
                "New" => "win.new",
                "Open" => "win.open",
                "Save" => "win.save",
                "Save As" => "win.save-as",
                _ => "win.command",
            };
            nav.append(&nav_button(icon, label, action));
        }
    }
    root.append(&nav);

    let main = gtk::Box::new(gtk::Orientation::Vertical, 18);
    main.add_css_class("backstage-main");
    let title = gtk::Label::new(Some(greeting()));
    title.add_css_class("backstage-title");
    title.set_xalign(0.0);
    main.append(&title);

    let tiles = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    tiles.set_halign(gtk::Align::Start);
    tiles.set_vexpand(false);
    for (icon, label) in [
        ("add", "Blank workbook"),
        ("budget", "Monthly budget"),
        ("calendar", "Timetable"),
        ("receipt", "Invoice"),
        ("todo", "To-do list"),
    ] {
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
        match label {
            "Blank workbook" => b.set_action_name(Some("win.new")),
            "Monthly budget" => b.set_action_name(Some("win.sample")),
            _ => {
                b.set_action_name(Some("win.command"));
                b.set_action_target_value(Some(&label.to_variant()));
            }
        }
        tiles.append(&b);
    }
    main.append(&tiles);

    let recent_title = gtk::Label::new(Some("Recent"));
    recent_title.add_css_class("backstage-subtitle");
    recent_title.set_xalign(0.0);
    main.append(&recent_title);
    let recent = gtk::Box::new(gtk::Orientation::Vertical, 0);
    recent.add_css_class("recent");
    main.append(&recent);

    let scroller = gtk::ScrolledWindow::new();
    scroller.set_child(Some(&main));
    scroller.set_hexpand(true);
    root.append(&scroller);
    let b = Backstage { root, recent };
    b.refresh();
    b
}

impl Backstage {
    /// Fill the recent list from the desktop's recently used files.
    pub fn refresh(&self) {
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
