//! The File view: opens over the window when you click File (Esc goes back).

use crate::icons;
use gtk::{glib, prelude::*};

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

pub fn build() -> gtk::Box {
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
            let action = if *label == "Back" { "win.back" } else { "win.command" };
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
        b.set_action_name(Some("win.command"));
        b.set_action_target_value(Some(&label.to_variant()));
        tiles.append(&b);
    }
    main.append(&tiles);

    let recent = gtk::Grid::new();
    recent.add_css_class("recent");
    recent.set_column_homogeneous(true);
    let rows = [
        ["Name", "Folder", "Modified"],
        ["Budget 2027.exam", "~/Documents", "Today, 14:02"],
        ["Grades M6.xlsx", "~/School", "Yesterday"],
        ["Club members.csv", "~/Downloads", "3 Dec 2026"],
    ];
    for (r, row) in rows.iter().enumerate() {
        for (c, text) in row.iter().enumerate() {
            let l = gtk::Label::new(Some(text));
            l.set_xalign(0.0);
            l.add_css_class(if r == 0 { "recent-head" } else { "recent-cell" });
            recent.attach(&l, c as i32, r as i32, 1, 1);
        }
    }
    main.append(&recent);

    let scroller = gtk::ScrolledWindow::new();
    scroller.set_child(Some(&main));
    scroller.set_hexpand(true);
    root.append(&scroller);
    root
}
