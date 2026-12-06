# Exam

A spreadsheet app for Linux, with an Office-style ribbon. Exam is part of the **Door for Penguin** project.

- **Language:** Rust, with GTK 4 (no libadwaita, so it can look the same on every desktop)
- **Look:** primary colour `#3FDE71`, Microsoft's open-source [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (MIT), some painted with Excel-style colour
- **Desktops:** its own style for GNOME, KDE Plasma, Xfce, Cinnamon, MATE, Budgie, elementary OS, COSMIC, LXQt, LXDE, Deepin, Hyprland, Sway, i3, niri and other tiling window managers
- **Files:** Excel's **.xlsx is the default format**. Exam opens `.xlsx`, `.xlsm`, `.xlsb`, `.xls` and `.ods`, and always saves `.xlsx`
- **Status:** type values and formulas, and open and save files. Formulas are calculated as you type. Formatting from the Home tab comes next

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

Open a file from the command line (each file gets its own window):

```bash
cargo run --release -- "Budget 2027.xlsx"
```

## AppImage

GitHub Actions builds Exam as an AppImage (one file, no install) on every push: open the repository's **Actions** tab, pick the latest *AppImage* run, and download **Exam-AppImage** under *Artifacts*. Pushing a tag such as `v0.1.0` also attaches the AppImage to a release.

```bash
chmod +x Exam-0.0.1-beta-x86_64.AppImage
./Exam-0.0.1-beta-x86_64.AppImage
```

It needs glibc 2.39 or newer (Ubuntu 24.04, Fedora 40, Debian 13, Arch and newer). To build it yourself: `tools/build-appimage.sh`.

## Typing in cells

| | |
|---|---|
| Fill a cell | Just type, then Enter (down), Tab (right) or an arrow key. Esc cancels |
| Change a cell | F2, a double-click, or the formula bar |
| Numbers | `1200`, `1,200.50`, `-3`, `(100)` (negative), `50%` (0.5), `1e6` |
| TRUE / FALSE | `true`, `false` in any case |
| Text that looks like a number | Start with an apostrophe: `'007` |
| Formulas | Start with `=`, for example `=SUM(B2:B9)` or `=IF(E2>1000,"high","ok")`. See *Formulas* below |
| Clear | Delete (bold and fill colour stay) |
| Undo / Redo | Ctrl+Z / Ctrl+Y (or Ctrl+Shift+Z) |
| Copy / Cut / Paste | Ctrl+C / Ctrl+X / Ctrl+V. Inside Exam, formulas move with the cells (`=SUM(B2:D2)` pasted one row down becomes `=SUM(B3:D3)`; `$B$2` stays). To other apps it copies tab-separated text. Cut clears the cells right away |
| Move faster | Ctrl+arrow (edge of the data), Home, Ctrl+Home, Ctrl+End, Page Up/Down, Ctrl+A (select all) |

Thai and other languages work, including input methods (IBus, Fcitx).

## Formulas

Formulas are calculated as soon as you press Enter, and every formula that depends on a changed cell follows.

- **References:** `B2`, ranges `B2:D9`, other sheets `Savings!B2` or `'My sheet'!B2`, and `$B$2` to keep a reference fixed when copying.
- **Operators:** `+ - * / ^`, `%`, `&` (join text), `= <> < > <= >=`, in Excel's order.
- **Functions:** SUM, AVERAGE, MIN, MAX, COUNT, COUNTA, COUNTBLANK, PRODUCT, IF, IFERROR, AND, OR, NOT, ROUND, ROUNDUP, ROUNDDOWN, INT, ABS, MOD, POWER, SQRT, CONCAT, CONCATENATE, LEN, UPPER, LOWER.
- **Point and click:** while typing a formula, click or drag over cells to put their reference in.
- **AutoSum:** Alt+= (or AutoSum on the ribbon) adds up the numbers above or to the left. Its menu also has Average, Count Numbers, Max and Min. With a range selected, the results go under each column.
- Missing closing brackets are added for you. A formula with a mistake stays in the cell and the status bar says what is wrong.
- Errors: `#DIV/0!`, `#VALUE!`, `#REF!`, `#NAME?`, `#NUM!`, and `#CIRC!` for a formula that refers to itself.
- **Files from Excel:** a formula using a function Exam doesn't know yet (VLOOKUP, for example) keeps the result saved in the file. Typed in Exam, it shows `#NAME?` but is kept, and Excel calculates it when it opens the file. Closing a window, New and Open ask before throwing away changes you have not saved.

## Install, and open .xlsx files with Exam

`tools/install.sh` builds Exam and installs it for your user in `~/.local` (no root needed), with a menu entry and icon:

```bash
tools/install.sh
```

To also make Exam the default app for `.xlsx` files (double-click in the file manager opens Exam):

```bash
tools/install.sh --default
```

Remove it again with `tools/install.sh --uninstall`. You can also pick Exam in your file manager: right-click an `.xlsx` file, then *Open With* → *Exam* (and *Set as default*, or *Always use*).

## Files

| | |
|---|---|
| Open | `.xlsx` (default), `.xlsm`, `.xlsb`, `.xls`, `.ods` |
| Save | `.xlsx` always. Save on a `.xls` or `.ods` file asks for a new `.xlsx` name |
| Kept | sheet names, text, numbers, TRUE/FALSE, errors, formulas with their last result, bold and fill colours (written) |
| Not kept yet | other formatting, charts, pictures, comments. Saving over an `.xlsx` that Exam did not write asks first, and offers *Save a Copy…* |

Shortcuts: Ctrl+N new, Ctrl+O open, Ctrl+S save, Ctrl+Shift+S save as. The File view lists recent workbooks.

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
| `exam-core/` | Spreadsheet engine, no user interface code: workbook model, `.xlsx` read/write (`file.rs`), cell names, number display |
| `exam-gtk/src/` | The GTK app: `window.rs`, `ribbon.rs`, `grid_view.rs`, `document.rs` (New/Open/Save, sheet tabs), `backstage.rs` (File view), `desktop.rs` (desktop detection), `theme.rs` (stylesheets, light/dark), `icons.rs` |
| `exam-gtk/data/style/` | Stylesheets: `base.css`, colours, and one file for each desktop family |
| `exam-gtk/data/icons/` | Fluent icons, built by `tools/paint_icons.py` |
| `packaging/` | Desktop entry (menu entry, file types Exam opens) |
| `tools/install.sh` | Install for your user; `--default` makes Exam open `.xlsx` files |
| `docs/` | [Design](docs/DESIGN.md), [interactive mockup](docs/mockup.html), screenshots, licence notices |
