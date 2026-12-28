// Keep native flag resources in sync with the existing desktop asset directory.
use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"))
        .join("../windows/web/flags");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut paths: Vec<_> = fs::read_dir(&root)
        .expect("read desktop flag assets")
        .map(|entry| entry.expect("desktop flag directory entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext == "png" || ext == "svg")
        })
        .collect();
    paths.sort_unstable();
    let mut table =
        String::from("fn flag_asset(path: &str) -> Option<&'static [u8]> {\nmatch path {\n");
    for path in paths {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("flag file name");
        let key = format!("flags/{name}");
        let source = format!("/../windows/web/flags/{name}");
        table.push_str(&format!(
            "{key:?} => Some(include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {source:?}))),\n"
        ));
    }
    table.push_str("_ => None,\n}\n}\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo build output directory"));
    fs::write(out.join("flags.rs"), table).expect("write embedded desktop flag table");
}
