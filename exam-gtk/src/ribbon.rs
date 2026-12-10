//! The ribbon: tab bar (File, Home, Insert, …) and the groups of commands.
//!
//! Tabs are described as data in `tabs()`, so adding a command is one line.
//! Every command button activates `win.command` with its name (the window
//! decides what it does). The drop-down lists send "font:Name", "size:11"
//! and "format:Name", the colour palettes "Fill colour=RRGGBB".
//! `Ribbon::show_style` makes the Home tab show the active cell's formatting.

use crate::icons;
use exam_core::{numfmt, HAlign, Style, Underline, VAlign};
use gtk::{gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

/// One thing in a ribbon group.
pub enum Item {
    /// Big button: icon over a label (label may contain '\n').
    Big {
        icon: &'static str,
        label: &'static str,
        menu: bool,
    },
    /// Small button: icon, optional label.
    Small {
        icon: &'static str,
        label: Option<&'static str>,
        tip: &'static str,
        menu: bool,
    },
    /// Button with a colour bar under the icon (fill colour, font colour).
    Color {
        icon: &'static str,
        rgb: (f64, f64, f64),
        tip: &'static str,
    },
    /// Drop-down list (font, size, number format).
    Select {
        items: &'static [&'static str],
        width: i32,
        tip: &'static str,
    },
    Check {
        label: &'static str,
        on: bool,
    },
    /// Items stacked top to bottom (up to three rows).
    Col(Vec<Item>),
    /// Items side by side.
    Row(Vec<Item>),
}

pub struct Group {
    pub label: &'static str,
    pub items: Vec<Item>,
}

fn big(icon: &'static str, label: &'static str) -> Item {
    Item::Big { icon, label, menu: false }
}
fn big_m(icon: &'static str, label: &'static str) -> Item {
    Item::Big { icon, label, menu: true }
}
fn sm(icon: &'static str, label: &'static str) -> Item {
    Item::Small {
        icon,
        label: Some(label),
        tip: label,
        menu: false,
    }
}
fn sm_m(icon: &'static str, label: &'static str) -> Item {
    Item::Small {
        icon,
        label: Some(label),
        tip: label,
        menu: true,
    }
}
fn ic(icon: &'static str, tip: &'static str) -> Item {
    Item::Small {
        icon,
        label: None,
        tip,
        menu: false,
    }
}
fn ic_m(icon: &'static str, tip: &'static str) -> Item {
    Item::Small {
        icon,
        label: None,
        tip,
        menu: true,
    }
}
fn g(label: &'static str, items: Vec<Item>) -> Group {
    Group { label, items }
}

pub const FONTS: &[&str] = &[
    "Noto Sans",
    "Cantarell",
    "DejaVu Sans",
    "Liberation Sans",
    "Ubuntu",
    "Inter",
    "Noto Serif",
    "Noto Sans Thai",
    "Sarabun",
    "Noto Sans Mono",
];
pub const SIZES: &[&str] = &["8", "9", "10", "11", "12", "14", "16", "18", "20", "24", "28", "36", "48", "72"];
pub const FORMATS: &[&str] = &[
    "General",
    "Number",
    "Currency",
    "Accounting",
    "Short Date",
    "Long Date",
    "Time",
    "Percentage",
    "Fraction",
    "Scientific",
    "Text",
    "Custom",
];

/// Cell styles in the Cell Styles menu: (name, style).
pub fn cell_styles() -> Vec<(&'static str, Style)> {
    use exam_core::{Borders, Line, LineKind};
    let fill = |fill: u32, color: u32| Style {
        fill: Some(fill),
        color: Some(color),
        ..Style::default()
    };
    let thin = |c: u32| {
        Some(Line {
            kind: LineKind::Thin,
            color: Some(c),
        })
    };
    let boxed = |c: u32| Borders {
        top: thin(c),
        bottom: thin(c),
        left: thin(c),
        right: thin(c),
    };
    vec![
        ("Normal", Style::default()),
        ("Good", fill(0xC6EFCE, 0x006100)),
        ("Bad", fill(0xFFC7CE, 0x9C0006)),
        ("Neutral", fill(0xFFEB9C, 0x9C5700)),
        (
            "Accent",
            Style {
                fill: Some(0x3FDE71),
                bold: true,
                ..Style::default()
            },
        ),
        (
            "Title",
            Style {
                size: Some(18.0),
                color: Some(0x1F3A2A),
                ..Style::default()
            },
        ),
        (
            "Heading 1",
            Style {
                size: Some(15.0),
                bold: true,
                color: Some(0x1F3A2A),
                borders: Borders {
                    bottom: Some(Line {
                        kind: LineKind::Thick,
                        color: Some(0x3FDE71),
                    }),
                    ..Borders::default()
                },
                ..Style::default()
            },
        ),
        (
            "Heading 2",
            Style {
                size: Some(13.0),
                bold: true,
                color: Some(0x1F3A2A),
                borders: Borders {
                    bottom: Some(Line {
                        kind: LineKind::Medium,
                        color: Some(0xA8EFC0),
                    }),
                    ..Borders::default()
                },
                ..Style::default()
            },
        ),
        (
            "Total",
            Style {
                bold: true,
                borders: Borders {
                    top: Some(Line::new(LineKind::Thin)),
                    bottom: Some(Line::new(LineKind::Double)),
                    ..Borders::default()
                },
                ..Style::default()
            },
        ),
        (
            "Note",
            Style {
                fill: Some(0xFFFFCC),
                borders: boxed(0xB2B2B2),
                ..Style::default()
            },
        ),
        (
            "Input",
            Style {
                fill: Some(0xFFCC99),
                color: Some(0x3F3F76),
                borders: boxed(0x7F7F7F),
                ..Style::default()
            },
        ),
    ]
}

/// Currencies in the ฿ menu: (menu item, symbol).
pub const CURRENCIES: &[(&str, &str)] = &[
    ("฿ Thai Baht", "฿"),
    ("$ US Dollar", "$"),
    ("€ Euro", "€"),
    ("£ Pound", "£"),
    ("¥ Yen", "¥"),
];

/// Colours in the fill and font colour palettes: the theme colours, then
/// the standard ones.
const THEME_COLORS: [u32; 10] = [
    0xFFFFFF, 0x000000, 0xE7E6E6, 0x44546A, 0x4472C4, 0xED7D31, 0xA5A5A5, 0xFFC000, 0x5B9BD5, 0x70AD47,
];
const STANDARD_COLORS: [u32; 10] = [
    0xC00000, 0xFF0000, 0xFFC000, 0xFFFF00, 0x92D050, 0x00B050, 0x00B0F0, 0x0070C0, 0x002060, 0x7030A0,
];

/// A colour made lighter (t > 0) or darker (t < 0).
fn tint(c: u32, t: f64) -> u32 {
    let ch = |shift: u32| {
        let v = ((c >> shift) & 255) as f64;
        let v = if t >= 0.0 { v + (255.0 - v) * t } else { v * (1.0 + t) };
        (v.round() as u32).min(255) << shift
    };
    ch(16) | ch(8) | ch(0)
}

/// All ribbon tabs, left to right. Matches docs/DESIGN.md §2.3.
pub fn tabs() -> Vec<(&'static str, Vec<Group>)> {
    use Item::{Check, Col, Color, Row, Select};
    vec![
        (
            "Home",
            vec![
                g(
                    "Clipboard",
                    vec![
                        big_m("paste", "Paste"),
                        Col(vec![
                            ic("cut", "Cut (Ctrl+X)"),
                            ic_m("copy", "Copy (Ctrl+C)"),
                            ic("painter", "Format Painter"),
                        ]),
                    ],
                ),
                g(
                    "Font",
                    vec![Col(vec![
                        Row(vec![
                            Select {
                                items: FONTS,
                                width: 128,
                                tip: "Font",
                            },
                            Select {
                                items: SIZES,
                                width: 58,
                                tip: "Font size",
                            },
                            ic("grow", "Increase font size"),
                            ic("shrink", "Decrease font size"),
                        ]),
                        Row(vec![
                            ic("bold", "Bold (Ctrl+B)"),
                            ic("italic", "Italic (Ctrl+I)"),
                            ic("underline", "Underline (Ctrl+U)"),
                            ic("dunder", "Double underline"),
                            ic("strike", "Strikethrough"),
                            ic_m("border", "Borders"),
                            Color {
                                icon: "fill",
                                rgb: (0.96, 0.85, 0.04),
                                tip: "Fill colour",
                            },
                            Color {
                                icon: "fontcolor",
                                rgb: (0.90, 0.28, 0.30),
                                tip: "Font colour",
                            },
                        ]),
                    ])],
                ),
                g(
                    "Alignment",
                    vec![
                        Col(vec![
                            Row(vec![
                                ic("vtop", "Top align"),
                                ic("vmid", "Middle align"),
                                ic("vbot", "Bottom align"),
                            ]),
                            Row(vec![ic("al", "Align left"), ic("ac", "Centre"), ic("ar", "Align right")]),
                            Row(vec![
                                ic("inddec", "Decrease indent"),
                                ic("indinc", "Increase indent"),
                                ic_m("orient", "Orientation"),
                            ]),
                        ]),
                        Col(vec![sm("wrap", "Wrap Text"), sm_m("merge", "Merge & Centre")]),
                    ],
                ),
                g(
                    "Number",
                    vec![Col(vec![
                        Row(vec![Select {
                            items: FORMATS,
                            width: 120,
                            tip: "Number format",
                        }]),
                        Row(vec![
                            ic_m("baht", "Currency (฿)"),
                            ic("pct", "Percent style"),
                            ic("comma", "Thousands separator"),
                            ic("decinc", "More decimals"),
                            ic("decdec", "Fewer decimals"),
                        ]),
                    ])],
                ),
                g(
                    "Styles",
                    vec![
                        big_m("cond", "Conditional\nFormatting"),
                        big_m("table", "Format as\nTable"),
                        big_m("styles", "Cell\nStyles"),
                    ],
                ),
                g(
                    "Cells",
                    vec![big_m("ins", "Insert"), big_m("del", "Delete"), big_m("fmt", "Format")],
                ),
                g(
                    "Editing",
                    vec![
                        Col(vec![sm_m("sum", "AutoSum"), sm_m("filldown", "Fill"), sm_m("clear", "Clear")]),
                        big_m("sortfilter", "Sort &\nFilter"),
                        big_m("find", "Find &\nSelect"),
                    ],
                ),
            ],
        ),
        (
            "Insert",
            vec![
                g("Tables", vec![big("table", "Table"), big("recchart", "Suggested\nCharts")]),
                g("Illustrations", vec![big_m("pic", "Pictures"), big_m("shapes", "Shapes")]),
                g(
                    "Charts",
                    vec![big_m("colchart", "Column"), big_m("linechart", "Line"), big_m("pie", "Pie")],
                ),
                g("Links", vec![big("link", "Link")]),
                g("Comments", vec![big("comment", "Comment")]),
                g("Text", vec![big("textbox", "Text\nBox"), big("hf", "Header &\nFooter")]),
                g("Symbols", vec![big_m("eq", "Equation"), big("sym", "Symbol")]),
            ],
        ),
        (
            "Page Layout",
            vec![
                g("Themes", vec![big_m("theme", "Themes")]),
                g(
                    "Page Setup",
                    vec![
                        big_m("margins", "Margins"),
                        big_m("orientp", "Orientation"),
                        big_m("size", "Size"),
                        big_m("printarea", "Print\nArea"),
                    ],
                ),
                g(
                    "Sheet Options",
                    vec![Col(vec![
                        Check {
                            label: "View gridlines",
                            on: true,
                        },
                        Check {
                            label: "Print gridlines",
                            on: false,
                        },
                        Check {
                            label: "Print headings",
                            on: false,
                        },
                    ])],
                ),
            ],
        ),
        (
            "Formulas",
            vec![
                g(
                    "Function Library",
                    vec![
                        big("fx", "Insert\nFunction"),
                        big_m("sum", "AutoSum"),
                        big_m("recent", "Recently\nUsed"),
                        big_m("money", "Financial"),
                        big_m("logic", "Logical"),
                        big_m("textf", "Text"),
                        big_m("clock", "Date &\nTime"),
                        big_m("lookup", "Lookup &\nReference"),
                        big_m("math", "Math &\nTrig"),
                    ],
                ),
                g(
                    "Defined Names",
                    vec![
                        big("names", "Name\nManager"),
                        Col(vec![
                            sm_m("names", "Define Name"),
                            sm_m("eq", "Use in Formula"),
                            sm("namesmulti", "Create from Selection"),
                        ]),
                    ],
                ),
                g(
                    "Formula Auditing",
                    vec![Col(vec![
                        sm("trace", "Trace Precedents"),
                        sm("trace", "Trace Dependents"),
                        sm("eq", "Show Formulas"),
                    ])],
                ),
                g(
                    "Calculation",
                    vec![
                        big_m("options", "Calculation\nOptions"),
                        Col(vec![sm("calc", "Calculate Now"), sm("calc", "Calculate Sheet")]),
                    ],
                ),
            ],
        ),
        (
            "Data",
            vec![
                g(
                    "Get Data",
                    vec![
                        big_m("getdata", "Get\nData"),
                        Col(vec![
                            sm("csv", "From Text/CSV"),
                            sm("web", "From Web"),
                            sm("fromtable", "From Table"),
                        ]),
                    ],
                ),
                g("Queries", vec![big_m("refresh", "Refresh\nAll")]),
                g(
                    "Sort & Filter",
                    vec![
                        Col(vec![ic("sort", "Sort A to Z"), ic("sortza", "Sort Z to A")]),
                        big("sortfilter", "Sort"),
                        big("filter", "Filter"),
                    ],
                ),
                g(
                    "Data Tools",
                    vec![
                        big("t2c", "Text to\nColumns"),
                        Col(vec![
                            sm("dedupe", "Remove Duplicates"),
                            sm_m("valid", "Data Validation"),
                            sm("flash", "Flash Fill"),
                        ]),
                    ],
                ),
                g("Outline", vec![big_m("group", "Group"), big_m("ungroup", "Ungroup")]),
            ],
        ),
        (
            "Review",
            vec![
                g("Proofing", vec![big("spell", "Spelling"), big("thes", "Thesaurus")]),
                g(
                    "Comments",
                    vec![
                        big("newcomment", "New\nComment"),
                        Col(vec![sm("delete", "Delete"), sm("prev", "Previous"), sm("next", "Next")]),
                    ],
                ),
                g(
                    "Protect",
                    vec![
                        big("lock", "Protect\nSheet"),
                        big("protectwb", "Protect\nWorkbook"),
                        big("share", "Share\nWorkbook"),
                    ],
                ),
            ],
        ),
        (
            "View",
            vec![
                g(
                    "Workbook Views",
                    vec![
                        big("normal", "Normal"),
                        big("pagebreak", "Page Break\nPreview"),
                        big("pagelay", "Page\nLayout"),
                    ],
                ),
                g(
                    "Show",
                    vec![Col(vec![
                        Check {
                            label: "Gridlines",
                            on: true,
                        },
                        Check {
                            label: "Formula Bar",
                            on: true,
                        },
                        Check {
                            label: "Headings",
                            on: true,
                        },
                    ])],
                ),
                g(
                    "Zoom",
                    vec![big("zoom", "Zoom"), big("z100", "100%"), big("zsel", "Zoom to\nSelection")],
                ),
                g(
                    "Window",
                    vec![
                        big("newwin", "New\nWindow"),
                        big_m("freeze", "Freeze\nPanes"),
                        Col(vec![sm("split", "Split"), sm("hide", "Hide"), sm("unhide", "Unhide")]),
                    ],
                ),
            ],
        ),
        (
            "Help",
            vec![
                g(
                    "Help",
                    vec![big("help", "Help"), big("feedback", "Feedback"), big("whatsnew", "What's\nNew")],
                ),
                g(
                    "Learn",
                    vec![big("guide", "Function\nGuide"), big("keyboard", "Keyboard\nShortcuts")],
                ),
            ],
        ),
    ]
}

/// Items in the drop-down menu of a command.
fn menu_items(name: &str) -> Vec<String> {
    let list: &[&str] = match name {
        "Paste" => &["Paste", "Paste Values", "Paste Formulas", "Paste Formatting", "Paste Special…"],
        "Copy (Ctrl+C)" => &["Copy", "Copy as Picture…"],
        "Borders" => &[
            "Bottom Border",
            "Top Border",
            "Left Border",
            "Right Border",
            "No Border",
            "All Borders",
            "Outside Borders",
            "Thick Box Border",
            "Bottom Double Border",
            "Thick Bottom Border",
            "Top and Bottom Border",
        ],
        "Currency (฿)" => &["฿ Thai Baht", "$ US Dollar", "€ Euro", "£ Pound", "¥ Yen"],
        "Cell Styles" => &[
            "Normal",
            "Good",
            "Bad",
            "Neutral",
            "Accent",
            "Title",
            "Heading 1",
            "Heading 2",
            "Total",
            "Note",
            "Input",
        ],
        "AutoSum" => &["Sum", "Average", "Count Numbers", "Max", "Min", "More Functions…"],
        "Clear" => &["Clear All", "Clear Formats", "Clear Contents", "Clear Comments"],
        "Insert" => &["Insert Cells…", "Insert Sheet Rows", "Insert Sheet Columns", "Insert Sheet"],
        "Delete" => &["Delete Cells…", "Delete Sheet Rows", "Delete Sheet Columns", "Delete Sheet"],
        "Freeze Panes" => &["Freeze Panes", "Freeze Top Row", "Freeze First Column"],
        _ => &[],
    };
    if list.is_empty() {
        vec![name.to_string(), "More Options…".to_string()]
    } else {
        list.iter().map(|s| s.to_string()).collect()
    }
}

fn menu_model(name: &str) -> gio::Menu {
    let menu = gio::Menu::new();
    for item in menu_items(name) {
        let mi = gio::MenuItem::new(Some(&item), None);
        mi.set_action_and_target_value(Some("win.command"), Some(&item.to_variant()));
        menu.append_item(&mi);
    }
    menu
}

fn set_command(button: &impl IsA<gtk::Actionable>, name: &str) {
    button.set_action_name(Some("win.command"));
    button.set_action_target_value(Some(&name.to_variant()));
}

fn dropdown_arrow() -> gtk::Image {
    let a = icons::image("dropdown", 10);
    a.add_css_class("dd-arrow");
    a
}

/// Make a button that runs a command, or opens a menu when `menu` is true.
fn command_button(child: &gtk::Widget, name: &str, menu: bool) -> gtk::Widget {
    if menu {
        let b = gtk::MenuButton::new();
        b.set_child(Some(child));
        b.set_menu_model(Some(&menu_model(name)));
        b.set_tooltip_text(Some(name));
        b.upcast()
    } else {
        let b = gtk::Button::new();
        b.set_child(Some(child));
        b.set_tooltip_text(Some(name));
        set_command(&b, name);
        b.upcast()
    }
}

/// The Home tab controls that show the active cell's formatting.
#[derive(Default)]
pub struct Controls {
    /// Buttons by command name.
    buttons: RefCell<HashMap<String, Vec<gtk::Widget>>>,
    font: RefCell<Option<(gtk::DropDown, gtk::StringList)>>,
    size: RefCell<Option<(gtk::DropDown, gtk::StringList)>>,
    format: RefCell<Option<gtk::DropDown>>,
    /// True while the drop-down lists are set to the cell's formatting, so
    /// that does not count as a choice.
    updating: Cell<bool>,
}

thread_local! {
    /// Controls of the ribbon being built (one window at a time).
    static BUILDING: RefCell<Option<Rc<Controls>>> = const { RefCell::new(None) };
}

fn register(name: &str, w: &gtk::Widget) {
    BUILDING.with(|b| {
        if let Some(c) = b.borrow().as_ref() {
            c.buttons.borrow_mut().entry(name.to_string()).or_default().push(w.clone());
        }
    });
}

fn controls() -> Option<Rc<Controls>> {
    BUILDING.with(|b| b.borrow().clone())
}

/// Index of `item` in a string list, adding it at the end if it is missing.
fn select_text(dd: &gtk::DropDown, list: &gtk::StringList, item: &str) {
    let n = list.n_items();
    let found = (0..n).find(|&i| list.string(i).is_some_and(|s| s == item));
    let i = found.unwrap_or_else(|| {
        list.append(item);
        n
    });
    if dd.selected() != i {
        dd.set_selected(i);
    }
}

/// The colour palette of the fill and font colour buttons.
fn palette(tip: &'static str, current: Rc<Cell<u32>>, bar: gtk::DrawingArea, main: gtk::Button) -> gtk::Popover {
    let pop = gtk::Popover::new();
    let bx = gtk::Box::new(gtk::Orientation::Vertical, 6);
    bx.set_margin_top(6);
    bx.set_margin_bottom(6);
    bx.set_margin_start(6);
    bx.set_margin_end(6);
    let none_label = if tip == "Fill colour" { "No Fill" } else { "Automatic" };
    let none = gtk::Button::with_label(none_label);
    none.add_css_class("flat");
    none.set_action_name(Some("win.command"));
    none.set_action_target_value(Some(&format!("{tip}=none").to_variant()));
    let p = pop.clone();
    none.connect_clicked(move |_| p.popdown());
    bx.append(&none);
    let swatch = |c: u32| {
        let b = gtk::Button::new();
        b.add_css_class("swatch");
        let d = gtk::DrawingArea::new();
        d.set_content_width(16);
        d.set_content_height(16);
        d.set_draw_func(move |_, cr, w, h| {
            let f = |s: u32| ((c >> s) & 255) as f64 / 255.0;
            cr.set_source_rgb(f(16), f(8), f(0));
            cr.rectangle(0.0, 0.0, w as f64, h as f64);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.25);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        });
        b.set_child(Some(&d));
        b.set_tooltip_text(Some(&format!("#{c:06X}")));
        b.set_action_name(Some("win.command"));
        b.set_action_target_value(Some(&format!("{tip}={c:06X}").to_variant()));
        let (cur, bar, main, p) = (current.clone(), bar.clone(), main.clone(), pop.clone());
        b.connect_clicked(move |_| {
            cur.set(c);
            bar.queue_draw();
            main.set_action_target_value(Some(&format!("{tip}={c:06X}").to_variant()));
            p.popdown();
        });
        b
    };
    let grid = gtk::Grid::new();
    grid.set_row_spacing(2);
    grid.set_column_spacing(2);
    for (col, &c) in THEME_COLORS.iter().enumerate() {
        grid.attach(&swatch(c), col as i32, 0, 1, 1);
        for (row, t) in [0.8, 0.6, 0.4, -0.25, -0.5].iter().enumerate() {
            grid.attach(&swatch(tint(c, *t)), col as i32, row as i32 + 1, 1, 1);
        }
    }
    bx.append(&grid);
    let std_label = gtk::Label::new(Some("Standard colours"));
    std_label.set_halign(gtk::Align::Start);
    std_label.add_css_class("dim-label");
    bx.append(&std_label);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    for &c in &STANDARD_COLORS {
        row.append(&swatch(c));
    }
    bx.append(&row);
    let more = gtk::Button::with_label("More Colours…");
    more.add_css_class("flat");
    more.set_action_name(Some("win.command"));
    more.set_action_target_value(Some(&format!("{tip}=more").to_variant()));
    let p = pop.clone();
    more.connect_clicked(move |_| p.popdown());
    bx.append(&more);
    pop.set_child(Some(&bx));
    pop
}

fn build_item(item: &Item, compact: bool) -> gtk::Widget {
    let big_size = if compact { 24 } else { 28 };
    match item {
        Item::Big { icon, label, menu } => {
            let bx = gtk::Box::new(gtk::Orientation::Vertical, 1);
            bx.append(&icons::widget(icon, big_size));
            let l = gtk::Label::new(Some(label));
            l.set_justify(gtk::Justification::Center);
            l.add_css_class("big-label");
            bx.append(&l);
            if *menu {
                // Arrow under the label (as in Excel), so the button stays narrow.
                let a = dropdown_arrow();
                a.set_halign(gtk::Align::Center);
                bx.append(&a);
            }
            let w = command_button(bx.upcast_ref(), &label.replace('\n', " "), *menu);
            w.add_css_class("big");
            w
        }
        Item::Small { icon, label, tip, menu } => {
            let bx = gtk::Box::new(gtk::Orientation::Horizontal, 5);
            bx.append(&icons::widget(icon, 18));
            if let Some(l) = label {
                let l = gtk::Label::new(Some(l));
                l.add_css_class("small-label");
                bx.append(&l);
            }
            if *menu {
                bx.append(&dropdown_arrow());
            }
            let w = command_button(bx.upcast_ref(), tip, *menu);
            w.add_css_class("small");
            if !*menu {
                register(tip, &w);
            }
            w
        }
        Item::Color { icon, rgb, tip } => {
            // Split button: the colour button puts the colour shown under the
            // icon on the cells, the arrow opens the palette.
            let (r, gg, b) = *rgb;
            let to8 = |v: f64| (v * 255.0).round() as u32;
            let current = Rc::new(Cell::new(to8(r) << 16 | to8(gg) << 8 | to8(b)));
            let bx = gtk::Box::new(gtk::Orientation::Vertical, 1);
            bx.append(&icons::image(icon, 16));
            let bar = gtk::DrawingArea::new();
            bar.set_content_width(16);
            bar.set_content_height(4);
            let cur = current.clone();
            bar.set_draw_func(move |_, cr, w, h| {
                let c = cur.get();
                let f = |s: u32| ((c >> s) & 255) as f64 / 255.0;
                cr.set_source_rgb(f(16), f(8), f(0));
                cr.rectangle(0.0, 0.0, w as f64, h as f64);
                let _ = cr.fill();
            });
            bx.append(&bar);
            let main = gtk::Button::new();
            main.set_child(Some(&bx));
            main.set_tooltip_text(Some(tip));
            set_command(&main, &format!("{tip}={:06X}", current.get()));
            main.add_css_class("small");
            let arrow = gtk::MenuButton::new();
            arrow.set_child(Some(&dropdown_arrow()));
            arrow.set_popover(Some(&palette(tip, current, bar, main.clone())));
            arrow.set_tooltip_text(Some(&format!("{tip}: choose a colour")));
            arrow.add_css_class("small");
            arrow.add_css_class("split-arrow");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            row.append(&main);
            row.append(&arrow);
            row.upcast()
        }
        Item::Select { items, width, tip } => {
            let list = gtk::StringList::new(items);
            if *tip == "Font" {
                // Every font on the system, after the usual ones.
                let mut names: Vec<String> = gtk::Label::new(None)
                    .pango_context()
                    .list_families()
                    .iter()
                    .map(|f| f.name().to_string())
                    .filter(|n| !items.contains(&n.as_str()))
                    .collect();
                names.sort_by_key(|n| n.to_lowercase());
                names.dedup();
                for n in names {
                    list.append(&n);
                }
            }
            let d = gtk::DropDown::new(Some(list.clone()), None::<gtk::Expression>);
            d.set_expression(Some(gtk::PropertyExpression::new(
                gtk::StringObject::static_type(),
                None::<gtk::Expression>,
                "string",
            )));
            if *tip == "Font" {
                d.set_enable_search(true);
            }
            d.set_size_request(*width, -1);
            d.set_tooltip_text(Some(tip));
            d.set_valign(gtk::Align::Center);
            if *tip == "Font size" {
                d.set_selected(3); // 11
            }
            d.add_css_class("ribbon-select");
            let prefix = match *tip {
                "Font" => "font",
                "Font size" => "size",
                _ => "format",
            };
            if let Some(c) = controls() {
                match prefix {
                    "font" => *c.font.borrow_mut() = Some((d.clone(), list.clone())),
                    "size" => *c.size.borrow_mut() = Some((d.clone(), list.clone())),
                    _ => *c.format.borrow_mut() = Some(d.clone()),
                }
                let c = Rc::downgrade(&c);
                d.connect_selected_notify(move |d| {
                    let Some(c) = c.upgrade() else { return };
                    if c.updating.get() {
                        return;
                    }
                    let Some(item) = d.selected_item().and_downcast::<gtk::StringObject>() else {
                        return;
                    };
                    let cmd = format!("{prefix}:{}", item.string());
                    let _ = d.activate_action("win.command", Some(&cmd.to_variant()));
                });
            }
            d.upcast()
        }
        Item::Check { label, on } => {
            let c = gtk::CheckButton::with_label(label);
            c.set_active(*on);
            c.upcast()
        }
        Item::Col(items) => {
            let bx = gtk::Box::new(gtk::Orientation::Vertical, 1);
            bx.set_homogeneous(true);
            bx.set_valign(gtk::Align::Fill);
            for i in items {
                let w = build_item(i, compact);
                if !matches!(i, Item::Row(_)) {
                    w.set_halign(gtk::Align::Start);
                    w.set_valign(gtk::Align::Center);
                }
                bx.append(&w);
            }
            bx.upcast()
        }
        Item::Row(items) => {
            let bx = gtk::Box::new(gtk::Orientation::Horizontal, 1);
            bx.set_valign(gtk::Align::Center);
            for i in items {
                bx.append(&build_item(i, compact));
            }
            bx.upcast()
        }
    }
}

fn build_group(group: &Group, compact: bool) -> gtk::Box {
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.add_css_class("ribbon-group");
    let body = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    body.set_vexpand(true);
    for i in &group.items {
        let w = build_item(i, compact);
        w.set_valign(gtk::Align::Fill);
        body.append(&w);
    }
    outer.append(&body);
    let label = gtk::Label::new(Some(group.label));
    label.add_css_class("group-label");
    outer.append(&label);
    outer
}

/// Makes the ribbon fit narrow windows, as Excel does:
/// level 1 hides the labels of small buttons, level 2 also hides big-button
/// labels. If it still does not fit, the ribbon scrolls sideways.
#[derive(Clone)]
struct Fit {
    stack: gtk::Stack,
    level: Rc<Cell<usize>>,
    /// Width available to the ribbon, reported by an invisible overlay widget.
    width: Rc<Cell<i32>>,
    pending: Rc<Cell<bool>>,
}

impl Fit {
    fn new(stack: &gtk::Stack) -> Fit {
        Fit {
            stack: stack.clone(),
            level: Rc::new(Cell::new(0)),
            width: Rc::new(Cell::new(0)),
            pending: Rc::new(Cell::new(false)),
        }
    }

    fn set_level(&self, level: usize) {
        if self.level.get() == level {
            return;
        }
        self.level.set(level);
        fn walk(w: &gtk::Widget, level: usize) {
            if let Some(l) = w.downcast_ref::<gtk::Label>() {
                if l.has_css_class("small-label") {
                    l.set_visible(level < 1);
                } else if l.has_css_class("big-label") {
                    l.set_visible(level < 2);
                }
            }
            let mut c = w.first_child();
            while let Some(ch) = c {
                walk(&ch, level);
                c = ch.next_sibling();
            }
        }
        walk(self.stack.upcast_ref(), level);
    }

    /// Pick the first level whose page width fits. Runs outside the layout pass.
    fn fit_now(&self) {
        let avail = self.width.get();
        let Some(page) = self.stack.visible_child() else { return };
        if avail <= 1 {
            return;
        }
        for level in 0..=2 {
            self.set_level(level);
            let (_, natural, _, _) = page.measure(gtk::Orientation::Horizontal, -1);
            if natural <= avail {
                break;
            }
        }
    }

    fn schedule(&self) {
        if self.pending.replace(true) {
            return;
        }
        let me = self.clone();
        glib::idle_add_local_once(move || {
            me.pending.set(false);
            me.fit_now();
        });
    }

    fn reset(&self) {
        self.schedule();
    }

    /// An invisible widget laid over the ribbon tells us its width.
    fn sensor(&self) -> gtk::DrawingArea {
        let d = gtk::DrawingArea::new();
        d.set_can_target(false);
        d.set_hexpand(true);
        let me = self.clone();
        d.connect_resize(move |_, w, _| {
            if me.width.replace(w) != w {
                me.schedule();
            }
        });
        d
    }
}

pub struct Ribbon {
    /// Tab row: File button, tabs, Comments and Share.
    pub tab_bar: gtk::Box,
    /// The command area; hide it to collapse the ribbon.
    pub body: gtk::Revealer,
    controls: Rc<Controls>,
}

impl Ribbon {
    pub fn new(compact: bool) -> Ribbon {
        let tab_bar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        tab_bar.add_css_class("ribbon-tabs");

        let file = gtk::Button::with_label("File");
        file.add_css_class("file-button");
        file.set_action_name(Some("win.file"));
        file.set_tooltip_text(Some("New, open, save, print and settings"));
        tab_bar.append(&file);

        let stack = gtk::Stack::new();
        // Switching tabs slides the commands sideways, toward the tab chosen.
        stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
        stack.set_transition_duration(220);
        stack.set_hhomogeneous(false);

        let body = gtk::Revealer::new();
        body.set_transition_type(gtk::RevealerTransitionType::SlideDown);
        body.set_reveal_child(true);

        let controls = Rc::new(Controls::default());
        BUILDING.with(|b| *b.borrow_mut() = Some(controls.clone()));
        let fit = Fit::new(&stack);
        let mut first: Option<gtk::ToggleButton> = None;
        for (name, groups) in tabs() {
            let page = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            page.add_css_class("ribbon-page");
            for gr in &groups {
                page.append(&build_group(gr, compact));
            }
            stack.add_named(&page, Some(name));

            let tab = gtk::ToggleButton::with_label(name);
            tab.add_css_class("ribbon-tab");
            if let Some(f) = &first {
                tab.set_group(Some(f));
            }
            let (st, rv, ft) = (stack.clone(), body.clone(), fit.clone());
            tab.connect_toggled(move |t| {
                if t.is_active() {
                    st.set_visible_child_name(name);
                    rv.set_reveal_child(true);
                    ft.reset();
                }
            });
            // Double-click a tab to collapse or expand the ribbon.
            let dbl = gtk::GestureClick::new();
            dbl.set_propagation_phase(gtk::PropagationPhase::Capture);
            let rv = body.clone();
            dbl.connect_pressed(move |_, n, _, _| {
                if n == 2 {
                    rv.set_reveal_child(!rv.reveals_child());
                }
            });
            tab.add_controller(dbl);
            tab_bar.append(&tab);
            if first.is_none() {
                tab.set_active(true);
                first = Some(tab);
            }
        }

        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        tab_bar.append(&spacer);
        for (icon, label, class) in [("comments", "Comments", "pill"), ("share", "Share", "pill-primary")] {
            let bx = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            bx.append(&icons::image(icon, 16));
            bx.append(&gtk::Label::new(Some(label)));
            let b = gtk::Button::new();
            b.set_child(Some(&bx));
            b.add_css_class(class);
            b.set_valign(gtk::Align::Center);
            set_command(&b, label);
            tab_bar.append(&b);
        }

        // Ribbon card: the pages scroll sideways when the window is narrow.
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
        scroller.set_child(Some(&stack));
        scroller.set_hexpand(true);
        // Group bodies expand to fill the ribbon height; stop that from making
        // the whole ribbon grow and take space from the cell grid.
        scroller.set_vexpand(false);
        let collapse = gtk::Button::new();
        collapse.set_child(Some(&icons::image("chevron", 14)));
        collapse.add_css_class("collapse");
        collapse.set_tooltip_text(Some("Collapse the ribbon (Ctrl+F1)"));
        collapse.set_action_name(Some("win.toggle-ribbon"));
        collapse.set_halign(gtk::Align::End);
        collapse.set_valign(gtk::Align::End);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&scroller));
        overlay.add_overlay(&fit.sensor());
        // Also re-check when the content's width changes (fonts, theme, tab switch).
        let ft = fit.clone();
        scroller.hadjustment().connect_changed(move |_| ft.schedule());
        overlay.add_overlay(&collapse);
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("ribbon");
        card.append(&overlay);
        body.set_child(Some(&card));

        BUILDING.with(|b| *b.borrow_mut() = None);
        Ribbon { tab_bar, body, controls }
    }

    /// Show the formatting of the active cell: pressed B, I, U, alignment
    /// and Wrap Text buttons, and its font, size and number format.
    pub fn show_style(&self, st: &Style) {
        let c = &self.controls;
        let on = [
            ("Bold (Ctrl+B)", st.bold),
            ("Italic (Ctrl+I)", st.italic),
            ("Underline (Ctrl+U)", st.underline == Underline::Single),
            ("Double underline", st.underline == Underline::Double),
            ("Strikethrough", st.strike),
            ("Top align", st.valign == VAlign::Top),
            ("Middle align", st.valign == VAlign::Middle),
            ("Bottom align", st.valign == VAlign::Bottom),
            ("Align left", st.halign == HAlign::Left),
            ("Centre", st.halign == HAlign::Center),
            ("Align right", st.halign == HAlign::Right),
            ("Wrap Text", st.wrap),
        ];
        let buttons = c.buttons.borrow();
        for (name, active) in on {
            for w in buttons.get(name).into_iter().flatten() {
                if active {
                    w.add_css_class("checked");
                } else {
                    w.remove_css_class("checked");
                }
            }
        }
        c.updating.set(true);
        if let Some((dd, list)) = c.font.borrow().as_ref() {
            select_text(dd, list, st.font.as_deref().unwrap_or(FONTS[0]));
        }
        if let Some((dd, list)) = c.size.borrow().as_ref() {
            select_text(dd, list, &exam_core::plain_number(st.font_size()));
        }
        if let Some(dd) = c.format.borrow().as_ref() {
            let name = numfmt::name_of(st.format_code());
            let i = FORMATS.iter().position(|f| *f == name).unwrap_or(FORMATS.len() - 1);
            dd.set_selected(i as u32);
        }
        c.updating.set(false);
    }

    pub fn toggle(&self) {
        self.body.set_reveal_child(!self.body.reveals_child());
    }
}
