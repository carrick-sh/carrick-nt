#!/bin/sh
# Plants every mistake that our crates list, one in each run, and wants their tests to fail with the right words.
# `mistakes.sh WORD` tries only those with this word in their names. `mistakes.sh 1/2` tries the first of two parts, and any number of parts will do.
# To try one by hand, set these two variables and CARRICK_PLANTED=crate_name::Name for `cargo test`.
set -eu
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/target/planted"
export RUSTFLAGS="--cfg carrick_planted"
# Nobody looks into these builds with a debugger.
export CARGO_PROFILE_DEV_DEBUG=0
exec cargo run --quiet --locked --package carrick-nt-mistakes -- "$@"
