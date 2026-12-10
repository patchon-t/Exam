//! Icons: Fluent UI System Icons (MIT, Microsoft), bundled in the GResource.
//!
//! Plain icons are "symbolic", so GTK recolours them to the text colour.
//! Painted icons (Excel-style colour) come in a light and a dark file; this
//! module swaps them when the theme changes.

use crate::theme;
use gtk::{gdk, glib, prelude::*};
use std::cell::RefCell;

thread_local! {
    static PAINTED: RefCell<Vec<(glib::WeakRef<gtk::Image>, String)>> = const { RefCell::new(Vec::new()) };
}

/// Make the bundled icons findable by name. Call once after the display is open.
pub fn init() {
    let display = gdk::Display::default().expect("no display");
    let icons = gtk::IconTheme::for_display(&display);
    icons.add_resource_path(&format!("{}/icons", theme::RESOURCE));
    theme::on_change(|dark| {
        PAINTED.with(|p| {
            p.borrow_mut().retain(|(weak, name)| match weak.upgrade() {
                Some(img) => {
                    img.set_icon_name(Some(&painted_name(name, dark)));
                    true
                }
                None => false,
            })
        })
    });
}

fn painted_name(name: &str, dark: bool) -> String {
    format!("exam-{name}-{}", if dark { "dark" } else { "light" })
}

fn is_painted(name: &str) -> bool {
    gdk::Display::default()
        .map(|d| gtk::IconTheme::for_display(&d).has_icon(&format!("exam-{name}-light")))
        .unwrap_or(false)
}

/// Commands shown as characters instead of a picture.
fn glyph(name: &str) -> Option<&'static str> {
    match name {
        "fx" => Some("fx"),
        "baht" => Some("฿"),
        "comma" => Some("000"),
        "z100" => Some("100%"),
        _ => None,
    }
}

pub fn image(name: &str, size: i32) -> gtk::Image {
    let img = gtk::Image::new();
    img.set_pixel_size(size);
    if is_painted(name) {
        img.set_icon_name(Some(&painted_name(name, theme::is_dark())));
        // Greyed by CSS when Options asks for plain icons.
        img.add_css_class("painted");
        PAINTED.with(|p| p.borrow_mut().push((img.downgrade(), name.to_string())));
    } else {
        img.set_icon_name(Some(&format!("exam-{name}-symbolic")));
    }
    img
}

/// An icon, or a short text label for the few commands that have no icon.
pub fn widget(name: &str, size: i32) -> gtk::Widget {
    if let Some(text) = glyph(name) {
        let l = gtk::Label::new(Some(text));
        l.add_css_class("icon-glyph");
        l.add_css_class(&format!("glyph-{name}"));
        l.set_size_request(size, size);
        if size > 24 {
            l.add_css_class("large");
        }
        return l.upcast();
    }
    image(name, size).upcast()
}
