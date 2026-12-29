//! Clean-room x86_64 Windows console fixture asking which version `VerifyVersionInfoW` says that Windows has, without a manifest.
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
