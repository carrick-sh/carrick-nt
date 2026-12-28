//! The standard library asks the linker for `kernel32.lib` and four others, which come with Microsoft's kit. The files in `libs` have these names
//! and are empty: every function is in the one file that `windows-sys` brings along.

fn main() {
    let here = std::env::var("CARGO_MANIFEST_DIR").expect("cargo says where it is");
    println!("cargo:rustc-link-search=native={here}/libs");
    println!("cargo:rerun-if-changed=build.rs");
}
