# Exam

A spreadsheet app for Linux, with an Office-style ribbon. Exam is part of the **Door for Penguin** project.

- **Language:** Rust, with GTK 4 (no libadwaita, so it can look the same on every desktop)
- **Look:** primary colour `#3FDE71`, Microsoft's open-source [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (MIT), some painted with Excel-style colour
- **Desktops:** its own style for GNOME, KDE Plasma, Xfce, Cinnamon, MATE, Budgie, elementary OS, COSMIC, LXQt, LXDE, Deepin, Hyprland, Sway, i3, niri and other tiling window managers
- **Status:** step 2 of 9 done: the window with every part in place. There is no spreadsheet logic yet.

![Exam on GNOME](docs/screenshots/gnome-light.png)

## Build and run

You need Rust (1.87 or newer) and the GTK 4 development files (4.14 or newer).

Ubuntu / Debian:

```bash
sudo apt install libgtk-4-dev build-essential
```

Fedora:

```bash
sudo dnf install gtk4-devel gcc
```

Arch / Manjaro:

```bash
sudo pacman -S gtk4 base-devel
```

Then build and start the app:

```bash
cargo run --release
```

## Desktop styles

The app detects the desktop it runs on and picks a matching style: corner radius, spacing, window buttons, and who draws the title bar. To preview another desktop's style:

```bash
cargo run -- --desktop kde
```

```bash
cargo run -- --desktop hyprland --dark
```

Run `cargo run -- --help` to see every option. `--print-desktop` shows what was detected.

![The style on each desktop](docs/screenshots/desktop-styles.png)

## Project layout

| Path | What it is |
|---|---|
| `exam-core/` | Spreadsheet engine, no user interface code (cell names and number display so far) |
| `exam-gtk/src/` | The GTK app: `window.rs`, `ribbon.rs`, `grid_view.rs`, `backstage.rs` (File view), `desktop.rs` (desktop detection), `theme.rs` (stylesheets, light/dark), `icons.rs` |
| `exam-gtk/data/style/` | Stylesheets: `base.css`, colours, and one file for each desktop family |
| `exam-gtk/data/icons/` | Fluent icons, built by `tools/paint_icons.py` |
| `docs/` | [Design](docs/DESIGN.md), [interactive mockup](docs/mockup.html), screenshots, licence notices |
