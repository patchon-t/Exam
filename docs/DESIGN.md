# Door for Penguin — Spreadsheet for Linux

**Step 1: interface design and choice of language**

Open the mockup at [`docs/mockup.html`](mockup.html) in any browser to see the planned look.

---

## 1. Recommended language: **Rust** (with GTK 4 + libadwaita)

| Option | Why it fits / why not | Verdict |
|---|---|---|
| **Rust + gtk4-rs + libadwaita** | Native Linux look (GNOME), memory safe, as fast as C/C++ for the formula engine, simple builds with `cargo`, packages well as Flatpak. GPLv3 (the repo's license) works with GTK's LGPL. | ✅ **Recommended** |
| C++ + Qt 6 | Mature, fits KDE well, good widgets for big tables. But it takes more build setup (CMake) and has manual-memory bugs. | Good second choice |
| C + GTK 4 | GTK's own language, but slow to write and risky for a large app. | Not recommended |
| Go + GTK bindings | Easy language, but its GTK bindings are less mature and the garbage collector can cause UI stutter. | Not recommended |
| Python + PyGObject/Qt | Fastest to prototype, but too slow to recalculate big sheets (100k+ cells). | OK for prototypes only |

**Why Rust is the best fit for a spreadsheet:**

1. **Formula engine speed.** Recalculating thousands of cells needs native speed. Rust is about as fast as C++.
2. **Safety.** The app opens untrusted `.xlsx`/`.csv` files. Rust stops crashes from memory bugs at compile time.
3. **Native Linux.** GTK 4 + libadwaita gives a real GNOME app: dark mode, touchpad gestures, HiDPI and Wayland.
4. **Ready-made libraries:**
   - `gtk4`, `libadwaita`: the user interface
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
    └── src/{main.rs, window.rs, grid_view.rs, formula_bar.rs, sheet_tabs.rs}
```

---

## 2. Interface design

### 2.1 Window layout

```
┌──────────────────────────────────────────────────────────────────────┐
│ [≡] [📂] [💾]  [↶] [↷]      Budget 2027.dfp — Door for Penguin   [🔍][⋮]│ ← 1. Header bar
├──────────────────────────────────────────────────────────────────────┤
│ [Calibri ▾][11▾] B I U S │ ⬅ ≡ ➡ │ A▾ ▇▾ │ ⊞ ⊟ │ $ % .0 │ Σ ▾ 📊 ⏷  │ ← 2. Toolbar
├──────────────────────────────────────────────────────────────────────┤
│ [ B5      ▾] │ fx │ =SUM(B2:B4)                                       │ ← 3. Formula bar
├────┬─────────┬─────────┬─────────┬─────────┬─────────┬───────────────┤
│    │    A    │    B    │    C    │    D    │    E    │ …             │ ← 4. Column headers
├────┼─────────┼─────────┼─────────┼─────────┼─────────┼───────────────┤
│  1 │ Item    │ Jan     │ Feb     │         │         │               │
│  2 │ Rent    │  8,000  │  8,000  │         │         │               │ ← 5. Cell grid
│  3 │ Food    │  4,500  │  5,200  │         │         │               │   (row headers on left)
│  4 │ Transp. │  1,200  │  1,100  │         │         │               │
│  5 │ Total   │[13,700] │ 14,300  │         │         │               │
├────┴─────────┴─────────┴─────────┴─────────┴─────────┴───────────────┤
│ ◀ ▶ │ Sheet1 │ Sheet2 │ + │                                           │ ← 6. Sheet tabs
├──────────────────────────────────────────────────────────────────────┤
│ Ready         Sum: 13,700  Avg: 13,700  Count: 1        [−]──●──[+] 100% │ ← 7. Status bar
└──────────────────────────────────────────────────────────────────────┘
```

### 2.2 Parts of the window

| # | Part | What it does | GTK widget |
|---|---|---|---|
| 1 | **Header bar** | Main menu (≡), Open, Save, Undo/Redo, file name, Find, more menu (⋮). Uses the GNOME style instead of an old menu bar. | `AdwHeaderBar` |
| 2 | **Toolbar** | Font, size, bold/italic/underline/strike, alignment, text and fill color, borders, merge cells, number formats ($, %, decimals), AutoSum, chart, filter. | `GtkBox` with `GtkButton`, `GtkDropDown`, `GtkColorDialogButton` |
| 3 | **Formula bar** | Name box (current cell or range; type to jump), `fx` button opens the function list, and an edit box for the raw value or formula. | `GtkEntry` + `GtkButton` + `GtkEntry` |
| 4 | **Column headers** | A, B, C… Click to select a column, drag the edge to resize, right-click for insert/delete/hide. | Custom widget |
| 5 | **Cell grid** | The main area. Only the visible cells are drawn, so very large sheets stay fast. | Custom `GtkWidget` drawn with GSK, inside `GtkScrolledWindow` |
| 6 | **Sheet tabs** | Switch, add (+), rename (double-click), reorder (drag), right-click for color/delete. | `GtkBox` of toggle buttons |
| 7 | **Status bar** | Mode (Ready/Edit), quick Sum/Average/Count of the selection, zoom. | `GtkBox` + `GtkScale` |

### 2.3 Dialogs and side panels (later steps)

- **Format Cells** dialog: Number, Alignment, Font, Border, Fill
- **Insert Function** dialog: search the functions by name and category
- **Find & Replace** bar: slides down under the header bar (`GtkSearchBar`)
- **Chart** side panel: chart type, data range, labels
- **Preferences** (`AdwPreferencesWindow`): theme, default font, autosave interval, locale

### 2.4 Keyboard shortcuts (standard, so users feel at home)

| Action | Keys |
|---|---|
| Move | Arrow keys, Tab, Enter |
| Edit cell | F2 or start typing |
| Cancel edit | Esc |
| Copy / Cut / Paste | Ctrl+C / Ctrl+X / Ctrl+V |
| Undo / Redo | Ctrl+Z / Ctrl+Shift+Z |
| Bold / Italic / Underline | Ctrl+B / Ctrl+I / Ctrl+U |
| Jump to edge of data | Ctrl+Arrow |
| Select whole column / row | Ctrl+Space / Shift+Space |
| AutoSum | Alt+= |
| Find | Ctrl+F |
| New / Open / Save | Ctrl+N / Ctrl+O / Ctrl+S |

### 2.5 Look and feel

- Follows the system **light or dark** theme through libadwaita
- Accent color (selection border, active tab) comes from the system accent
- Grid lines are light gray, the selected cell has a 2 px accent border with a fill handle in the corner
- Column and row headers turn darker when their cell is selected
- Works on Wayland and X11, with HiDPI scaling

---

## 3. Roadmap

1. **Interface design and language** ← *this step*
2. Empty GTK window with all parts in place (no logic)
3. Cell grid: draw, scroll, select, type values
4. Formula engine: parser, `+ - * /`, `SUM`, `AVERAGE`, `MIN`, `MAX`, `IF`, cell references
5. Save/open (own format `.dfp`, plus CSV)
6. Formatting toolbar works
7. Import/export `.xlsx` and `.ods`
8. Charts, filters, sorting
9. Package as Flatpak
