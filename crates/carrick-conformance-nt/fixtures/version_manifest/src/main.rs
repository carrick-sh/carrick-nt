//! Clean-room x86_64 Windows console fixture asking which version `VerifyVersionInfoW` says that Windows has, with a manifest that names Windows 10.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! "Targeting your application for Windows": a program that doesn't name Windows 10 in its manifest hears of an older version. So there are two programs with the same
//! questions, `version_plain.exe` and `version_manifest.exe`.
//!
//! Who needs it: libuv asks whether it's Windows 10 at least as it starts (`deps/uv/src/win` in Node v26.15.1, MIT licence), and Node's program has such a manifest.

#![no_std]
#![no_main]

#[path = "../../version_questions.rs"]
mod version_questions;

// "PE Format", "The .rsrc Section": a table of types, one of names and one of languages with one entry each, and then where the text is and how long. 24 is `RT_MANIFEST`, and
// 1 is `CREATEPROCESS_MANIFEST_RESOURCE_ID`. The long number names Windows 10 ("Application manifests", `supportedOS`).
core::arch::global_asm!(
    ".section .rsrc, \"dr\"",
    ".balign 4",
    ".long 0, 0, 0",
    ".short 0, 1",
    ".long 24, 0x80000018",
    ".long 0, 0, 0",
    ".short 0, 1",
    ".long 1, 0x80000030",
    ".long 0, 0, 0",
    ".short 0, 1",
    ".long 1033, 0x48",
    ".rva carrick_manifest",
    ".long 7f - carrick_manifest, 0, 0",
    "carrick_manifest:",
    ".ascii \"<?xml version='1.0' encoding='UTF-8' standalone='yes'?>\"",
    ".ascii \"<assembly xmlns='urn:schemas-microsoft-com:asm.v1' manifestVersion='1.0'>\"",
    ".ascii \"<compatibility xmlns='urn:schemas-microsoft-com:compatibility.v1'><application>\"",
    ".ascii \"<supportedOS Id='{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}'/>\"",
    ".ascii \"</application></compatibility></assembly>\"",
    "7:",
    ".text",
);
