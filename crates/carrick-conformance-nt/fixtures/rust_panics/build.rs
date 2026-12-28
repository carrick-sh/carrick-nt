//! The standard library asks the linker for `kernel32.lib` and four others, which come with Microsoft's kit. This makes files with these names and
//! nothing in them: every function is in the one file that `windows-sys` brings along.
use std::{env, fs, path::PathBuf};

fn main() {
    let libs = PathBuf::from(env::var_os("OUT_DIR").expect("cargo says where"));
    for name in ["kernel32", "ntdll", "userenv", "ws2_32", "dbghelp"] {
        // A library begins with these eight bytes, and this one ends there.
        fs::write(libs.join(name).with_extension("lib"), "!<arch>\n").expect("there is room");
    }
    println!("cargo:rustc-link-search=native={}", libs.display());
    println!("cargo:rerun-if-changed=build.rs");
}
