#!/bin/sh
# What must be clean before a push. The flags are those of `scripts/lint.sh` in Carrick, because an outside workspace can't inherit them:
# the ones for a crate that runs in the kernel, for a door that takes a program's numbers, and for a library that somebody embeds.
#
# The crates that are older than these rules have only what clippy says by itself.
set -eu
cd "$(dirname "$0")/.."
unset RUSTFLAGS CARGO_TARGET_DIR
all="-D warnings"
tests="$all -A clippy::unwrap_used -A clippy::let_underscore_must_use -A clippy::mem_forget
    -A clippy::indexing_slicing -A clippy::cast_possible_truncation -A clippy::cast_possible_wrap
    -A clippy::cast_sign_loss -A clippy::fn_params_excessive_bools"
guest="$all -W clippy::panic -W clippy::expect_used -W clippy::unreachable -W clippy::unimplemented
    -W clippy::disallowed_macros -W clippy::large_stack_frames"
door="-W clippy::arithmetic_side_effects"
library="$door -W clippy::expect_used -W clippy::panic -W clippy::exit -W clippy::print_stdout
    -W clippy::print_stderr"
host=x86_64-unknown-linux-gnu
kernel=x86_64-unknown-none
windows=x86_64-pc-windows-msvc

cargo fmt --all --check
# The host sees nothing of our libraries: all of them is for Windows.
cargo clippy --locked --workspace --all-targets --target $host -- $tests
RUSTFLAGS="--cfg carrick_planted" CARGO_TARGET_DIR=target/planted \
    cargo clippy --locked --workspace --all-targets --target $host -- $tests
cargo clippy --locked --no-deps --target $windows --profile library -p carrick-ntdll -p carrick-kernel32 \
    -p carrick-kernelbase -p carrick-bcryptprimitives -p carrick-ws2-32 -p carrick-user32 \
    -p carrick-advapi32 -p carrick-winmm -p carrick-iphlpapi -p carrick-crypt32 -p carrick-dbghelp -- $all
cargo clippy --locked --no-deps --target $host -p carrick-nt --lib -- $all $library
cargo clippy --locked --no-deps --target $kernel -p carrick-nt-payload -p carrick-guest-nt \
    -p carrick-nt-user -- \
    $guest $door -W clippy::disallowed_types
cargo clippy --locked --no-deps --target $kernel -p carrick-kernel-both -- $guest
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
