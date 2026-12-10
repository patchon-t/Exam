//! Stylesheets and light/dark mode.
//!
//! Three stylesheets are loaded: colors-light.css or colors-dark.css (colour
//! names), base.css (the layout of every part) and one desktop stylesheet
//! (gnome.css, kde.css, …) that adjusts corners, spacing and window buttons.

use crate::{
    desktop::{Profile, StyleFamily},
    settings::{self, Accent, Animations},
};
use gtk::{gdk, gio, glib, prelude::*};
use std::cell::RefCell;

pub const RESOURCE: &str = "/io/github/patchon_t/Exam";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    /// Follow the system setting.
    System,
    Light,
    Dark,
}

struct State {
    colors: gtk::CssProvider,
    family: gtk::CssProvider,
    accent: gtk::CssProvider,
    scheme: Scheme,
    /// The desktop's own animation setting, before Options changed it.
    system_animations: bool,
    dark: bool,
    listeners: Vec<Box<dyn Fn(bool)>>,
    _portal: Option<(gio::DBusConnection, gio::SignalSubscriptionId)>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn add_provider(display: &gdk::Display, path: &str, priority: u32) -> gtk::CssProvider {
    let p = gtk::CssProvider::new();
    p.load_from_resource(&format!("{RESOURCE}/style/{path}"));
    gtk::style_context_add_provider_for_display(display, &p, priority);
    p
}

/// Load the stylesheets and start following the system's light/dark setting.
pub fn init(profile: &Profile, scheme: Scheme) {
    let display = gdk::Display::default().expect("no display");
    let prio = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION;
    let dark = match scheme {
        Scheme::Light => false,
        Scheme::Dark => true,
        Scheme::System => system_prefers_dark().unwrap_or_else(theme_name_is_dark),
    };
    let colors = add_provider(&display, if dark { "colors-dark.css" } else { "colors-light.css" }, prio);
    add_provider(&display, "base.css", prio + 1);
    let family = add_provider(&display, &format!("{}.css", profile.family.id()), prio + 2);
    // Accent colours override the ones in colors-*.css.
    let accent = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(&display, &accent, prio + 3);
    let system_animations = gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations());
    if let Some(s) = gtk::Settings::default() {
        s.set_gtk_application_prefer_dark_theme(dark);
    }
    // Always listen, so choosing "System" in Options later follows it too.
    let portal = watch_portal();
    STATE.with(|st| {
        *st.borrow_mut() = Some(State {
            colors,
            family,
            accent,
            scheme,
            system_animations,
            dark,
            listeners: Vec::new(),
            _portal: portal,
        });
    });
    let s = settings::get();
    load_accent(s.accent);
    set_animations(s.animations);
}

/// Light, dark or follow the system (File → Options).
pub fn set_scheme(scheme: Scheme) {
    STATE.with(|st| {
        if let Some(s) = st.borrow_mut().as_mut() {
            s.scheme = scheme;
        }
    });
    set_dark(match scheme {
        Scheme::Light => false,
        Scheme::Dark => true,
        Scheme::System => system_prefers_dark().unwrap_or_else(theme_name_is_dark),
    });
}

/// Load another desktop's stylesheet (File → Options → Window style).
pub fn set_family(family: StyleFamily) {
    STATE.with(|st| {
        if let Some(s) = st.borrow().as_ref() {
            s.family.load_from_resource(&format!("{RESOURCE}/style/{}.css", family.id()));
        }
    });
}

/// File → Options → Accent colour.
pub fn set_accent(accent: Accent) {
    load_accent(accent);
    notify(is_dark());
}

fn load_accent(accent: Accent) {
    let (main, on, ink_light, ink_dark) = accent.colors();
    let css = if accent == Accent::Green {
        String::new()
    } else {
        let ink = if is_dark() { ink_dark } else { ink_light };
        format!(
            "@define-color exam_accent {main};\n@define-color exam_on_accent {on};\n\
             @define-color exam_accent_ink {ink};\n@define-color exam_press alpha({main}, 0.28);\n\
             .backstage-nav separator {{ background-color: alpha({on}, 0.2); }}\n"
        )
    };
    STATE.with(|st| {
        if let Some(s) = st.borrow().as_ref() {
            s.accent.load_from_string(&css);
        }
    });
}

pub fn set_animations(a: Animations) {
    let system = STATE.with(|st| st.borrow().as_ref().is_none_or(|s| s.system_animations));
    if let Some(s) = gtk::Settings::default() {
        s.set_gtk_enable_animations(match a {
            Animations::System => system,
            Animations::On => true,
            Animations::Off => false,
        });
    }
}

fn scheme() -> Scheme {
    STATE.with(|st| st.borrow().as_ref().map_or(Scheme::System, |s| s.scheme))
}

pub fn is_dark() -> bool {
    STATE.with(|st| st.borrow().as_ref().is_some_and(|s| s.dark))
}

/// Run `f` now and again whenever light/dark mode changes.
pub fn on_change(f: impl Fn(bool) + 'static) {
    f(is_dark());
    STATE.with(|st| {
        if let Some(s) = st.borrow_mut().as_mut() {
            s.listeners.push(Box::new(f));
        }
    });
}

pub fn set_dark(dark: bool) {
    let changed = STATE.with(|st| {
        let mut b = st.borrow_mut();
        let Some(s) = b.as_mut() else { return false };
        if s.dark == dark {
            return false;
        }
        s.dark = dark;
        s.colors.load_from_resource(&format!(
            "{RESOURCE}/style/{}",
            if dark { "colors-dark.css" } else { "colors-light.css" }
        ));
        true
    });
    if !changed {
        return;
    }
    if let Some(s) = gtk::Settings::default() {
        s.set_gtk_application_prefer_dark_theme(dark);
    }
    load_accent(settings::get().accent);
    notify(dark);
}

/// Tell the listeners (icons, the grid, windows) that colours changed.
fn notify(dark: bool) {
    // Take the listeners out while calling them, so a listener may register another.
    let listeners = STATE.with(|st| {
        st.borrow_mut()
            .as_mut()
            .map(|s| std::mem::take(&mut s.listeners))
            .unwrap_or_default()
    });
    for l in &listeners {
        l(dark);
    }
    STATE.with(|st| {
        if let Some(s) = st.borrow_mut().as_mut() {
            let added = std::mem::take(&mut s.listeners);
            s.listeners = listeners;
            s.listeners.extend(added);
        }
    });
}

/// Fallback for desktops whose portal has no colour-scheme setting
/// (common on Xfce, MATE, Cinnamon): look at the GTK theme name.
fn theme_name_is_dark() -> bool {
    gtk::Settings::default()
        .and_then(|s| s.gtk_theme_name())
        .is_some_and(|n| n.to_ascii_lowercase().contains("dark"))
}

const PORTAL_BUS: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_IFACE: &str = "org.freedesktop.portal.Settings";

fn unwrap_variant(mut v: glib::Variant) -> glib::Variant {
    while let Some(inner) = v.as_variant() {
        v = inner;
    }
    v
}

/// 1 = prefer dark, 2 = prefer light, 0 = no preference (freedesktop appearance spec).
fn scheme_value_is_dark(v: &glib::Variant) -> Option<bool> {
    match unwrap_variant(v.clone()).get::<u32>()? {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// Ask the desktop portal (works on GNOME, KDE, COSMIC, Hyprland with a portal, …).
fn system_prefers_dark() -> Option<bool> {
    let bus = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()?;
    for method in ["ReadOne", "Read"] {
        let reply = bus.call_sync(
            Some(PORTAL_BUS),
            PORTAL_PATH,
            PORTAL_IFACE,
            method,
            Some(&("org.freedesktop.appearance", "color-scheme").to_variant()),
            Some(glib::VariantTy::new("(v)").unwrap()),
            gio::DBusCallFlags::NONE,
            500,
            None::<&gio::Cancellable>,
        );
        if let Ok(r) = reply {
            return scheme_value_is_dark(&r.child_value(0));
        }
    }
    None
}

fn watch_portal() -> Option<(gio::DBusConnection, gio::SignalSubscriptionId)> {
    let bus = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()?;
    #[allow(deprecated)]
    let id = bus.signal_subscribe(
        Some(PORTAL_BUS),
        Some(PORTAL_IFACE),
        Some("SettingChanged"),
        Some(PORTAL_PATH),
        None,
        gio::DBusSignalFlags::NONE,
        |_conn, _sender, _path, _iface, _signal, params| {
            let (ns, key) = (params.child_value(0), params.child_value(1));
            if ns.str() == Some("org.freedesktop.appearance") && key.str() == Some("color-scheme") {
                if scheme() != Scheme::System {
                    return;
                }
                let dark = scheme_value_is_dark(&params.child_value(2)).unwrap_or_else(theme_name_is_dark);
                // Signals arrive on the main context, so we can touch GTK here.
                set_dark(dark);
            }
        },
    );
    Some((bus, id))
}
