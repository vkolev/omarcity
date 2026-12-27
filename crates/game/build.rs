//! Compiles the built-in recipes and styles into the binary, so the game is a single file, and
//! gives its window a name.

use std::{env, fmt::Write, fs, path::Path};

fn main() {
    // See `app_id.rs`.
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "linux") {
        println!("cargo:rustc-link-arg=-Wl,--wrap=glfwDefaultWindowHints");
    }
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let mut code = String::new();
    for (name, folder) in [("BUILDINGS", "buildings"), ("STYLES", "styles")] {
        let folder = root.join(folder).canonicalize().unwrap();
        println!("cargo:rerun-if-changed={}", folder.display());
        let mut files: Vec<_> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "toml"))
            .collect();
        files.sort();
        writeln!(code, "pub const {name}: &[(&str, &str)] = &[").unwrap();
        for file in files {
            let stem = file.file_stem().unwrap().to_str().unwrap();
            writeln!(code, "    ({stem:?}, include_str!({:?})),", file.display().to_string()).unwrap();
        }
        writeln!(code, "];").unwrap();
    }
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("built_in.rs"), code).unwrap();
}
