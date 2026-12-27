//! Our reader finds the same in our programs as somebody else's: `llvm-readobj`, which comes with Rust. `rust-toolchain.toml` asks for it,
//! so it's there.
use carrick_conformance_nt::programs::{Kept, ALL};
use carrick_pe_loader::{parse_all_imports, parse_export_directory, PeHeaders};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn tool() -> PathBuf {
    let told = Command::new("rustc")
        .args(["--print", "target-libdir"])
        .output();
    let libdir = String::from_utf8(told.expect("ask the compiler").stdout).expect("a path");
    Path::new(libdir.trim()).join("../bin/llvm-readobj")
}
/// The lines of its answer that begin with one of these words, without what it adds in brackets.
fn it_says(tool: &Path, kept: &Kept) -> Vec<String> {
    let out = Command::new(tool)
        .args(["--file-headers", "--coff-imports", "--coff-exports"])
        .arg(kept.path())
        .output();
    let out = out.unwrap_or_else(|why| panic!("no {}: {why}", tool.display()));
    assert!(out.status.success(), "llvm-readobj can't read {kept:?}");
    let said = String::from_utf8(out.stdout).expect("text");
    let known = [
        "SectionCount: ",
        "AddressOfEntryPoint: ",
        "ImageBase: ",
        "SizeOfImage: ",
        "Subsystem: ",
        "Name: ",
        "Symbol: ",
    ];
    let lines = said.lines().map(str::trim);
    let lines = lines.filter(|line| known.iter().any(|word| line.starts_with(word)));
    lines
        .map(|line| line.split(" (").next().unwrap_or(line).to_owned())
        .collect()
}
/// The same lines, out of what our reader finds.
fn we_say(kept: &Kept) -> Vec<String> {
    let file = kept.read();
    let heads = PeHeaders::parse(&file).expect("one of our programs");
    let its = &heads.optional;
    let mut all = vec![
        format!("SectionCount: {}", heads.sections.len()),
        format!("AddressOfEntryPoint: 0x{:X}", its.address_of_entry_point),
        format!("ImageBase: 0x{:X}", its.image_base),
        format!("SizeOfImage: {}", its.size_of_image),
        "Subsystem: IMAGE_SUBSYSTEM_WINDOWS_CUI".to_owned(),
    ];
    let mut library = None;
    for import in parse_all_imports(&heads, &file).expect("its imports") {
        if library.as_ref() != Some(&import.dll_name) {
            all.push(format!("Name: {}", import.dll_name));
            library = Some(import.dll_name.clone())
        }
        all.push(format!("Symbol: {}", import.symbol))
    }
    let exports = parse_export_directory(&heads, &file).expect("its exports");
    for export in exports.iter().flat_map(|its| &its.exports) {
        let name = export.name.as_deref();
        all.push(format!("Name: {}", name.unwrap_or_default()))
    }
    all
}

#[test]
fn both_readers_find_the_same() {
    let tool = tool();
    for kept in &ALL {
        let (mut ours, mut its) = (we_say(kept), it_says(&tool, kept));
        ours.sort();
        its.sort();
        assert_eq!(ours, its, "{kept:?}");
    }
}
