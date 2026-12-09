//! File → Options: how Exam looks. Changes apply at once to every window
//! and are kept for the next start (see settings.rs).

use crate::{
    desktop::{self, Desktop},
    settings::{self, Accent, Animations},
    theme::{self, Scheme},
    window,
};
use gtk::prelude::*;

/// Window styles offered, with the desktop whose look each one copies.
const STYLES: [(&str, Desktop); 7] = [
    ("GNOME", Desktop::Gnome),
    ("KDE Plasma", Desktop::Kde),
    ("Xfce", Desktop::Xfce),
    ("Cinnamon / MATE", Desktop::Cinnamon),
    ("elementary OS", Desktop::Pantheon),
    ("COSMIC", Desktop::Cosmic),
    ("Tiling (Hyprland, Sway, i3)", Desktop::Hyprland),
];

fn row(grid: &gtk::Grid, y: i32, label: &str, detail: &str, control: &impl IsA<gtk::Widget>) {
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let l = gtk::Label::new(Some(label));
    l.add_css_class("option-label");
    l.set_xalign(0.0);
    text.append(&l);
    if !detail.is_empty() {
        let d = gtk::Label::new(Some(detail));
        d.add_css_class("card-detail");
        d.set_xalign(0.0);
        d.set_wrap(true);
        d.set_max_width_chars(48);
        text.append(&d);
    }
    text.set_valign(gtk::Align::Center);
    text.set_hexpand(true);
    grid.attach(&text, 0, y, 1, 1);
    control.set_valign(gtk::Align::Center);
    control.set_halign(gtk::Align::End);
    grid.attach(control, 1, y, 1, 1);
}

fn dropdown(items: &[&str], selected: usize, on_change: impl Fn(usize) + 'static) -> gtk::DropDown {
    let d = gtk::DropDown::from_strings(items);
    d.set_selected(selected as u32);
    d.connect_selected_notify(move |d| on_change(d.selected() as usize));
    d
}

pub fn build() -> gtk::Box {
    let s = settings::get();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
    root.add_css_class("options");
    let heading = gtk::Label::new(Some("Appearance"));
    heading.add_css_class("backstage-subtitle");
    heading.set_xalign(0.0);
    root.append(&heading);

    let grid = gtk::Grid::new();
    grid.add_css_class("option-grid");
    grid.set_row_spacing(18);
    grid.set_column_spacing(40);

    // Window style.
    let detected = desktop::detect(|k| std::env::var(k).ok());
    let auto = format!("Automatic ({})", detected.display_name());
    let mut names = vec![auto.as_str()];
    names.extend(STYLES.iter().map(|(n, _)| *n));
    let current = s
        .style
        .and_then(|d| STYLES.iter().position(|(_, x)| x.family() == d.family()))
        .map_or(0, |i| i + 1);
    let style = dropdown(&names, current, |i| {
        let choice = if i == 0 { None } else { Some(STYLES[i - 1].1) };
        settings::update(|s| s.style = choice);
        window::apply_style(choice);
    });
    row(
        &grid,
        0,
        "Window style",
        "Corners, window buttons and spacing of a desktop. The ribbon size and \
         the kind of title bar change in windows opened after this.",
        &style,
    );

    // Light or dark.
    let schemes = [Scheme::System, Scheme::Light, Scheme::Dark];
    let scheme = dropdown(
        &["Follow the system", "Light", "Dark"],
        schemes.iter().position(|x| *x == s.scheme).unwrap_or(0),
        move |i| {
            settings::update(|s| s.scheme = schemes[i]);
            theme::set_scheme(schemes[i]);
        },
    );
    row(&grid, 1, "Colour mode", "", &scheme);

    // Accent colour: a row of round swatches.
    let swatches = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let mut first: Option<gtk::ToggleButton> = None;
    for a in Accent::ALL {
        let b = gtk::ToggleButton::new();
        b.add_css_class("accent-swatch");
        b.set_tooltip_text(Some(a.name()));
        let css = gtk::CssProvider::new();
        css.load_from_string(&format!(".accent-swatch {{ background: {}; }}", a.colors().0));
        #[allow(deprecated)]
        b.style_context().add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 10);
        match &first {
            Some(f) => b.set_group(Some(f)),
            None => first = Some(b.clone()),
        }
        b.set_active(a == s.accent);
        b.connect_toggled(move |b| {
            if b.is_active() {
                settings::update(|s| s.accent = a);
                theme::set_accent(a);
            }
        });
        swatches.append(&b);
    }
    row(
        &grid,
        2,
        "Accent colour",
        "Buttons, the File view and the selected cells.",
        &swatches,
    );

    // Icons.
    let icons = dropdown(&["Colourful", "Plain (grey)"], s.plain_icons as usize, |i| {
        let plain = i == 1;
        settings::update(|s| s.plain_icons = plain);
        window::apply_plain_icons(plain);
    });
    row(&grid, 3, "Icons", "Coloured icons as in Excel, or quiet grey ones.", &icons);

    // Animations.
    let kinds = [Animations::System, Animations::On, Animations::Off];
    let anim = dropdown(
        &["Follow the system", "On", "Off"],
        kinds.iter().position(|x| *x == s.animations).unwrap_or(0),
        move |i| {
            settings::update(|s| s.animations = kinds[i]);
            theme::set_animations(kinds[i]);
        },
    );
    row(
        &grid,
        4,
        "Animations",
        "Sliding ribbon tabs and pages, fading menus. Some desktops turn them off \
         to save power; “On” shows them anyway.",
        &anim,
    );

    root.append(&grid);
    root
}
