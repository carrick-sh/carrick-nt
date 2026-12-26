//! Links a kernel file the way its CPU leaf says. From carrick's `build/kernel-file.rs`, for our one CPU.
use std::env;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let var = |name: &str| env::var(name).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "none" {
        return;
    }
    if var("CARGO_CFG_TARGET_ARCH") != "x86_64" {
        println!("cargo::error=NT programs run on x86-64 only");
        return;
    }
    // The leaf's own build script says it, and Cargo gives it to us.
    let script = var("DEP_CARRICK_CPU_X86_SCRIPT");
    if script.is_empty() {
        println!(
            "cargo::error=A kernel file needs carrick-cpu-x86 among its own dependencies, which says how to link it"
        );
        return;
    }
    println!("cargo::rerun-if-changed={script}");
    println!("cargo::rustc-link-arg-bins=-T{script}");
    // It runs at the one place that its script says.
    println!("cargo::rustc-link-arg-bins=--no-pie");
}
