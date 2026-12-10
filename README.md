# Exam

A spreadsheet app for Linux, with an Office-style ribbon. Exam is part of the **Door for Penguin** project.

- **Language:** Rust, with GTK 4 (no libadwaita, so it can look the same on every desktop)
- **Look:** primary colour `#3FDE71`, Microsoft's open-source [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (MIT), some painted with Excel-style colour
- **Desktops:** its own style for GNOME, KDE Plasma, Xfce, Cinnamon, MATE, Budgie, elementary OS, COSMIC, LXQt, LXDE, Deepin, Hyprland, Sway, i3, niri and other tiling window managers
- **Files:** Excel's **.xlsx is the default format**. Exam opens `.xlsx`, `.xlsm`, `.xlsb`, `.xls` and `.ods`, and always saves `.xlsx`
- **Status:** type values and formulas, format cells from the Home tab, and open and save files. Formulas are calculated as you type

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
chmod +x Exam-0.0.4-beta-x86_64.AppImage
./Exam-0.0.4-beta-x86_64.AppImage
```

It needs glibc 2.39 or newer (Ubuntu 24.04, Fedora 40, Debian 13, Arch and newer). To build it yourself: `tools/build-appimage.sh`.

## Typing in cells

| | |
|---|---|
| Fill a cell | Just type, then Enter (down), Tab (right) or an arrow key. Esc cancels |
| Change a cell | F2, a double-click, or the formula bar |
| Numbers | `1200`, `1,200.50`, `-3`, `(100)` (negative), `50%` (0.5), `฿1,200` or `$5`, `1e6`. A percentage, thousands separator or currency sign also sets the number format |
| Dates and times | `6/12/2026` (day first), `2026-12-06`, `14:30`, `2:30 PM`, `6/12/2026 14:30` |
| TRUE / FALSE | `true`, `false` in any case |
| Text that looks like a number | Start with an apostrophe: `'007` |
| Formulas | Start with `=`, for example `=SUM(B2:B9)` or `=IF(E2>1000,"high","ok")`. See *Formulas* below |
| Clear | Delete (formatting stays) |
| Undo / Redo | Ctrl+Z / Ctrl+Y (or Ctrl+Shift+Z) |
| Copy / Cut / Paste | Ctrl+C / Ctrl+X / Ctrl+V. Inside Exam, formulas move with the cells (`=SUM(B2:D2)` pasted one row down becomes `=SUM(B3:D3)`; `$B$2` stays). To other apps it copies tab-separated text. Cut clears the cells right away |
| Column width / row height | Drag the edge between two column letters or row numbers. Double-click the edge to fit the contents. With whole columns (or rows) selected, all of them change |
| Select columns / rows | Click a column letter or row number (drag or Shift+click for more); the corner selects everything |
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

## Formatting

The Home tab works:

- **Font:** font (every font on your system), size, bigger and smaller, **bold** (Ctrl+B), *italic* (Ctrl+I), underline (Ctrl+U), double underline, strikethrough (Ctrl+5), borders, fill colour and font colour (the button uses the colour shown, the arrow opens the palette).
- **Alignment:** top, middle and bottom; left, centre and right; indent; Wrap Text. Rows grow to fit big fonts and wrapped text.
- **Number:** General, Number, Currency, Accounting, Short Date, Long Date, Time, Percentage, Fraction, Scientific and Text, and ฿ (or $ € £ ¥), %, thousands separator, more and fewer decimals. Custom Excel format codes from files are shown too, including colours such as `[Red]` and the Thai Buddhist year (`bbbb`).
- **Cell Styles:** Good, Bad, Neutral, Accent, Title, Heading 1 and 2, Total, Note and Input.
- **Format Painter:** click it, then click or drag over the cells that should look the same (Esc cancels).
- **Clear:** Clear All, Clear Formats, Clear Contents. **Paste:** Paste Values, Paste Formulas, Paste Formatting.

The buttons show the formatting of the active cell. Formatting can be undone like any other change. A number too wide for its cell shows `####`, as in Excel.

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
| Kept | sheet names, text, numbers, TRUE/FALSE, errors, formulas with their last result, and cell formatting: fonts, colours, fill, borders, alignment, wrap, number formats, column widths, row heights (formatting is read from `.xlsx` only) |
| Not kept yet | merged cells, conditional formatting, charts, pictures, comments. Saving over an `.xlsx` that Exam did not write asks first, and offers *Save a Copy…* |

Shortcuts: Ctrl+N new, Ctrl+O open, Ctrl+S save, Ctrl+Shift+S save as, Ctrl+P print.

New always opens a new window. Open, a recent file and the templates also open a new window, unless the window is still unused (never saved and not changed).

The File view has: **Home** (templates and recent workbooks), **New** (blank workbook, Monthly budget, Timetable, Invoice, To-do list), **Open**, **Save**, **Save As**, **Print** (the print dialog can also save a PDF), **Export** (.xlsx, CSV of the current sheet, PDF), **Share** (show in folder, copy the path), **Info** (location, size, sheets, formulas), **Options** and **Close**.

## Desktop styles

The app detects the desktop it runs on and picks a matching style: corner radius, spacing, window buttons, and who draws the title bar. To preview another desktop's style:

```bash
cargo run -- --desktop kde
```

```bash
cargo run -- --desktop hyprland --dark
```

Run `cargo run -- --help` to see every option. `--print-desktop` shows what was detected.

**File → Options** changes the look without the command line, and keeps it in `~/.config/exam/settings.ini`:

- **Window style:** Automatic, GNOME, KDE Plasma, Xfce, Cinnamon / MATE, elementary OS, COSMIC or Tiling. Corners, window buttons and spacing change at once; the ribbon size and the kind of title bar change in windows opened afterwards.
- **Colour mode:** follow the system, light or dark.
- **Accent colour:** green, blue, purple, orange, pink or graphite.
- **Icons:** colourful (as in Excel) or plain grey.
- **Animations:** follow the system, on or off. Some desktops turn animations off; choose *On* to see the sliding ribbon tabs and pages anyway.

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
