//! Verification of the clean-room hello_console PE binary.
//!
//! Asserts PE headers, 64-bit AMD64 machine, console subsystem, and restricted KERNEL32 imports
//! both via in-memory clean-room parser and llvm-readobj.

use carrick_conformance_nt::pe::{
    parse_pe, verify_hello_console_pe, PeParseError, PeVerificationError, IMAGE_FILE_MACHINE_AMD64,
    IMAGE_SUBSYSTEM_WINDOWS_CUI,
};
use carrick_conformance_nt::programs::HELLO_CONSOLE;
use std::{path::Path, process::Command};

#[test]
fn test_verify_hello_console_pe() {
    let bytes = HELLO_CONSOLE.read();

    let info =
        verify_hello_console_pe(&bytes).expect("verify_hello_console_pe failed on built binary");

    assert_eq!(info.machine, IMAGE_FILE_MACHINE_AMD64);
    assert_eq!(info.subsystem, IMAGE_SUBSYSTEM_WINDOWS_CUI);

    let mut dlls: Vec<&str> = info.imports.keys().map(|s| s.as_str()).collect();
    dlls.sort();
    assert_eq!(dlls, vec!["kernel32.dll"]);

    let mut syms: Vec<&str> = info.imports["kernel32.dll"]
        .iter()
        .map(|s| s.as_str())
        .collect();
    syms.sort();
    assert_eq!(syms, vec!["ExitProcess", "GetStdHandle", "WriteFile"]);
}

/// Rust's own `llvm-readobj` reads the same out of the file. `rust-toolchain.toml` asks for it, so it's there.
#[test]
fn test_llvm_readobj_cross_check() {
    let told = Command::new("rustc")
        .args(["--print", "target-libdir"])
        .output();
    let told = told.expect("ask the compiler").stdout;
    let libdir = String::from_utf8(told).expect("a path");
    let tool = Path::new(libdir.trim()).join("../bin/llvm-readobj");
    let out = Command::new(&tool)
        .args(["--file-headers", "--coff-imports"])
        .arg(HELLO_CONSOLE.path())
        .output();
    let out = out.unwrap_or_else(|why| panic!("no {}: {why}", tool.display()));
    assert!(out.status.success(), "llvm-readobj can't read it");
    let said = String::from_utf8_lossy(&out.stdout);
    for word in [
        "IMAGE_FILE_MACHINE_AMD64",
        "IMAGE_SUBSYSTEM_WINDOWS_CUI",
        "Name: kernel32.dll",
        "Symbol: ExitProcess",
        "Symbol: GetStdHandle",
        "Symbol: WriteFile",
    ] {
        assert!(said.contains(word), "it doesn't say {word}: {said}");
    }
}

#[test]
fn test_parser_rejections() {
    // Too small
    assert_eq!(
        parse_pe(b"short").unwrap_err(),
        PeParseError::FileTooSmall(5)
    );

    // Invalid DOS magic
    let mut bad_dos = vec![0u8; 100];
    bad_dos[0] = 0x12;
    bad_dos[1] = 0x34;
    assert_eq!(
        parse_pe(&bad_dos).unwrap_err(),
        PeParseError::InvalidDosSignature(0x3412)
    );

    // Corrupt subsystem (tamper built binary)
    let mut tampered = HELLO_CONSOLE.read();

    // e_lfanew
    let e_lfanew = u32::from_le_bytes(tampered[0x3C..0x40].try_into().unwrap()) as usize;
    // Subsystem is at e_lfanew + 4 (PE sig) + 20 (COFF header) + 68
    let subsystem_offset = e_lfanew + 4 + 20 + 68;
    tampered[subsystem_offset] = 2; // Change to IMAGE_SUBSYSTEM_WINDOWS_GUI
    tampered[subsystem_offset + 1] = 0;

    let err = verify_hello_console_pe(&tampered).unwrap_err();
    assert_eq!(err, PeVerificationError::SubsystemMismatch(2));
}
