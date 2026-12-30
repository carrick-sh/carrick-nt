//! What these tests share: the kernel with both, and a machine.
#![allow(dead_code, reason = "each file with tests uses some of it")]
use carrick::{Counts, LaunchSpec, Machine, Output, Stdio, System};
use carrick_bare::HangLimit;
pub use carrick_ladder::run::ANSWERS;
use carrick_ladder::run::watched;
use carrick_wire::Out;
use std::{sync::LazyLock, time::Duration};

/// Far longer than any test here takes.
pub const LIMIT: HangLimit = HangLimit::secs(120);
pub const ALL: Stdio = Stdio::Captured { most: 4 << 20 };

static KERNEL: LazyLock<Vec<u8>> =
    LazyLock::new(|| carrick_bare::build_kernel("carrick-kernel-both", "carrick-kernel-both"));
pub fn machine(cpus: u32) -> Machine {
    machine_with(cpus, 128 << 20)
}
/// `memory` is in bytes.
pub fn machine_with(cpus: u32, memory: u64) -> Machine {
    let system = System::from_kernel_file(KERNEL.clone());
    let machine = Machine::builder(system).cpus(cpus).memory(memory);
    watched(machine.start(LIMIT.time() / 2).expect("a machine"))
}
/// One test at a time has a machine. If it never ends, it says what everybody waited for.
///
/// The first one builds the kernel, and on a busy machine that can take minutes. So it comes before the test's limit.
pub fn alone(test: impl FnOnce() + Send + 'static) {
    alone_within(LIMIT, test)
}
/// The same, for a test with a limit of its own.
pub fn alone_within(limit: HangLimit, test: impl FnOnce() + Send + 'static) {
    LazyLock::force(&KERNEL);
    carrick_bare::alone(limit, test)
}
/// The machine stops, and nothing of its programs is left.
pub fn nothing_is_left(machine: Machine) -> Counts {
    let counts = machine.shutdown_counted(Duration::ZERO, ANSWERS.time());
    let counts = counts.expect("every CPU halts");
    let out = Out::of(|what| counts.kernel[what as usize]);
    assert_eq!(out, Some(Out::NOTHING), "something is left");
    counts
}
pub fn run(machine: &Machine, what: LaunchSpec) -> Output {
    let what = LaunchSpec {
        stdout: ALL,
        stderr: ALL,
        ..what
    };
    let running = machine.run(what).expect("it starts");
    running.wait_with_output().expect("it ends")
}
