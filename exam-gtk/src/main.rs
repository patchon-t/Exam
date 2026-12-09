//! Exam: a spreadsheet for Linux, part of the Door for Penguin project.
//!
//! The window, styled for the desktop it runs on, opens and saves Excel
//! workbooks (.xlsx is the default format). Editing cells comes next.

mod backstage;
mod desktop;
mod document;
mod grid_view;
mod icons;
mod options;
mod print;
mod ribbon;
mod settings;
mod theme;
mod window;

use desktop::{Desktop, Profile};
use gtk::{gdk, gio, glib, prelude::*};

pub const APP_ID: &str = "io.github.patchon_t.Exam";

const HELP: &str = "\
Exam — a spreadsheet for Linux (a Door for Penguin project)

Usage: exam [OPTIONS] [FILE...]

Opens each FILE in its own window. Exam opens .xlsx, .xlsm, .xlsb, .xls
and .ods files, and saves Excel workbooks (.xlsx).

Options:
  --desktop <ID>      Use another desktop's style (to preview it)
                      IDs: gnome kde xfce cinnamon mate budgie pantheon cosmic
                           lxqt lxde deepin hyprland sway i3 niri tiling unknown
  --titlebar <MODE>   client  (we draw the title bar)
                      server  (the window manager draws it, X11 only)
                      none    (no title bar or window buttons)
  --dark, --light     Force dark or light mode (default: follow the system)
  --print-desktop     Print the detected desktop and style, then exit
  -V, --version       Show the version
  -h, --help          Show this help

The same settings can be given as environment variables:
  EXAM_DESKTOP, EXAM_TITLEBAR, EXAM_COLOR_SCHEME=dark|light
";

struct Options {
    desktop: Option<Desktop>,
    titlebar: Option<desktop::TitleBar>,
    scheme: theme::Scheme,
    print_desktop: bool,
    files: Vec<std::path::PathBuf>,
}

fn parse_args() -> Result<Options, String> {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let mut o = Options {
        desktop: None,
        titlebar: None,
        scheme: theme::Scheme::System,
        print_desktop: false,
        files: Vec::new(),
    };
    if let Some(v) = env("EXAM_DESKTOP") {
        o.desktop = Some(Desktop::from_id(&v).ok_or(format!("Unknown EXAM_DESKTOP value: {v}"))?);
    }
    if let Some(v) = env("EXAM_TITLEBAR") {
        o.titlebar = Some(desktop::parse_titlebar(&v).ok_or(format!("Unknown EXAM_TITLEBAR value: {v}"))?);
    }
    match env("EXAM_COLOR_SCHEME").as_deref() {
        Some("dark") => o.scheme = theme::Scheme::Dark,
        Some("light") => o.scheme = theme::Scheme::Light,
        _ => {}
    }
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--desktop" => {
                let v = args.next().ok_or("--desktop needs a value")?;
                o.desktop = Some(Desktop::from_id(&v).ok_or(format!("Unknown desktop: {v}"))?);
            }
            "--titlebar" => {
                let v = args.next().ok_or("--titlebar needs a value")?;
                o.titlebar = Some(desktop::parse_titlebar(&v).ok_or(format!("Unknown title bar mode: {v}"))?);
            }
            "--dark" => o.scheme = theme::Scheme::Dark,
            "--light" => o.scheme = theme::Scheme::Light,
            "--print-desktop" => o.print_desktop = true,
            "-V" | "--version" => {
                println!("Exam {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "-h" | "--help" => {
                print!("{HELP}");
                std::process::exit(0);
            }
            "--" => o.files.extend(args.by_ref().map(absolute)),
            other if !other.starts_with('-') || other == "-" => o.files.push(absolute(a)),
            other => return Err(format!("Unknown option: {other}\nRun with --help to see the options.")),
        }
    }
    Ok(o)
}

/// A file path or file:// URI from the command line, made absolute.
fn absolute(arg: String) -> std::path::PathBuf {
    if arg.starts_with("file://") {
        if let Some(p) = gio::File::for_uri(&arg).path() {
            return p;
        }
    }
    std::path::absolute(&arg).unwrap_or_else(|_| arg.into())
}

fn make_profile(o: &Options) -> Profile {
    let wayland = gdk::Display::default().is_some_and(|d| d.type_().name().contains("Wayland"));
    let detected = desktop::detect(|k| std::env::var(k).ok());
    // The command line wins over File → Options.
    let chosen = o.desktop.or(settings::get().style);
    let desktop = chosen.unwrap_or(detected);
    Profile {
        desktop,
        family: desktop.family(),
        titlebar: desktop::choose_titlebar(desktop, wayland, o.titlebar),
        wayland,
        forced: chosen.is_some(),
    }
}

fn main() -> glib::ExitCode {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return glib::ExitCode::FAILURE;
        }
    };
    gio::resources_register_include!("exam.gresource").expect("bundled resources");

    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let opts = std::rc::Rc::new(opts);
    app.connect_activate(move |app| {
        let profile = make_profile(&opts);
        if opts.print_desktop {
            println!(
                "Desktop: {}\nStyle: {}\nSession: {}\nTitle bar: {:?}",
                profile.desktop.display_name(),
                profile.family.id(),
                if profile.wayland { "Wayland" } else { "X11" },
                profile.titlebar
            );
            app.quit();
            return;
        }
        gtk::Window::set_default_icon_name(APP_ID);
        let scheme = match opts.scheme {
            theme::Scheme::System => settings::get().scheme,
            s => s,
        };
        theme::init(&profile, scheme);
        icons::init();
        if opts.files.is_empty() {
            window::build(app, profile, window::Start::Sample).present();
        }
        for f in &opts.files {
            window::build(app, profile, window::Start::File(f.clone())).present();
        }
    });
    // Our own options are parsed above, so GTK only sees the program name.
    app.run_with_args(&[std::env::args().next().unwrap_or_default()])
}
