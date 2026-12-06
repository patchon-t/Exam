//! The open document: which file it came from, the sheet tabs, and
//! New / Open / Save / Save As. Excel's .xlsx is the default format.

use crate::grid_view::GridView;
use exam_core::{file::with_xlsx_extension, FileKind, Workbook};
use gtk::{gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};

pub struct Document {
    pub book: Rc<RefCell<Workbook>>,
    window: glib::WeakRef<gtk::ApplicationWindow>,
    grid: GridView,
    /// Document name and state ("— Saved") in the title bar, if we draw one.
    title: Option<(gtk::Label, gtk::Label)>,
    tab_list: gtk::Box,
    tabs: RefCell<Vec<gtk::ToggleButton>>,
    message: Box<dyn Fn(&str)>,
    path: RefCell<Option<PathBuf>>,
    name: RefCell<String>,
    /// False for a file Exam did not write: saving over it loses what Exam
    /// does not read yet (formatting, charts, pictures), so we ask first.
    trusted: Cell<bool>,
    busy: Cell<bool>,
    untitled: Cell<u32>,
    /// Changed since it was opened or last saved.
    modified: Cell<bool>,
}

impl Document {
    pub fn new(
        window: &gtk::ApplicationWindow,
        book: Rc<RefCell<Workbook>>,
        grid: GridView,
        title: Option<(gtk::Label, gtk::Label)>,
        message: impl Fn(&str) + 'static,
    ) -> Rc<Document> {
        let tab_list = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        let doc = Rc::new(Document {
            book,
            window: window.downgrade(),
            grid,
            title,
            tab_list,
            tabs: RefCell::new(Vec::new()),
            message: Box::new(message),
            path: RefCell::new(None),
            name: RefCell::new("Budget 2027".into()),
            trusted: Cell::new(true),
            busy: Cell::new(false),
            untitled: Cell::new(0),
            modified: Cell::new(false),
        });
        doc.rebuild_tabs();
        doc.update_title("Not saved");
        let d = Rc::downgrade(&doc);
        doc.grid.connect_changed(move || {
            if let Some(d) = d.upgrade() {
                if !d.modified.replace(true) {
                    d.update_title("Edited, not saved");
                }
            }
        });
        // Undo on another sheet: show that sheet's tab.
        let d = Rc::downgrade(&doc);
        doc.grid.connect_show_sheet(move |i| {
            if let Some(t) = d.upgrade().and_then(|d| d.tabs.borrow().get(i).cloned()) {
                t.set_active(true);
            }
        });
        doc
    }

    pub fn is_modified(&self) -> bool {
        self.modified.get()
    }

    /// Keep a cell that is still being typed in. Returns true if that changed something.
    pub fn commit_pending_edit(&self) -> bool {
        self.grid.commit_edit() && self.modified.get()
    }

    /// The user chose not to save: closing should not ask again.
    pub fn forget_changes(&self) {
        self.modified.set(false);
    }

    fn window(&self) -> Option<gtk::ApplicationWindow> {
        self.window.upgrade()
    }

    /// The row under the grid: previous/next buttons, one tab per sheet, "+".
    pub fn sheet_tabs(self: &Rc<Self>) -> gtk::Box {
        let bx = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        bx.add_css_class("sheet-tabs");
        for (icon, tip, step) in [("chevron_left", "Previous sheet", -1), ("chevron_right", "Next sheet", 1)] {
            let b = gtk::Button::new();
            b.set_child(Some(&crate::icons::widget(icon, 18)));
            b.set_tooltip_text(Some(tip));
            let d = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(d) = d.upgrade() {
                    d.step_sheet(step);
                }
            });
            bx.append(&b);
        }
        bx.append(&self.tab_list);
        let add = gtk::Button::new();
        add.set_child(Some(&crate::icons::widget("add", 18)));
        add.set_tooltip_text(Some("New sheet"));
        add.set_action_name(Some("win.command"));
        add.set_action_target_value(Some(&"New sheet".to_variant()));
        bx.append(&add);
        bx
    }

    fn rebuild_tabs(self: &Rc<Self>) {
        while let Some(c) = self.tab_list.first_child() {
            self.tab_list.remove(&c);
        }
        let names: Vec<String> = self.book.borrow().sheets.iter().map(|s| s.name.clone()).collect();
        let mut tabs: Vec<gtk::ToggleButton> = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let t = gtk::ToggleButton::with_label(name);
            t.add_css_class("sheet-tab");
            if let Some(first) = tabs.first() {
                t.set_group(Some(first));
            } else {
                t.set_active(true);
            }
            let d = Rc::downgrade(self);
            t.connect_toggled(move |t| {
                if let (true, Some(d)) = (t.is_active(), d.upgrade()) {
                    d.grid.show_sheet(i);
                }
            });
            self.tab_list.append(&t);
            tabs.push(t);
        }
        *self.tabs.borrow_mut() = tabs;
    }

    fn step_sheet(&self, step: i32) {
        let tabs = self.tabs.borrow();
        let Some(cur) = tabs.iter().position(|t| t.is_active()) else {
            return;
        };
        let next = (cur as i32 + step).clamp(0, tabs.len() as i32 - 1) as usize;
        tabs[next].set_active(true);
    }

    fn update_title(&self, state: &str) {
        let name = self.name.borrow();
        if let Some(w) = self.window() {
            w.set_title(Some(&format!("{name} — Exam")));
        }
        if let Some((t, s)) = &self.title {
            t.set_text(&name);
            s.set_text(&format!("— {state}"));
            let tip = match &*self.path.borrow() {
                Some(p) => p.display().to_string(),
                None => "Not saved to a file yet. Save makes an Excel workbook (.xlsx).".into(),
            };
            t.set_tooltip_text(Some(&tip));
        }
    }

    /// Show another workbook in this window.
    fn replace(self: &Rc<Self>, book: Workbook, path: Option<PathBuf>, name: String, trusted: bool, state: &str) {
        *self.book.borrow_mut() = book;
        *self.path.borrow_mut() = path;
        *self.name.borrow_mut() = name;
        self.trusted.set(trusted);
        self.modified.set(false);
        self.rebuild_tabs();
        self.grid.reload();
        self.update_title(state);
        if let Some(w) = self.window() {
            gio::prelude::ActionGroupExt::activate_action(&w, "back", None);
        }
    }

    pub fn new_blank(self: &Rc<Self>) {
        let doc = self.clone();
        glib::spawn_future_local(async move {
            if !doc.confirm_discard().await {
                return;
            }
            let n = doc.untitled.get() + 1;
            doc.untitled.set(n);
            doc.replace(Workbook::blank(), None, format!("Book{n}"), true, "Not saved");
            (doc.message)("New workbook. Save keeps it as an Excel workbook (.xlsx).");
        });
    }

    pub fn new_sample(self: &Rc<Self>) {
        let doc = self.clone();
        glib::spawn_future_local(async move {
            if doc.confirm_discard().await {
                doc.replace(Workbook::sample(), None, "Budget 2027".into(), true, "Not saved");
            }
        });
    }

    /// If there are unsaved changes, ask whether to save them first.
    /// Returns false if the user cancelled (or saving failed).
    pub async fn confirm_discard(self: &Rc<Self>) -> bool {
        self.grid.commit_edit();
        if !self.modified.get() {
            return true;
        }
        let Some(window) = self.window() else { return true };
        let ask = gtk::AlertDialog::builder()
            .modal(true)
            .message(format!("Save changes to “{}”?", self.name.borrow()))
            .detail("Your changes are lost if you don't save them.")
            .buttons(["Cancel", "Don't Save", "Save"])
            .cancel_button(0)
            .default_button(2)
            .build();
        match ask.choose_future(Some(&window)).await {
            Ok(1) => true,
            Ok(2) => self.save_async().await,
            _ => false,
        }
    }

    /// Ask for a file to open.
    pub fn open(self: &Rc<Self>) {
        let doc = self.clone();
        glib::spawn_future_local(async move {
            if !doc.confirm_discard().await {
                return;
            }
            let Some(window) = doc.window() else { return };
            let filters = gio::ListStore::new::<gtk::FileFilter>();
            let all = gtk::FileFilter::new();
            all.set_name(Some("Spreadsheets (.xlsx, .xlsm, .xlsb, .xls, .ods)"));
            for p in FileKind::OPEN_PATTERNS {
                all.add_pattern(p);
                all.add_pattern(&p.to_ascii_uppercase());
            }
            filters.append(&all);
            filters.append(&xlsx_filter());
            let ods = gtk::FileFilter::new();
            ods.set_name(Some("OpenDocument spreadsheet (.ods)"));
            ods.add_suffix("ods");
            filters.append(&ods);
            let dialog = gtk::FileDialog::builder()
                .title("Open")
                .modal(true)
                .filters(&filters)
                .default_filter(&all)
                .build();
            if let Some(dir) = doc.start_folder() {
                dialog.set_initial_folder(Some(&gio::File::for_path(dir)));
            }
            if let Ok(file) = dialog.open_future(Some(&window)).await {
                if let Some(path) = file.path() {
                    doc.load(path);
                }
            }
        });
    }

    /// Open a file from the recent list or the command line.
    pub fn open_path(self: &Rc<Self>, path: PathBuf) {
        let doc = self.clone();
        glib::spawn_future_local(async move {
            if doc.confirm_discard().await {
                doc.load(path);
            }
        });
    }

    fn load(self: &Rc<Self>, path: PathBuf) {
        if self.busy.replace(true) {
            return;
        }
        let doc = self.clone();
        glib::spawn_future_local(async move {
            (doc.message)(&format!("Opening {}…", file_name(&path)));
            let p = path.clone();
            let result = gio::spawn_blocking(move || Workbook::open(&p)).await;
            doc.busy.set(false);
            match result {
                Ok(Ok(book)) => {
                    let kind = FileKind::from_path(&path);
                    let (state, msg) = match kind {
                        Some(FileKind::Xlsx) => ("Saved", "Opened. Only values, formulas and sheet names are read for now."),
                        _ => ("Saves as .xlsx", "Opened. Save makes a copy as an Excel workbook (.xlsx)."),
                    };
                    remember(&path);
                    doc.replace(book, Some(path.clone()), file_name(&path), false, state);
                    (doc.message)(msg);
                }
                Ok(Err(e)) => doc.error(&format!("Could not open “{}”", file_name(&path)), &e.to_string()),
                Err(_) => doc.error(&format!("Could not open “{}”", file_name(&path)), "Reading the file failed."),
            }
        });
    }

    /// Save to the current file. A new workbook, or one that is not .xlsx,
    /// goes through Save As.
    pub fn save(self: &Rc<Self>) {
        let doc = self.clone();
        glib::spawn_future_local(async move {
            doc.save_async().await;
        });
    }

    pub fn save_as(self: &Rc<Self>) {
        let doc = self.clone();
        glib::spawn_future_local(async move {
            doc.save_as_async().await;
        });
    }

    /// Returns true if the workbook was saved.
    async fn save_async(self: &Rc<Self>) -> bool {
        self.grid.commit_edit();
        let path = self.path.borrow().clone();
        let Some(path) = path.filter(|p| FileKind::from_path(p).is_some_and(FileKind::can_save)) else {
            return self.save_as_async().await;
        };
        if !self.trusted.get() {
            let Some(window) = self.window() else { return false };
            let ask = gtk::AlertDialog::builder()
                .modal(true)
                .message(format!("Save over “{}”?", file_name(&path)))
                .detail(
                    "Exam keeps sheet names, values, formulas, bold text and fill colours. \
                     Other formatting, charts, pictures and comments in this file are not kept yet.",
                )
                .buttons(["Cancel", "Save a Copy…", "Save"])
                .cancel_button(0)
                .default_button(1)
                .build();
            match ask.choose_future(Some(&window)).await {
                Ok(2) => {}
                Ok(1) => return self.save_as_async().await,
                _ => return false,
            }
        }
        self.write(path).await
    }

    async fn save_as_async(self: &Rc<Self>) -> bool {
        self.grid.commit_edit();
        let Some(window) = self.window() else { return false };
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        let xlsx = xlsx_filter();
        filters.append(&xlsx);
        let stem = match &*self.path.borrow() {
            Some(p) => p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            None => self.name.borrow().clone(),
        };
        let dialog = gtk::FileDialog::builder()
            .title("Save As")
            .modal(true)
            .filters(&filters)
            .default_filter(&xlsx)
            .initial_name(format!("{stem}.xlsx"))
            .build();
        if let Some(dir) = self.start_folder() {
            dialog.set_initial_folder(Some(&gio::File::for_path(dir)));
        }
        let Ok(file) = dialog.save_future(Some(&window)).await else {
            return false;
        };
        let Some(chosen) = file.path() else { return false };
        let path = with_xlsx_extension(&chosen);
        // The dialog asked about replacing `chosen`; ask again if we changed the name.
        if path != chosen && path.exists() {
            let ask = gtk::AlertDialog::builder()
                .modal(true)
                .message(format!("“{}” already exists. Replace it?", file_name(&path)))
                .buttons(["Cancel", "Replace"])
                .cancel_button(0)
                .default_button(0)
                .build();
            if ask.choose_future(Some(&window)).await != Ok(1) {
                return false;
            }
        }
        self.write(path).await
    }

    async fn write(self: &Rc<Self>, path: PathBuf) -> bool {
        if self.busy.replace(true) {
            return false;
        }
        let book = self.book.borrow().clone();
        let p = path.clone();
        let result = gio::spawn_blocking(move || book.save_xlsx(&p)).await;
        self.busy.set(false);
        match result {
            Ok(Ok(())) => {
                remember(&path);
                *self.name.borrow_mut() = file_name(&path);
                *self.path.borrow_mut() = Some(path.clone());
                self.trusted.set(true);
                self.modified.set(false);
                self.update_title("Saved");
                (self.message)(&format!("Saved {}", path.display()));
                true
            }
            Ok(Err(e)) => {
                self.error(&format!("Could not save “{}”", file_name(&path)), &e.to_string());
                false
            }
            Err(_) => {
                self.error(&format!("Could not save “{}”", file_name(&path)), "Writing the file failed.");
                false
            }
        }
    }

    fn start_folder(&self) -> Option<PathBuf> {
        match &*self.path.borrow() {
            Some(p) => p.parent().map(Path::to_path_buf),
            None => glib::user_special_dir(glib::UserDirectory::Documents).filter(|d| d.is_dir()),
        }
    }

    fn error(&self, message: &str, detail: &str) {
        (self.message)(message);
        let Some(window) = self.window() else { return };
        gtk::AlertDialog::builder()
            .modal(true)
            .message(message)
            .detail(detail)
            .buttons(["Close"])
            .build()
            .show(Some(&window));
    }
}

fn xlsx_filter() -> gtk::FileFilter {
    let f = gtk::FileFilter::new();
    f.set_name(Some("Excel workbook (.xlsx)"));
    f.add_suffix("xlsx");
    f.add_mime_type(FileKind::OPEN_MIME_TYPES[0]);
    f
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Add to the desktop's list of recent files (shown in the File view).
fn remember(path: &Path) {
    gtk::RecentManager::default().add_item(&gio::File::for_path(path).uri());
}

/// Recent spreadsheets that still exist, newest first: (path, modified).
pub fn recent_files(limit: usize) -> Vec<(PathBuf, glib::DateTime)> {
    let mut items: Vec<(PathBuf, glib::DateTime)> = gtk::RecentManager::default()
        .items()
        .into_iter()
        .filter_map(|info| {
            let path = gio::File::for_uri(&info.uri()).path()?;
            (FileKind::from_path(&path).is_some() && path.is_file()).then(|| (path, info.modified()))
        })
        .collect();
    items.sort_by(|a, b| b.1.cmp(&a.1));
    items.truncate(limit);
    items
}
