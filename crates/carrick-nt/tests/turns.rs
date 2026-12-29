//! One thread at a time hears that a thread or the program begins or ends. What Windows says to that is in `windows.rs` (`one_at_a_time.json`). Here is what
//! can go wrong with a turn that nobody gives on, and with a list of functions that changes in the middle.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{End, How};
use carrick_nt::{Parameters, Program};
use carrick_wire::Writer;
use common::*;

// Three threads, one after the other. As the first one begins, the function ends it. As the second one begins, the function empties the list of
// functions. That thread puts the function back, says so with an event, and waits for good. The third one begins and ends. If that takes more than
// 20 seconds, the program ends with 0x102, and otherwise with 0.
file!(
    keeps_no_turn_file,
    [
        50 "CreateEventW",
        51 "CreateThread",
        52 "ExitThread",
        53 "SetEvent",
        54 "TerminateProcess",
        55 "VirtualProtect",
        56 "WaitForSingleObject",
    ],
    "jmp 21f",
    ".balign 16",
    // `IMAGE_TLS_DIRECTORY64`, at 0x1010: no first bytes, and 16 zeros.
    ".quad 0, 0",
    ".quad 0x140001000 + (73f - 20b), 0x140001000 + (74f - 20b)",
    ".long 16, 0",
    "73: .long 0, 0",
    "74: .quad 0x140001000 + (25f - 20b), 0",
    // How many threads have begun, and the event.
    "75: .quad 0",
    "76: .quad 0",
    // Its only page can be written to from now on: `PAGE_EXECUTE_READWRITE`.
    "21: sub rsp, 56",
    "lea rcx, [rip + 20b]",
    "mov edx, 0x1000",
    "mov r8d, 0x40",
    "lea r9, [rsp + 48]",
    "call qword ptr [rip + 55f]",
    "xor ecx, ecx",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call qword ptr [rip + 50f]",
    "mov [rip + 76b], rax",
    // The first one, whose end it waits for.
    "xor r9d, r9d",
    "call 22f",
    "mov rcx, rax",
    "mov edx, 20000",
    "call qword ptr [rip + 56f]",
    // The second one, which stays.
    "mov r9d, 1",
    "call 22f",
    "mov rcx, [rip + 76b]",
    "mov edx, 20000",
    "call qword ptr [rip + 56f]",
    // The third one.
    "xor r9d, r9d",
    "call 22f",
    "mov rcx, rax",
    "mov edx, 20000",
    "call qword ptr [rip + 56f]",
    "mov edx, eax",
    "mov rcx, -1",
    "call qword ptr [rip + 54f]",
    "ud2",
    // Makes one, and tells it whether it stays.
    "22: sub rsp, 56",
    "xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 24f]",
    "mov qword ptr [rsp + 32], 0",
    "mov qword ptr [rsp + 40], 0",
    "call qword ptr [rip + 51f]",
    "add rsp, 56",
    "ret",
    // What each of them runs.
    "24: test ecx, ecx",
    "jz 26f",
    "sub rsp, 40",
    "lea rax, [rip + 25f]",
    "mov [rip + 74b], rax",
    "mov rcx, [rip + 76b]",
    "call qword ptr [rip + 53f]",
    "mov rcx, -2",
    "mov edx, -1",
    "call qword ptr [rip + 56f]",
    "ud2",
    // The function that hears.
    "25: cmp edx, 2",
    "jne 26f",
    "inc dword ptr [rip + 75b]",
    "cmp dword ptr [rip + 75b], 2",
    "ja 26f",
    "je 27f",
    "sub rsp, 40",
    "mov ecx, 7",
    "call qword ptr [rip + 52f]",
    "ud2",
    "27: mov qword ptr [rip + 74b], 0",
    "26: ret",
);
/// The ninth entry of its list says where the data's description is.
fn with_data(file: &[u8]) -> Vec<u8> {
    let mut file = file.to_vec();
    let mut entry = Writer::new(&mut file[64 + 24 + 112 + 9 * 8..]);
    entry.put(&0x1010u32).expect("it has room");
    entry.put(&40u32).expect("it has room");
    file
}
/// A thread that has begun gives its turn on, whoever had it before, and whatever has become of the list. Otherwise nobody else could begin for as long as it runs.
#[test]
fn a_thread_that_runs_has_no_turn() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(&with_data(keeps_no_turn_file())).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let End { how, code } = run(&machine, what).end;
        assert_eq!((how, code), (How::Exited, 0), "the next one never begins");
        nothing_is_left(machine);
    })
}

// Two threads, one after the other. Each ends itself with 7, and the function reads where nothing is as it hears of that. Whoever is asked about exceptions that nobody
// takes ends the program with 3. The program ends with the sum of what both waits say and of both codes.
file!(
    fails_at_an_end_file,
    [
        50 "CreateThread",
        51 "ExitThread",
        52 "GetExitCodeThread",
        53 "SetUnhandledExceptionFilter",
        54 "TerminateProcess",
        56 "WaitForSingleObject",
    ],
    "jmp 21f",
    ".balign 16",
    // `IMAGE_TLS_DIRECTORY64`, at 0x1010: no first bytes, and 16 zeros.
    ".quad 0, 0",
    ".quad 0x140001000 + (73f - 20b), 0x140001000 + (74f - 20b)",
    ".long 16, 0",
    "73: .long 0, 0",
    "74: .quad 0x140001000 + (25f - 20b), 0",
    "21: sub rsp, 56",
    "lea rcx, [rip + 23f]",
    "call qword ptr [rip + 53f]",
    "xor edi, edi",
    "mov esi, 2",
    "22: xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 24f]",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 32], 0",
    "mov qword ptr [rsp + 40], 0",
    "call qword ptr [rip + 50f]",
    "mov rbx, rax",
    "mov rcx, rax",
    "mov edx, 20000",
    "call qword ptr [rip + 56f]",
    "add edi, eax",
    "mov rcx, rbx",
    "lea rdx, [rsp + 48]",
    "call qword ptr [rip + 52f]",
    "add edi, [rsp + 48]",
    "dec esi",
    "jnz 22b",
    "mov edx, edi",
    "26: mov rcx, -1",
    "call qword ptr [rip + 54f]",
    "ud2",
    // Whoever is asked.
    "23: sub rsp, 40",
    "mov edx, 3",
    "jmp 26b",
    // What each of them runs.
    "24: sub rsp, 40",
    "mov ecx, 7",
    "call qword ptr [rip + 51f]",
    "ud2",
    // The function that hears.
    "25: cmp edx, 3",
    "jne 27f",
    "mov ecx, 0x1000",
    "mov eax, [rcx]",
    "27: ret",
);
/// The thread ends with its own code, nobody is asked about the exception, and the next one gets its turn, as on Windows (`ends_inside-frame.json`).
#[test]
fn a_function_that_fails_at_a_threads_end_stops_nobody() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(&with_data(fails_at_an_end_file())).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let End { how, code } = run(&machine, what).end;
        assert_eq!((how, code), (How::Exited, 14), "the exception went further");
        nothing_is_left(machine);
    })
}

// It makes 2,000 threads, waits for the end of each, and closes its handle. As every second one begins, the function ends it, so nobody gives that turn on. That thread's
// code is 1 and the others' is 0, and the program ends with the sum.
file!(
    many_turns_file,
    [
        51 "CreateThread",
        52 "ExitThread",
        53 "CloseHandle",
        54 "ExitProcess",
        55 "GetExitCodeThread",
        56 "WaitForSingleObject",
    ],
    "jmp 21f",
    ".balign 16",
    // `IMAGE_TLS_DIRECTORY64`, at 0x1010: no first bytes, and 16 zeros.
    ".quad 0, 0",
    ".quad 0x140001000 + (73f - 20b), 0x140001000 + (74f - 20b)",
    ".long 16, 0",
    "73: .long 0, 0",
    "74: .quad 0x140001000 + (25f - 20b), 0",
    "21: sub rsp, 56",
    "mov esi, 2000",
    "xor edi, edi",
    "22: xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 26f]",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 32], 0",
    "mov qword ptr [rsp + 40], 0",
    "call qword ptr [rip + 51f]",
    "test rax, rax",
    "jz 23f",
    "mov rbx, rax",
    "mov rcx, rax",
    "mov edx, -1",
    "call qword ptr [rip + 56f]",
    "mov rcx, rbx",
    "lea rdx, [rsp + 48]",
    "call qword ptr [rip + 55f]",
    "add edi, [rsp + 48]",
    "mov rcx, rbx",
    "call qword ptr [rip + 53f]",
    "dec esi",
    "jnz 22b",
    "23: mov ecx, edi",
    "call qword ptr [rip + 54f]",
    "ud2",
    // The function that hears. A thread's number is a multiple of four.
    "25: cmp edx, 2",
    "jne 26f",
    "test dword ptr gs:[0x48], 4",
    "jz 26f",
    "sub rsp, 40",
    "mov ecx, 1",
    "call qword ptr [rip + 52f]",
    "ud2",
    "26: xor eax, eax",
    "ret",
);
/// If each turn left something, this machine would be too small. It has 32 MiB.
#[test]
fn thousands_of_turns_leave_nothing() {
    alone(|| {
        let machine = machine_with(2, 32 << 20);
        let what = Program::new(&with_data(many_turns_file())).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let End { how, code } = run(&machine, what).end;
        assert_eq!(
            (how, code),
            (How::Exited, 1000),
            "it had no memory for the next one"
        );
        nothing_is_left(machine);
    })
}
