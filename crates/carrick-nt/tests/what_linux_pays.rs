//! A second personality in the kernel file costs the programs of the first one nothing.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
use carrick::{End, How, Machine, System};
use carrick_ladder::{
    programs::named,
    run::{launch, watched},
};
use carrick_wire::Count;
use common::*;
use std::array;

/// One of the ladder's programs, its arguments and its exit code.
type Work = (&'static str, &'static [&'static str], u32);

/// All that a kernel counts from the start of its machine to its end. On one CPU nothing here depends on who is faster: see `Rounds` in
/// the ladder's `tests/children.rs`.
fn counts(kernel: impl Fn() -> System, work: Option<Work>) -> [u64; Count::ALL] {
    let machine = Machine::builder(kernel()).cpus(1).memory(128 << 20);
    let machine = watched(machine.start(LIMIT.time() / 2).expect("a machine"));
    if let Some((name, args, code)) = work {
        let how = How::Exited;
        let its = run(&machine, launch(named(name), args)).end;
        assert_eq!(its, End { how, code }, "{name}");
    }
    nothing_is_left(machine).kernel
}
/// What the program has added to a machine that does nothing.
fn adds(kernel: impl Fn() -> System, work: Work) -> [u64; Count::ALL] {
    let (with, without) = (counts(&kernel, Some(work)), counts(&kernel, None));
    array::from_fn(|n| with[n] - without[n])
}

/// Calls, faults, switches, trips to the host, copies, pages and pieces: each number is the same as in the kernel that Carrick ships, which
/// knows Linux only.
#[test]
fn linux_programs_cost_what_they_cost_alone() {
    alone(|| {
        let name = "carrick-kernel-both";
        let file = carrick_bare::build_kernel_as("release", name, name);
        let both = || System::from_kernel_file(file.clone());
        for work in [
            ("hello", &[][..], 7),
            ("costs", &["fork", "100", "2", "3", "2", "1"], 0),
            ("costs", &["pipe", "100"], 0),
            ("costs", &["yield", "100"], 0),
        ] {
            let alone = adds(carrick_linux::linux, work);
            assert!(
                alone[Count::Call as usize] > 0,
                "{work:?} has called nobody"
            );
            assert_eq!(adds(both, work), alone, "{work:?}, in the order of `Count`");
        }
    })
}
