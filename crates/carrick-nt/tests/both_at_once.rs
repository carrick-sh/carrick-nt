//! Every finished slice-2 Linux program (`slice_2` minus `unfinished`), run as process 1
//! (`Form::First` only, not as a child process), matches its native Linux record on x86-64 KVM
//! while one Windows program waits on an unread pipe and `hello_console.exe` starts and ends in a
//! loop around it.
//!
//! It uses Carrick's own slice-2 list, records and comparator (`tests/forms.rs` in `carrick-ladder`
//! runs the same programs without Windows neighbours, and also covers other forms).
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{How, LaunchSpec, Machine};
use carrick_bare::HangLimit;
use carrick_conformance_nt::programs::HELLO_CONSOLE;
use carrick_ladder::{
    gets_on::{GetsOn, Limits, Work},
    native::{compare_run, record_of},
    programs::{Case, Form, ON_ONE, TargetArch, does_without, slice_2, unfinished},
    run::{digest, launch_case_once},
};
use carrick_nt::{Parameters, Program};
use carrick_wire::Count;
use common::*;
use ours::*;
use std::{
    fmt::Debug,
    io::Read,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, channel},
    },
    thread,
    time::{Duration, Instant},
};

const HOST: TargetArch = TargetArch::X86_64;
/// Far longer than any of them takes, also on a very busy host.
const AT_ALL: Duration = Duration::from_secs(120);
/// Longer than if every one of them did nothing.
const IN_ALL: HangLimit = HangLimit::secs(7_200);
/// How often somebody looks whether it still gets on.
const LOOKS: Duration = Duration::from_millis(20);

fn says(why: impl Debug) -> String {
    format!("{why:?}")
}
/// One after the other, until the Linux program is over. Each prints its line and ends with 0.
fn start_and_end(
    machine: &Machine,
    hello: &Program,
    first: impl FnOnce(),
    over: &AtomicBool,
) -> Result<u32, String> {
    let (mut rounds, mut first) = (0, Some(first));
    while rounds == 0 || !over.load(Relaxed) {
        let hello = LaunchSpec {
            stdout: ALL,
            ..hello.launch(&Parameters::default()).map_err(says)?
        };
        let output = machine.run(hello).map_err(says)?;
        let output = output.wait_with_output().map_err(says)?;
        let (end, line) = (output.end, output.stdout.bytes);
        let right = end.how == How::Exited && end.code == 0 && line == b"Hello, Carrick NT!\r\n";
        if !right {
            return Err(format!(
                "a Windows program did something else: {end:?}, {line:?}"
            ));
        }
        rounds += 1;
        if let Some(first) = first.take() {
            first()
        }
    }
    Ok(rounds)
}
/// Until the Linux program has `ended`. If it doesn't, that's an error, with what the CPUs did.
fn watches(machine: &Machine, ended: &Receiver<()>) -> Result<(), String> {
    let limits = Limits {
        silent: AT_ALL / 4,
        at_all: AT_ALL,
    };
    let mut gets_on = GetsOn::new(limits, Instant::now(), Work::of(machine));
    while ended.recv_timeout(LOOKS) == Err(RecvTimeoutError::Timeout) {
        if let Some(stuck) = gets_on.looks(Instant::now(), Work::of(machine)) {
            return Err(format!(
                "it still ran {stuck}\n{}",
                machine.give_up(ANSWERS.time())
            ));
        }
    }
    Ok(())
}
/// What the Linux program has in Carrick's own test, for the same reasons, and something for its neighbours.
fn memory_for(case: &Case) -> u64 {
    let its = match case.name {
        "rewrite" => 160 << 20,
        "exitfork" => 256 << 20,
        _ => 128 << 20,
    };
    its + (32 << 20)
}
/// In a machine of its own, so one that breaks it takes nobody else along. The answer is how many Windows programs have started and
/// ended meanwhile.
fn does(case: &Case, hello: &Program) -> Result<u32, String> {
    // Some need a machine with one CPU. In others a program computes for ever, and there are no time slices.
    let cpus = if ON_ONE.contains(&case.name) { 1 } else { 2 };
    let machine = machine_with(cpus, memory_for(case));
    let (waiting, mut unread) = waits_for_a_reader(&machine);
    let over = AtomicBool::new(false);
    let (output, rounds) = thread::scope(|all| {
        let (tell, begun) = channel::<()>();
        let crew = all.spawn(|| start_and_end(&machine, hello, move || drop(tell), &over));
        // Nobody says anything there. It is over once the first of them has ended.
        _ = begun.recv();
        let (ended, end) = channel();
        let watcher = all.spawn({
            let machine = &machine;
            move || watches(machine, &end)
        });
        let running = machine.run(launch_case_once(case)).map_err(says);
        let output = running.and_then(|its| its.wait_with_output().map_err(says));
        drop(ended);
        over.store(true, Relaxed);
        watcher.join().expect("it only looks")?;
        let rounds = crew.join().expect("it only starts others")?;
        Ok::<_, String>((output?, rounds))
    })?;
    // The one that waited all the time goes on as if nothing had been.
    let mut rest = Vec::new();
    unread.read_to_end(&mut rest).map_err(says)?;
    let end = waiting.wait().map_err(says)?;
    if (rest.len(), end) != (UNREAD, DONE) {
        return Err(format!(
            "the one that waited wrote {} bytes more, and {end:?}",
            rest.len()
        ));
    }
    let counts = nothing_is_left(machine);
    let count = |what| counts.kernel[what as usize];
    let gaps = count(Count::UnknownCall);
    if gaps != does_without(case, HOST) {
        return Err(format!("{gaps} of its calls are unwritten"));
    }
    let linux = record_of(&case.recorded_as(), HOST).map_err(says)?;
    let did = digest(case, &output)?;
    compare_run(&linux, &linux.kernel, &did).map_err(says)?;
    Ok(rounds)
}
fn every_program(form: Form) {
    alone_within(IN_ALL, move || {
        let hello = Program::new(&HELLO_CONSOLE.read()).expect("it can start");
        let lacks: Vec<_> = unfinished(HOST, form).collect();
        let (mut wrong, mut ran, mut rounds) = (Vec::new(), 0, 0);
        for &case in slice_2(HOST).filter(|case| !lacks.contains(&case.name)) {
            match does(&Case { form, ..case }, &hello) {
                Ok(some) => rounds += some,
                Err(why) => wrong.push(format!("{}: {why}", case.name)),
            }
            ran += 1;
            carrick_bare::step();
        }
        // A test keeps this for itself unless it fails, or somebody asks.
        eprintln!("{form:?}: {ran} Linux programs, and {rounds} Windows ones around them");
        assert!(ran > 0, "there is no Linux program");
        let wrong = wrong.join("\n");
        assert!(wrong.is_empty(), "not as on Linux:\n{wrong}");
    })
}
#[test]
fn as_process_1() {
    every_program(Form::First)
}
