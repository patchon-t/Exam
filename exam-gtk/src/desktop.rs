//! Works out which desktop environment or window manager we are running on,
//! and how the window should look there.

/// Desktops and window managers with their own style rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    Gnome,
    Kde,
    Xfce,
    Cinnamon,
    Mate,
    Budgie,
    Pantheon,
    Cosmic,
    Lxqt,
    Lxde,
    Deepin,
    Hyprland,
    Sway,
    I3,
    Niri,
    /// Other tiling window managers: river, bspwm, dwm, awesome, qtile, xmonad…
    OtherTiling,
    Unknown,
}

/// Groups of desktops that share one stylesheet (data/style/<name>.css).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleFamily {
    /// GNOME, Budgie: Adwaita look, rounded corners, round window buttons.
    Gnome,
    /// KDE Plasma, LXQt: Breeze look, smaller radius, red close button on hover.
    Kde,
    /// XFCE, LXDE: flat and compact.
    Xfce,
    /// Cinnamon, MATE: Mint look.
    Cinnamon,
    /// elementary OS.
    Pantheon,
    /// COSMIC, Deepin: big radius, pill buttons.
    Cosmic,
    /// Hyprland, Sway, i3, niri and other tiling window managers:
    /// no window buttons, square corners, compact.
    Tiling,
    /// Anything we do not recognise.
    Generic,
}

/// Who draws the title bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleBar {
    /// We draw it (GTK header bar), with the quick-access buttons inside.
    Client,
    /// The window manager draws it (X11 only); our quick-access row sits below it.
    Server,
    /// No title bar or window buttons at all (tiling window managers).
    None,
}

impl Desktop {
    /// Match one name from XDG_CURRENT_DESKTOP, XDG_SESSION_DESKTOP or DESKTOP_SESSION.
    pub fn from_name(name: &str) -> Option<Desktop> {
        let n = name.trim().to_ascii_lowercase();
        let d = match n.as_str() {
            "gnome" | "gnome-classic" | "gnome-xorg" | "gnome-flashback" | "ubuntu" | "unity" | "pop" | "zorin" => Desktop::Gnome,
            "kde" | "plasma" | "plasmawayland" | "plasmax11" | "kde-plasma" => Desktop::Kde,
            "xfce" | "xfce4" | "xubuntu" => Desktop::Xfce,
            "x-cinnamon" | "cinnamon" => Desktop::Cinnamon,
            "mate" => Desktop::Mate,
            "budgie" | "budgie-desktop" => Desktop::Budgie,
            "pantheon" => Desktop::Pantheon,
            "cosmic" => Desktop::Cosmic,
            "lxqt" => Desktop::Lxqt,
            "lxde" | "lxsession" => Desktop::Lxde,
            "deepin" | "dde" => Desktop::Deepin,
            "hyprland" => Desktop::Hyprland,
            "sway" | "swayfx" => Desktop::Sway,
            "i3" | "i3wm" => Desktop::I3,
            "niri" => Desktop::Niri,
            "river" | "bspwm" | "dwm" | "awesome" | "qtile" | "xmonad" | "herbstluftwm" | "leftwm" | "spectrwm" | "dwl" | "labwc"
            | "wayfire" => Desktop::OtherTiling,
            _ => return None,
        };
        Some(d)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Desktop::Gnome => "GNOME",
            Desktop::Kde => "KDE Plasma",
            Desktop::Xfce => "Xfce",
            Desktop::Cinnamon => "Cinnamon",
            Desktop::Mate => "MATE",
            Desktop::Budgie => "Budgie",
            Desktop::Pantheon => "Pantheon (elementary OS)",
            Desktop::Cosmic => "COSMIC",
            Desktop::Lxqt => "LXQt",
            Desktop::Lxde => "LXDE",
            Desktop::Deepin => "Deepin",
            Desktop::Hyprland => "Hyprland",
            Desktop::Sway => "Sway",
            Desktop::I3 => "i3",
            Desktop::Niri => "niri",
            Desktop::OtherTiling => "Tiling window manager",
            Desktop::Unknown => "Unknown desktop",
        }
    }

    pub fn family(self) -> StyleFamily {
        match self {
            Desktop::Gnome | Desktop::Budgie => StyleFamily::Gnome,
            Desktop::Kde | Desktop::Lxqt => StyleFamily::Kde,
            Desktop::Xfce | Desktop::Lxde => StyleFamily::Xfce,
            Desktop::Cinnamon | Desktop::Mate => StyleFamily::Cinnamon,
            Desktop::Pantheon => StyleFamily::Pantheon,
            Desktop::Cosmic | Desktop::Deepin => StyleFamily::Cosmic,
            Desktop::Hyprland | Desktop::Sway | Desktop::I3 | Desktop::Niri | Desktop::OtherTiling => StyleFamily::Tiling,
            Desktop::Unknown => StyleFamily::Generic,
        }
    }

    /// Short lowercase id, used as a CSS class (de-<id>) and by --desktop.
    pub fn id(self) -> &'static str {
        match self {
            Desktop::Gnome => "gnome",
            Desktop::Kde => "kde",
            Desktop::Xfce => "xfce",
            Desktop::Cinnamon => "cinnamon",
            Desktop::Mate => "mate",
            Desktop::Budgie => "budgie",
            Desktop::Pantheon => "pantheon",
            Desktop::Cosmic => "cosmic",
            Desktop::Lxqt => "lxqt",
            Desktop::Lxde => "lxde",
            Desktop::Deepin => "deepin",
            Desktop::Hyprland => "hyprland",
            Desktop::Sway => "sway",
            Desktop::I3 => "i3",
            Desktop::Niri => "niri",
            Desktop::OtherTiling => "tiling",
            Desktop::Unknown => "unknown",
        }
    }

    pub const ALL: [Desktop; 17] = [
        Desktop::Gnome,
        Desktop::Kde,
        Desktop::Xfce,
        Desktop::Cinnamon,
        Desktop::Mate,
        Desktop::Budgie,
        Desktop::Pantheon,
        Desktop::Cosmic,
        Desktop::Lxqt,
        Desktop::Lxde,
        Desktop::Deepin,
        Desktop::Hyprland,
        Desktop::Sway,
        Desktop::I3,
        Desktop::Niri,
        Desktop::OtherTiling,
        Desktop::Unknown,
    ];

    /// Parse an id given with --desktop or EXAM_DESKTOP (also accepts the names from_name knows).
    pub fn from_id(id: &str) -> Option<Desktop> {
        let id = id.trim().to_ascii_lowercase();
        Desktop::ALL.into_iter().find(|d| d.id() == id).or_else(|| Desktop::from_name(&id))
    }
}

impl StyleFamily {
    pub fn id(self) -> &'static str {
        match self {
            StyleFamily::Gnome => "gnome",
            StyleFamily::Kde => "kde",
            StyleFamily::Xfce => "xfce",
            StyleFamily::Cinnamon => "cinnamon",
            StyleFamily::Pantheon => "pantheon",
            StyleFamily::Cosmic => "cosmic",
            StyleFamily::Tiling => "tiling",
            StyleFamily::Generic => "generic",
        }
    }

    /// Window-button layout that desktop uses out of the box. Only applied when
    /// the desktop was chosen with --desktop (the real desktop's own setting wins otherwise).
    pub fn native_button_layout(self) -> &'static str {
        match self {
            StyleFamily::Gnome => ":close",
            StyleFamily::Pantheon => "close:maximize",
            StyleFamily::Cosmic => ":minimize,maximize,close",
            StyleFamily::Tiling => ":",
            _ => ":minimize,maximize,close",
        }
    }

    /// Compact desktops get smaller ribbon icons.
    pub fn compact(self) -> bool {
        matches!(self, StyleFamily::Xfce | StyleFamily::Tiling)
    }
}

/// Everything the window needs to know about where it runs.
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub desktop: Desktop,
    pub family: StyleFamily,
    pub titlebar: TitleBar,
    pub wayland: bool,
    /// True when the desktop came from --desktop / EXAM_DESKTOP rather than detection.
    pub forced: bool,
}

/// Detect the desktop from environment variables. `env` is a lookup function so tests can fake it.
pub fn detect(env: impl Fn(&str) -> Option<String>) -> Desktop {
    let set = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    // Window managers announce themselves with their own variables.
    if set("HYPRLAND_INSTANCE_SIGNATURE") {
        return Desktop::Hyprland;
    }
    if set("NIRI_SOCKET") {
        return Desktop::Niri;
    }
    if set("SWAYSOCK") {
        return Desktop::Sway; // Sway also sets I3SOCK, so check it first.
    }
    for key in ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP", "DESKTOP_SESSION"] {
        if let Some(v) = env(key) {
            // XDG_CURRENT_DESKTOP can be a list such as "Budgie:GNOME"; the first match wins.
            // DESKTOP_SESSION can be a path such as /usr/share/xsessions/plasma.
            for part in v.split(':') {
                let part = part.rsplit('/').next().unwrap_or(part);
                if let Some(d) = Desktop::from_name(part) {
                    return d;
                }
            }
        }
    }
    if set("I3SOCK") {
        return Desktop::I3;
    }
    if set("KDE_FULL_SESSION") {
        return Desktop::Kde;
    }
    if set("GNOME_DESKTOP_SESSION_ID") {
        return Desktop::Gnome;
    }
    Desktop::Unknown
}

/// Choose who draws the title bar.
pub fn choose_titlebar(desktop: Desktop, wayland: bool, requested: Option<TitleBar>) -> TitleBar {
    let wanted = requested.unwrap_or(match desktop.family() {
        StyleFamily::Tiling => TitleBar::None,
        // These desktops draw their own title bars around normal apps on X11.
        StyleFamily::Kde | StyleFamily::Xfce | StyleFamily::Cinnamon => TitleBar::Server,
        _ => TitleBar::Client,
    });
    // GTK 4 cannot ask a Wayland compositor for server-side title bars.
    if wanted == TitleBar::Server && wayland {
        TitleBar::Client
    } else {
        wanted
    }
}

pub fn parse_titlebar(s: &str) -> Option<TitleBar> {
    match s.trim().to_ascii_lowercase().as_str() {
        "client" | "csd" => Some(TitleBar::Client),
        "server" | "ssd" => Some(TitleBar::Server),
        "none" | "off" => Some(TitleBar::None),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn detects_desktops() {
        assert_eq!(detect(env(&[("XDG_CURRENT_DESKTOP", "GNOME")])), Desktop::Gnome);
        assert_eq!(detect(env(&[("XDG_CURRENT_DESKTOP", "ubuntu:GNOME")])), Desktop::Gnome);
        assert_eq!(detect(env(&[("XDG_CURRENT_DESKTOP", "KDE")])), Desktop::Kde);
        assert_eq!(detect(env(&[("XDG_CURRENT_DESKTOP", "XFCE")])), Desktop::Xfce);
        assert_eq!(detect(env(&[("XDG_CURRENT_DESKTOP", "X-Cinnamon")])), Desktop::Cinnamon);
        assert_eq!(detect(env(&[("XDG_CURRENT_DESKTOP", "Budgie:GNOME")])), Desktop::Budgie);
        assert_eq!(detect(env(&[("XDG_CURRENT_DESKTOP", "COSMIC")])), Desktop::Cosmic);
        assert_eq!(detect(env(&[("DESKTOP_SESSION", "/usr/share/xsessions/plasma")])), Desktop::Kde);
        assert_eq!(detect(env(&[])), Desktop::Unknown);
    }

    #[test]
    fn window_manager_variables_win() {
        assert_eq!(
            detect(env(&[("HYPRLAND_INSTANCE_SIGNATURE", "abc"), ("XDG_CURRENT_DESKTOP", "GNOME")])),
            Desktop::Hyprland
        );
        assert_eq!(detect(env(&[("SWAYSOCK", "/run/s"), ("I3SOCK", "/run/s")])), Desktop::Sway);
        assert_eq!(detect(env(&[("I3SOCK", "/run/i3")])), Desktop::I3);
        assert_eq!(detect(env(&[("NIRI_SOCKET", "/run/n")])), Desktop::Niri);
        assert_eq!(detect(env(&[("XDG_CURRENT_DESKTOP", "bspwm")])), Desktop::OtherTiling);
    }

    #[test]
    fn titlebar_choice() {
        assert_eq!(choose_titlebar(Desktop::Hyprland, true, None), TitleBar::None);
        assert_eq!(choose_titlebar(Desktop::Kde, false, None), TitleBar::Server);
        assert_eq!(choose_titlebar(Desktop::Kde, true, None), TitleBar::Client);
        assert_eq!(choose_titlebar(Desktop::Gnome, false, None), TitleBar::Client);
        assert_eq!(choose_titlebar(Desktop::Gnome, true, Some(TitleBar::Server)), TitleBar::Client);
        assert_eq!(choose_titlebar(Desktop::Gnome, false, Some(TitleBar::None)), TitleBar::None);
    }

    #[test]
    fn ids_round_trip() {
        for d in Desktop::ALL {
            assert_eq!(Desktop::from_id(d.id()), Some(d));
        }
        assert_eq!(Desktop::from_id("Plasma"), Some(Desktop::Kde));
    }
}
