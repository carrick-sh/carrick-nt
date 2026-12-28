//! A second personality in the kernel file costs the programs of the first one nothing.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
use carrick::{End, How, Machine, System};
use carrick_conformance_nt::beside::{Counts, Life, TakesTurns, did_the_same};
use carrick_ladder::{
    programs::named,
    rounds::{OF_A_FORK, OF_A_PIPE, OF_A_YIELD},
    run::{launch, watched},
};
use carrick_wire::Count;
use common::*;
use std::{
    array,
    io::{Write, stderr},
    time::Instant,
};

/// One of the ladder's programs, its arguments and its exit code.
type Work = (&'static str, &'static [&'static str], u32);

/// All that a kernel counts from the start of its machine to its end. On one CPU nothing here depends on who is faster, unless the clock cuts
/// somebody: see `Rounds` in the ladder's `tests/children.rs`.
fn counts(kernel: impl Fn() -> System, work: Option<Work>) -> Life {
    let machine = Machine::builder(kernel()).cpus(1).memory(128 << 20);
    let machine = watched(machine.start(LIMIT.time() / 2).expect("a machine"));
    // Only the program's own time: while a machine starts or ends nobody takes turns, so that would excuse alarms.
    let begins = Instant::now();
    if let Some((name, args, code)) = work {
        let how = How::Exited;
        let its = run(&machine, launch(named(name), args)).end;
        assert_eq!(its, End { how, code }, "{name}");
    }
    let took = begins.elapsed();
    let counts = nothing_is_left(machine).kernel;
    Life { counts, took }
}
/// What the program has added to a machine that does nothing.
fn adds(kernel: impl Fn() -> System, work: Work) -> Life {
    let (with, without) = (counts(&kernel, Some(work)), counts(&kernel, None));
    let counts: Counts = array::from_fn(|n| with.counts[n] - without.counts[n]);
    Life { counts, ..with }
}

/// Calls, faults, switches, trips to the host, copies, pages and pieces: each number is the same as in the kernel that Carrick ships, which
/// knows Linux only. If two processes take turns, the clock may cut one of them, and `carrick_conformance_nt::beside` says what that may change.
#[test]
fn linux_programs_cost_what_they_cost_alone() {
    // Before the test's limit begins, as in `alone`.
    let name = "carrick-kernel-both";
    let file = carrick_bare::build_kernel_as("release", name, name);
    alone(move || {
        let both = || System::from_kernel_file(file.clone());
        let two = |cuts, rights_back, both_write| {
            Some(TakesTurns {
                cuts,
                rights_back,
                both_write,
            })
        };
        let mut cut = [0; 2];
        for (work, takes_turns) in [
            // One process, and nobody waits for its CPU.
            (("hello", &[][..], 7), None),
            // In each round the parent writes to one page after its child has gone, and gets its right to that back.
            (
                ("costs", &["fork", "100", "2", "3", "2", "1"], 0),
                two(OF_A_FORK, 100, 100),
            ),
            (("costs", &["pipe", "100"], 0), two(OF_A_PIPE, 0, 1)),
            (("costs", &["yield", "100"], 0), two(OF_A_YIELD, 0, 1)),
        ] {
            let (alone, both) = (adds(carrick_linux::linux, work), adds(both, work));
            let calls = alone.counts[Count::Call as usize];
            assert!(calls > 0, "{work:?} has called nobody");
            let cuts = [&alone, &both].map(Life::cuts);
            cut.iter_mut().zip(cuts).for_each(|(all, its)| *all += its);
            let [one, two] = [&alone, &both]
                .map(|life| (life.cuts(), life.counts[Count::Alarm as usize], life.took));
            eprintln!(
                "{work:?}, with its cuts, alarms and time: {one:?} alone, {two:?} beside the other personality"
            );
            if let Some(takes_turns) = takes_turns {
                let same = did_the_same(&takes_turns, [&alone, &both]);
                same.unwrap_or_else(|why| panic!("{work:?}, in the order of `Count`: {why}"))
            } else {
                let what = "in the order of `Count`";
                assert_eq!(both.counts, alone.counts, "{work:?}, {what}");
            }
        }
        let [one, two] = cut;
        // Straight to the error output, so that a run that passes shows it too. A kernel that is always cut more often is worth a look.
        let line = format!("cuts in all: {one} alone, {two} beside the other personality");
        writeln!(stderr(), "{line}").expect("the error output");
    })
}
