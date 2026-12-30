//! The heap of a process. What Windows says to its functions comes with `heap_rules.exe`. Here is what a program can do to it that nobody has
//! asked Windows about, and what it costs.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::How;
use carrick_arch::PAGE;
use carrick_nt::{Folder, Parameters, Program};
use carrick_wire::Count;
use common::*;
use ours::*;

/// `STATUS_HEAP_CORRUPTION` and `STATUS_ACCESS_VIOLATION`, in "NTSTATUS Values".
const CORRUPTION: u32 = 0xc000_0374;
const VIOLATION: u32 = 0xc000_0005;

/// A program that gets a block of so many bytes (`r8`), does something with it (`rbx`), and ends with 1.
macro_rules! with_a_block {
    ($name:ident, $len:literal, $($line:literal),+ $(,)?) => {
        file!(
            $name,
            [50 "GetProcessHeap", 51 "HeapAlloc", 52 "HeapFree", 53 "ExitProcess"],
            "sub rsp, 40",
            "call qword ptr [rip + 50f]",
            "mov rsi, rax",
            "mov rcx, rax",
            "xor edx, edx",
            $len,
            "call qword ptr [rip + 51f]",
            "mov rbx, rax",
            $($line,)+
            "mov ecx, 1",
            "call qword ptr [rip + 53f]",
            "ud2",
            // Gives back what lies at `rbx`.
            "9: sub rsp, 40",
            "mov rcx, rsi",
            "xor edx, edx",
            "mov r8, rbx",
            "call qword ptr [rip + 52f]",
            "add rsp, 40",
            "ret",
        );
    };
}
with_a_block!(once, "mov r8d, 100", "call 9f");
with_a_block!(twice, "mov r8d, 100", "call 9f", "call 9f");
with_a_block!(from_the_middle, "mov r8d, 100", "add rbx, 16", "call 9f");
with_a_block!(
    over_the_head,
    "mov r8d, 100",
    "inc byte ptr [rbx - 16]",
    "call 9f"
);
with_a_block!(nowhere, "mov r8d, 100", "mov ebx, 0x1230", "call 9f");
with_a_block!(a_long_one_once, "mov r8d, 0x100000", "call 9f");
with_a_block!(a_long_one_twice, "mov r8d, 0x100000", "call 9f", "call 9f");
with_a_block!(
    over_a_long_ones_head,
    "mov r8d, 0x100000",
    "inc byte ptr [rbx - 16]",
    "call 9f"
);

/// A program that gives back what it doesn't have ends there, and nobody asks its handlers.
#[test]
fn a_broken_heap_ends_the_program() {
    alone(|| {
        let machine = machine(1);
        for (file, how, code, what) in [
            (once(), How::Exited, 1, "a block"),
            (twice(), How::Faulted, CORRUPTION, "the same block twice"),
            (
                from_the_middle(),
                How::Faulted,
                CORRUPTION,
                "from its middle",
            ),
            (over_the_head(), How::Faulted, CORRUPTION, "another length"),
            (nowhere(), How::Faulted, CORRUPTION, "no block's address"),
            (a_long_one_once(), How::Exited, 1, "a long block"),
            (a_long_one_twice(), How::Faulted, VIOLATION, "it has gone"),
            (
                over_a_long_ones_head(),
                How::Faulted,
                CORRUPTION,
                "a long one",
            ),
        ] {
            let what_starts = Program::new(file).expect("it can start");
            let what_starts = what_starts.launch(&Parameters::default());
            let end = run(&machine, what_starts.expect("it can start")).end;
            assert_eq!((end.how, end.code), (how, code), "{what}");
        }
        nothing_is_left(machine);
    })
}
/// The region is there in each program, whether it wants a heap or not. The kernel does as much for 64 GiB of addresses as for one page.
#[test]
fn a_long_region_costs_what_a_short_one_costs() {
    alone(|| {
        // Below 4 GiB there isn't so much in one piece: the page with the time lies there.
        const FAR: u64 = 1 << 32;
        let [short, long] = [1, (64 << 30) / PAGE].map(|many| {
            let machine = machine(1);
            let its = (pages(FAR, many), &[][..]);
            let hears = ends_with_its_code();
            let what = program_at(ends(), hears, FAR, THREAD, its, &Folder::default());
            let end = run(&machine, what).end;
            assert_eq!(end, DONE);
            nothing_is_left(machine).kernel
        });
        // The clock may cut one of them, and not the other.
        let by_itself = [Count::Alarm, Count::SliceEnd].map(|its| its as usize);
        for (nth, (short, long)) in short.iter().zip(long).enumerate() {
            assert!(
                *short == long || by_itself.contains(&nth),
                "count {nth}: {short} for a page, {long} for 64 GiB"
            )
        }
    })
}
code!(
    ends,
    "mov edx, 77",
    "mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
);
