//! Bundles everything in data/ (icons, stylesheets) into one GResource file.
//! The resource list is written here, so new icons need no manual registration.
use std::{env, fs, path::Path};

const PREFIX: &str = "/io/github/patchon_t/DoorForPenguin";

fn collect(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(dir).unwrap().flatten().collect();
    entries.sort_by_key(|e| e.path());
    for e in entries {
        let p = e.path();
        if p.is_dir() {
            collect(&p, base, out);
        } else if matches!(p.extension().and_then(|x| x.to_str()), Some("svg" | "css")) {
            out.push(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

fn main() {
    let data = Path::new("data");
    println!("cargo:rerun-if-changed=data");
    let mut files = Vec::new();
    collect(data, data, &mut files);
    let mut xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gresources>\n  <gresource prefix=\"{PREFIX}\">\n");
    for f in &files {
        let pre = if f.ends_with(".svg") {
            " preprocess=\"xml-stripblanks\""
        } else {
            ""
        };
        xml.push_str(&format!("    <file{pre}>{f}</file>\n"));
    }
    xml.push_str("  </gresource>\n</gresources>\n");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("resources.gresource.xml");
    fs::write(&out, xml).unwrap();
    glib_build_tools::compile_resources(&[data], out.to_str().unwrap(), "dfp.gresource");
}
