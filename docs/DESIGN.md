# Door for Penguin — Spreadsheet for Linux

**Step 1: interface design and choice of language**

Open the mockup at [`docs/mockup.html`](mockup.html) in any browser to see the planned look.

---

## 1. Recommended language: **Rust** (with GTK 4 and a custom ribbon theme)

| Option | Why it fits / why not | Verdict |
|---|---|---|
| **Rust + gtk4-rs** | Native Linux app (Wayland, X11, HiDPI), memory safe, as fast as C/C++ for the formula engine, simple builds with `cargo`, packages well as Flatpak. GTK has no ribbon widget, so we build one (a tab bar, groups, big and small buttons). GTK's CSS theming makes the Office-style look possible. | ✅ **Recommended** |
| C++ + Qt 6 | Mature, and ready-made ribbon libraries exist (for example SARibbon). Choose this if you want the ribbon with less custom work. Downsides: CMake setup and manual-memory bugs. | Good second choice |
| C + GTK 4 | GTK's own language, but slow to write and risky for a large app. | Not recommended |
| Go + GTK bindings | Easy language, but its GTK bindings are less mature and the garbage collector can cause UI stutter. | Not recommended |
| Python + PyGObject/Qt | Fastest to prototype, but too slow to recalculate big sheets (100k+ cells). | OK for prototypes only |

**Why Rust is the best fit for a spreadsheet:**

1. **Formula engine speed.** Recalculating thousands of cells needs native speed. Rust is about as fast as C++.
2. **Safety.** The app opens untrusted `.xlsx`/`.csv` files. Rust stops crashes from memory bugs at compile time.
3. **Full control of the look.** We use plain GTK 4 with our own stylesheet (not libadwaita, which forces the GNOME look), so the app can have an Office-style ribbon. It still follows the system light/dark setting.
4. **Ready-made libraries:**
   - `gtk4`: the user interface
   - `calamine`: reads `.xlsx`, `.xls`, `.ods`
   - `rust_xlsxwriter`: writes `.xlsx`
   - `csv`: CSV import and export
   - `serde`: the app's own file format and settings
5. **Split into two crates.** The engine (`penguin-core`) knows nothing about the UI, so it can be tested alone and reused later (for example by a command-line tool).

### Planned project layout

```
door-for-penguin/
├── Cargo.toml              # workspace
├── penguin-core/           # engine: cells, formula parser, evaluator, dependency graph
│   └── src/{cell.rs, sheet.rs, workbook.rs, formula/, io/}
└── penguin-gtk/            # GTK 4 user interface
    ├── src/{main.rs, window.rs, grid_view.rs, formula_bar.rs, sheet_tabs.rs, backstage.rs}
    ├── src/ribbon/{mod.rs, tab_bar.rs, group.rs, big_button.rs, small_button.rs}
    └── data/{style.css, icons/}   # our own theme and icon set
```

---

## 2. Interface design: ribbon style

The interface uses a **ribbon**: commands sit in tabs, and each tab is split into labelled groups with big and small buttons. This is the layout people know from modern office suites, not the menu-and-toolbar layout of LibreOffice. Icons come from Microsoft's open-source **Fluent UI System Icons** (MIT licence, see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). The penguin logo is our own.

### 2.1 Window layout

```
┌─────────────────────────────────────────────────────────────────────────────┐
│ 🐧 💾 ↶ ↷ ▾           Budget 2027.dfp — Saved      [🔍 Search (Alt+Q)]  — ▢ ✕ │ 1. Title bar
├─────────────────────────────────────────────────────────────────────────────┤
│ [File] Home  Insert  Page Layout  Formulas  Data  Review  View  Help  [💬][Share]│ 2. Ribbon tabs
├─────────────────────────────────────────────────────────────────────────────┤
│ 📋    ✂ │ Noto Sans ▾ 11 ▾ A^ Aˇ │ ⬆ ↕ ⬇  Wrap Text │ General ▾ │ ▦   ▦   ▦ │ ▦  ▦  ▦ │ Σ AutoSum  ⇅  🔍 │
│ Paste ⧉ │ B I U D ab ⊞ 🪣 A      │ ≡ ≡ ≡  Merge &   │ ฿ % 000   │ Cond Tbl Sty│ Ins Del Fmt│ ⬇ Fill   Sort Find│ 3. Ribbon
│ ▾     🖌 │                        │ ⇤ ⇥ ↗  Centre ▾  │ .00 .0    │            │         │ ⌫ Clear       ▴ │
│Clipboard│        Font            │    Alignment     │  Number   │   Styles   │  Cells  │    Editing      │
├─────────────────────────────────────────────────────────────────────────────┤
│ [ B5    ] ✕ ✓ fx │ =SUM(B2:B4)                                                 │ 4. Formula bar
├────┬────────┬────────┬────────┬────────┬────────┬───────────────────────────┤
│    │   A    │   B    │   C    │   D    │   E    │ …                          │ 5. Column headers
│  1 │ Item   │ Jan    │ Feb    │ Mar    │ Total  │                            │
│  2 │ Rent   │  8,000 │  8,000 │  8,000 │ 24,000 │                            │ 6. Cell grid
│  … │        │        │        │        │        │                            │
│  5 │ Total  │[13,700]│ 14,300 │ 14,150 │ 42,150 │                            │
├────┴────────┴────────┴────────┴────────┴────────┴───────────────────────────┤
│ ‹ › │ Budget │ Savings │ Notes │ ⊕                                             │ 7. Sheet tabs
├─────────────────────────────────────────────────────────────────────────────┤
│ Ready              Average: 13,700  Count: 1  Sum: 13,700     ▦▤▥ −──●──+ 100% │ 8. Status bar
└─────────────────────────────────────────────────────────────────────────────┘
```

### 2.2 Parts of the window

| # | Part | What it does | How we build it in GTK 4 |
|---|---|---|---|
| 1 | **Title bar** | Logo, quick access (Save, Undo, Redo, customise ▾), file name and save state, command search (Alt+Q), window buttons. | `GtkHeaderBar` with custom children (client-side decorations) |
| 2 | **Ribbon tabs** | **File** (opens the start view), Home, Insert, Page Layout, Formulas, Data, Review, View, Help. Comments and Share on the right. Double-click a tab or press Ctrl+F1 to collapse the ribbon. | Row of `GtkToggleButton`s that switch a `GtkStack` |
| 3 | **Ribbon** | The commands of the chosen tab, in labelled groups (see 2.3). | Custom `RibbonGroup` = vertical `GtkBox` (buttons + label). Big button = `GtkButton` with a 32 px icon over a label. Buttons with ▾ are `GtkMenuButton`s with a popover. |
| 4 | **Formula bar** | Name box (current cell; type to jump), Cancel ✕, Enter ✓, `fx` (insert function), formula edit box. | `GtkEntry` + `GtkButton`s |
| 5 | **Column headers** | A, B, C… Click to select, drag the edge to resize, right-click for insert/delete/hide. The selected column is highlighted. | Part of the custom grid widget |
| 6 | **Cell grid** | Only the visible cells are drawn, so very large sheets stay fast. Fill handle in the corner of the selection. | Custom `GtkWidget` drawn with GSK, in `GtkScrolledWindow` |
| 7 | **Sheet tabs** | Previous/next, switch, add (⊕), rename (double-click), reorder (drag), right-click for color/delete. | `GtkBox` of toggle buttons |
| 8 | **Status bar** | Mode (Ready/Edit), Average/Count/Sum of the selection, view buttons (Normal, Page Layout, Page Break), zoom slider. | `GtkBox` + `GtkScale` |

### 2.3 Ribbon tabs and groups

| Tab | Groups (left to right) |
|---|---|
| **Home** | Clipboard (Paste, Cut, Copy, Format painter) · Font (font, size, bigger/smaller, B I U, double underline, strike, borders, fill color, font color) · Alignment (top/middle/bottom, left/centre/right, indent, orientation, Wrap Text, Merge & Centre) · Number (format list, ฿ currency, %, thousands, more/fewer decimals) · Styles (Conditional Formatting, Format as Table, Cell Styles) · Cells (Insert, Delete, Format) · Editing (AutoSum, Fill, Clear, Sort & Filter, Find & Select) |
| **Insert** | Tables · Illustrations (Pictures, Shapes) · Charts (Column, Line, Pie) · Links · Comments · Text (Text Box, Header & Footer) · Symbols (Equation, Symbol) |
| **Page Layout** | Themes · Page Setup (Margins, Orientation, Size, Print Area) · Sheet Options (gridlines, headings) |
| **Formulas** | Function Library (Insert Function, AutoSum, Recently Used, Financial, Logical, Text, Date & Time, Lookup & Reference, Math & Trig) · Defined Names · Formula Auditing · Calculation |
| **Data** | Get Data (Text/CSV, Web, Table) · Queries (Refresh All) · Sort & Filter · Data Tools (Text to Columns, Remove Duplicates, Data Validation, Flash Fill) · Outline (Group, Ungroup) |
| **Review** | Proofing (Spelling, Thesaurus) · Comments · Protect (Sheet, Workbook, Share) |
| **View** | Workbook Views · Show (Gridlines, Formula Bar, Headings) · Zoom · Window (New Window, Freeze Panes, Split, Hide/Unhide) |
| **Help** | Help, Feedback, What's New, Function Guide, Keyboard Shortcuts |

**Narrow windows:** when the window gets narrow, groups on the right shrink first (big buttons become small, then the whole group becomes one ▾ button). This uses `GtkWidget::measure` in the ribbon container.

### 2.4 File view (start screen)

Clicking **File** covers the window with a full-page view: a blue side menu (Back, Home, New, Open, Save, Save As, Print, Export, Share, Info, Options) and, on the Home page, templates (Blank workbook, Monthly budget, Timetable, Invoice, To-do list) above a list of recent files. Esc goes back.

### 2.5 Keyboard shortcuts

| Action | Keys |
|---|---|
| Move | Arrow keys, Tab, Enter |
| Edit cell | F2 or start typing |
| Cancel edit | Esc |
| Copy / Cut / Paste | Ctrl+C / Ctrl+X / Ctrl+V |
| Undo / Redo | Ctrl+Z / Ctrl+Y |
| Bold / Italic / Underline | Ctrl+B / Ctrl+I / Ctrl+U |
| Jump to edge of data | Ctrl+Arrow |
| Select whole column / row | Ctrl+Space / Shift+Space |
| AutoSum | Alt+= |
| Search commands | Alt+Q |
| Collapse / expand ribbon | Ctrl+F1 |
| Show key tips on the ribbon | Alt (then letters, for example Alt, H, B for borders) |
| Find | Ctrl+F |
| New / Open / Save | Ctrl+N / Ctrl+O / Ctrl+S |

### 2.6 Look and feel

**Colours**

| Role | Light | Dark |
|---|---|---|
| **Primary** (File button, Share, active tab line, selected cell, File view menu) | `#3FDE71` | `#3FDE71` |
| Text on primary | `#0B3B1B` (dark green; white text on this green is too hard to read) | `#0B3B1B` |
| Primary text on white (selected headers, active sheet) | `#178A3F` (darker shade, easy to read) | `#5EE88A` |
| Selection fill | `#3FDE71` at 18% opacity | `#3FDE71` at 15% |
| Icons | `#424242` | `#D6D6D6` |
| Window background | `#E9ECF1` / white ribbon card | `#141619` / `#2A2E34` |

**Icons**

- [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) by Microsoft, **Regular** style, MIT licence
- Most icons are single colour (dark grey, light grey in dark mode). **Selected icons are painted with colour, using Excel's icons as the reference.** Commands that are plain in Excel stay plain.
- Colour is added in three ways:

| Way | Icons |
|---|---|
| Coloured fill under the dark outline | Paste (brown board, white paper), Format Painter (yellow), Conditional Formatting (red/blue cells, amber lightning), Format as Table (blue header), Cell Styles (four colours), Clear (pink eraser), Pictures, Shapes, Column/Pie charts, Suggested Charts, Themes, Date & Time, Name Manager / Define Name (amber tag), From Web, Flash Fill, Protect Sheet / Workbook (gold), What's New |
| Coloured badge in the corner | Insert (green +), Delete (red ✕), Format (blue pencil), Data Validation (green ✓) |
| Whole icon in one colour | Fill and Sort & Filter (blue), Line chart, Recently Used, Trace Precedents/Dependents, Help (blue), Refresh All (green), ฿ currency (green) |

- Colour bars under Fill Colour (yellow) and Font Colour (red) show the current colour
- Palette: blue `#2B7CD3`, light blue `#A9CDF2`, green `#21A366`, red `#D83B3B`, amber `#F2B233`, yellow `#FFC83D`, orange `#E97B26`, pink `#F59AB5`, brown `#C98A4B`
- `tools/paint_icons.py` builds the painted icons from the Fluent SVG files, so they can be rebuilt or changed
- 20 px in small buttons, 28 px in big ribbon buttons
- In the GTK app the SVGs are bundled as a GResource and renamed `*-symbolic.svg`, so GTK recolours them from the stylesheet
- A few commands use plain characters instead of an icon: `fx`, `฿`, `000` (thousands) and `100%`

**Other details**

- Active tab has a green underline; the selected cell has a 2 px green border with a fill handle
- Headers of the selected row and column turn light green
- Dark theme follows the system setting automatically
- Works on Wayland and X11, with HiDPI scaling

---

## 3. Roadmap

1. **Interface design and language** ← *this step*
2. Empty GTK window with the ribbon and all parts in place (no logic)
3. Cell grid: draw, scroll, select, type values
4. Formula engine: parser, `+ - * /`, `SUM`, `AVERAGE`, `MIN`, `MAX`, `IF`, cell references
5. Save/open (own format `.dfp`, plus CSV)
6. Home tab buttons work (formatting)
7. Import/export `.xlsx` and `.ods`
8. Charts, filters, sorting
9. Package as Flatpak
