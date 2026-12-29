//! Our reader finds the same in a program as somebody else's: `llvm-readobj`, which comes with Rust. `rust-toolchain.toml` asks for it,
//! so it's there. Both get all programs that we keep, and those made-up ones that have what no kept one has.
#[path = "../../carrick-pe-loader/tests/made/mod.rs"]
#[expect(dead_code, reason = "others use the rest")]
mod made;

use carrick_conformance_nt::programs::{ALL, HELLO_CONSOLE};
use carrick_pe_loader::{
    parse_all_imports, parse_export_directory, ExportTarget, PeHeaders, PeLoader,
    StubExportProvider, VirtualAddress,
};
use std::{
    fs,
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

/// What it says about a file, a fact in each line. A fact has the names of all that it lies in, so a function stands behind its library.
fn it_says(tool: &Path, name: &str, file: &[u8]) -> Vec<String> {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, file).expect("write the file");
    let out = Command::new(tool)
        .args(["--file-headers", "--coff-imports", "--coff-exports"])
        .args(["--coff-basereloc", "--coff-tls-directory"])
        .arg(&path)
        .output();
    let out = out.unwrap_or_else(|why| panic!("no {}: {why}", tool.display()));
    let complains = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        out.status.success() && complains.is_empty(),
        "llvm-readobj complains about {name}: {complains}"
    );
    let said = String::from_utf8(out.stdout).expect("text");
    // Behind a number it has the same once more, in brackets.
    let lines = said.lines().map(|line| line.trim().split(" (").next());
    let mut lines = lines.map(Option::unwrap_or_default);
    let mut all = Vec::new();
    let mut library = String::new();
    while let Some(line) = lines.next() {
        let (key, value) = line.split_once(": ").unwrap_or((line, ""));
        match key {
            "SectionCount" | "AddressOfEntryPoint" | "ImageBase" | "SizeOfImage" | "Subsystem" => {
                all.push(line.to_owned())
            }
            "Name" => value.clone_into(&mut library),
            "Symbol" => all.push(format!("{library} has {value}")),
            "Export {" | "Entry {" => {
                let its: Vec<_> = lines.by_ref().take_while(|line| *line != "}").collect();
                // Such an entry changes nothing. It only fills a list up.
                if its.first() != Some(&"Type: ABSOLUTE") {
                    all.push(its.join(", "))
                }
            }
            "StartAddressOfRawData"
            | "EndAddressOfRawData"
            | "AddressOfIndex"
            | "AddressOfCallBacks"
            | "SizeOfZeroFill" => all.push(line.to_owned()),
            _ => (),
        }
    }
    all
}
/// The same lines, out of what our reader finds.
fn we_say(name: &str, file: &[u8]) -> Vec<String> {
    let heads = PeHeaders::parse(file).unwrap_or_else(|why| panic!("{name}: {why}"));
    let its = &heads.optional;
    let mut all = vec![
        format!("SectionCount: {}", heads.sections.len()),
        format!("AddressOfEntryPoint: 0x{:X}", its.address_of_entry_point.0),
        format!("ImageBase: 0x{:X}", its.image_base),
        format!("SizeOfImage: {}", its.size_of_image),
        "Subsystem: IMAGE_SUBSYSTEM_WINDOWS_CUI".to_owned(),
    ];
    for import in parse_all_imports(&heads, file).expect("its imports") {
        all.push(format!("{} has {}", import.dll_name, import.symbol))
    }
    let exports = parse_export_directory(&heads, file).expect("its exports");
    for (its, export) in exports
        .iter()
        .flat_map(|its| its.exports.iter().map(move |one| (its, one)))
    {
        // The other side knows only the first name of a function, and names are in the order of the alphabet.
        let name = its
            .names
            .iter()
            .find(|(_, number)| **number == export.ordinal);
        let name = name.map_or("", |(name, _)| name);
        let ExportTarget::Rva(at) = export.target else {
            panic!("{name} is in another library")
        };
        all.push(format!(
            "Ordinal: {}, Name: {name}, RVA: 0x{:X}",
            export.ordinal, at.0
        ))
    }
    // Somewhere else than it wants to lie. Otherwise nobody looks at its relocations.
    let elsewhere = VirtualAddress::new(0x7ffd_0000_0000);
    let loader = PeLoader::new(StubExportProvider::with_synthetic_fallback(1 << 32));
    let plan = loader
        .with_base(elsewhere)
        .load(file)
        .unwrap_or_else(|why| panic!("{name}: {why}"));
    for place in plan.relocations.iter() {
        let place = place.unwrap_or_else(|why| panic!("{name}: {why}"));
        all.push(format!("Type: DIR64, Address: 0x{:X}", place.0))
    }
    if let Some(tls) = &plan.tls {
        let range = tls.raw_data_range;
        // They have moved with the file, and the other side reads where they would be.
        let wanted = |at: VirtualAddress| at.as_u64() - elsewhere.as_u64() + its.image_base;
        all.extend([
            format!("StartAddressOfRawData: 0x{:X}", wanted(range.start)),
            format!("EndAddressOfRawData: 0x{:X}", wanted(range.end)),
            format!("AddressOfIndex: 0x{:X}", wanted(tls.index_va)),
            format!("AddressOfCallBacks: 0x{:X}", wanted(tls.callbacks_va)),
            format!("SizeOfZeroFill: 0x{:X}", tls.size_of_zero_fill),
        ])
    }
    all
}

#[test]
fn both_readers_find_the_same() {
    let hello = HELLO_CONSOLE.read();
    let kept = ALL.iter().map(|kept| (kept.file, kept.read()));
    let made = [
        ("with relocations", made::with_relocations(&hello)),
        ("with thread-local data", made::with_tls(&hello)),
        ("with delayed imports", made::with_delayed(&hello)),
        (
            "with two names",
            made::with_named(&hello, 7, 2, &[(0, 0), (4, 1), (8, 0)], b"one\0two\0uno\0"),
        ),
        ("with 96 sections", made::with_sections(&hello, 96)),
    ];
    let tool = tool();
    for (name, file) in kept.chain(made) {
        let (mut ours, mut its) = (we_say(name, &file), it_says(&tool, name, &file));
        // The order is the only thing that they may see in another way: of delayed imports, and of what lies in the heads.
        ours.sort();
        its.sort();
        assert_eq!(ours, its, "{name}");
    }
}
/// A line of one library doesn't look like that of another. Otherwise the test above would let a function change sides.
#[test]
fn a_function_stands_behind_its_library() {
    let its = made::with_delayed(&HELLO_CONSOLE.read());
    let ours = we_say("with delayed imports", &its);
    for line in ["kernel32.dll has WriteFile", "library.dll has Later"] {
        assert!(
            ours.iter().any(|one| one == line),
            "no {line:?} in {ours:#?}"
        )
    }
}
