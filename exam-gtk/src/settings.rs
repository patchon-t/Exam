//! The user's choices from File → Options, kept in
//! ~/.config/exam/settings.ini.

use crate::{desktop::Desktop, theme::Scheme};
use gtk::glib;
use std::{cell::RefCell, path::PathBuf};

/// Colours for buttons, the File view and selections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    Green,
    Blue,
    Purple,
    Orange,
    Pink,
    Graphite,
}

impl Accent {
    pub const ALL: [Accent; 6] = [
        Accent::Green,
        Accent::Blue,
        Accent::Purple,
        Accent::Orange,
        Accent::Pink,
        Accent::Graphite,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Accent::Green => "Green",
            Accent::Blue => "Blue",
            Accent::Purple => "Purple",
            Accent::Orange => "Orange",
            Accent::Pink => "Pink",
            Accent::Graphite => "Graphite",
        }
    }

    /// (accent, text on accent, ink in light mode, ink in dark mode)
    pub fn colors(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Accent::Green => ("#3FDE71", "#0B3B1B", "#178A3F", "#5EE88A"),
            Accent::Blue => ("#5AA2FF", "#06264F", "#1A62C4", "#86BBFF"),
            Accent::Purple => ("#B48CF5", "#2A0F55", "#6B3FC2", "#C9AAFF"),
            Accent::Orange => ("#FFA24C", "#4A2300", "#B35A00", "#FFBA7A"),
            Accent::Pink => ("#F57A9C", "#4D0620", "#C2275A", "#FF9DB8"),
            Accent::Graphite => ("#A7B0BA", "#1B1F24", "#4F5964", "#C4CBD3"),
        }
    }
}

/// Plays transitions (sliding pages, fading) or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Animations {
    /// Use the desktop's setting.
    System,
    On,
    Off,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Window style of another desktop, or None to match the real one.
    pub style: Option<Desktop>,
    pub scheme: Scheme,
    pub accent: Accent,
    /// Grey icons instead of coloured ones.
    pub plain_icons: bool,
    pub animations: Animations,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            style: None,
            scheme: Scheme::System,
            accent: Accent::Green,
            plain_icons: false,
            animations: Animations::System,
        }
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Settings>> = const { RefCell::new(None) };
}

fn file() -> PathBuf {
    glib::user_config_dir().join("exam").join("settings.ini")
}

const GROUP: &str = "Appearance";

/// The saved settings (read once).
pub fn get() -> Settings {
    CURRENT.with(|c| c.borrow_mut().get_or_insert_with(load).clone())
}

/// Change the settings and save them.
pub fn update(f: impl FnOnce(&mut Settings)) -> Settings {
    let mut s = get();
    f(&mut s);
    CURRENT.with(|c| *c.borrow_mut() = Some(s.clone()));
    save(&s);
    s
}

fn load() -> Settings {
    let mut s = Settings::default();
    let kf = glib::KeyFile::new();
    if kf.load_from_file(file(), glib::KeyFileFlags::NONE).is_err() {
        return s;
    }
    let read = |key: &str| kf.string(GROUP, key).ok().map(|v| v.to_string());
    if let Some(v) = read("window-style") {
        s.style = Desktop::from_id(&v);
    }
    s.scheme = match read("colour-scheme").as_deref() {
        Some("light") => Scheme::Light,
        Some("dark") => Scheme::Dark,
        _ => Scheme::System,
    };
    if let Some(v) = read("accent") {
        s.accent = Accent::ALL
            .into_iter()
            .find(|a| a.name().eq_ignore_ascii_case(&v))
            .unwrap_or(Accent::Green);
    }
    s.plain_icons = read("icons").as_deref() == Some("plain");
    s.animations = match read("animations").as_deref() {
        Some("on") => Animations::On,
        Some("off") => Animations::Off,
        _ => Animations::System,
    };
    s
}

fn save(s: &Settings) {
    let kf = glib::KeyFile::new();
    kf.set_string(GROUP, "window-style", s.style.map(Desktop::id).unwrap_or("auto"));
    kf.set_string(
        GROUP,
        "colour-scheme",
        match s.scheme {
            Scheme::System => "system",
            Scheme::Light => "light",
            Scheme::Dark => "dark",
        },
    );
    kf.set_string(GROUP, "accent", &s.accent.name().to_ascii_lowercase());
    kf.set_string(GROUP, "icons", if s.plain_icons { "plain" } else { "colour" });
    kf.set_string(
        GROUP,
        "animations",
        match s.animations {
            Animations::System => "system",
            Animations::On => "on",
            Animations::Off => "off",
        },
    );
    let path = file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = kf.save_to_file(&path) {
        eprintln!("exam: could not save settings to {}: {e}", path.display());
    }
}
