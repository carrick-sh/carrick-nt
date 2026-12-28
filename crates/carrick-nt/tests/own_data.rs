//! The data that each thread has of its own because the program's file says so, and the functions that hear of a thread's beginning and end. What
//! Windows says to that comes with `tls_rules.exe`. Here is what a program does to our libraries that nobody has asked Windows about.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::How;
use carrick_nt::{Parameters, Program};
use carrick_wire::Writer;
use common::*;

// Each thread's data is a count, which begins with 0x10, a word, and 128 KiB of zeros. The one function counts how often it's called. When a
// thread ends, it ends the thread once more, with the count. When the program ends, it ends that once more, with both counts.
//
// A second thread looks whether its stack is as long as the file says, with the data above it. If not, the program ends with 1, 2 or 3. It has
// another stack for all that its block says when it ends.
file!(
    ends_twice_file,
    [
        50 "CreateThread",
        51 "WaitForSingleObject",
        52 "GetExitCodeThread",
        53 "ExitThread",
        54 "ExitProcess",
        55 "GetCurrentThreadStackLimits",
    ],
    "jmp 21f",
    ".balign 16",
    // `IMAGE_TLS_DIRECTORY64`, at 0x1010.
    ".quad 0x140001000 + (71f - 20b), 0x140001000 + (72f - 20b)",
    ".quad 0x140001000 + (73f - 20b), 0x140001000 + (74f - 20b)",
    ".long 0x20000, 0",
    "71: .long 0x10, 0",
    "72:",
    // The file says another number for the data than it gets.
    "73: .long 5, 0",
    "74: .quad 0x140001000 + (25f - 20b), 0",
    "21: sub rsp, 56",
    "xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 24f]",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 32], 0",
    "mov qword ptr [rsp + 40], 0",
    "call qword ptr [rip + 50f]",
    "mov rbx, rax",
    "mov rcx, rax",
    "mov edx, -1",
    "call qword ptr [rip + 51f]",
    "mov rcx, rbx",
    "lea rdx, [rsp + 48]",
    "call qword ptr [rip + 52f]",
    "mov rax, gs:[0x58]",
    "mov ecx, [rip + 73b]",
    "mov rax, [rax + 8 * rcx]",
    "mov ecx, [rsp + 48]",
    "mov [rax + 4], ecx",
    "mov ecx, 1",
    "call qword ptr [rip + 54f]",
    "ud2",
    // The second thread.
    "24: sub rsp, 56",
    "lea rcx, [rsp + 32]",
    "lea rdx, [rsp + 40]",
    "call qword ptr [rip + 55f]",
    "mov rdx, [rsp + 40]",
    "mov ecx, 2",
    "mov rax, gs:[0x58]",
    "cmp [rax], rdx",
    "jne 23f",
    "mov ecx, 3",
    "cmp rsp, rdx",
    "jae 23f",
    "sub rdx, [rsp + 32]",
    "cmp rdx, 0x100000",
    "jne 23f",
    // A program that changes stacks by itself writes there.
    "mov qword ptr gs:[8], 0",
    "add rsp, 56",
    "ret",
    "23: call qword ptr [rip + 54f]",
    "ud2",
    // The function that hears.
    "25: mov rax, gs:[0x58]",
    "mov rax, [rax]",
    "inc dword ptr [rax]",
    "cmp edx, 3",
    "je 26f",
    "test edx, edx",
    "je 27f",
    "ret",
    "26: sub rsp, 40",
    "mov ecx, [rax]",
    "call qword ptr [rip + 53f]",
    "ud2",
    "27: sub rsp, 40",
    "mov ecx, [rax + 4]",
    "test ecx, ecx",
    "jz 28f",
    "shl ecx, 8",
    "or ecx, [rax]",
    "28: call qword ptr [rip + 54f]",
    "ud2",
);
/// The ninth entry of its list says where the data's description is.
fn with_data(file: &[u8]) -> Vec<u8> {
    let mut file = file.to_vec();
    let mut entry = Writer::new(&mut file[64 + 24 + 112 + 9 * 8..]);
    entry.put(&0x1010u32).expect("it has room");
    entry.put(&40u32).expect("it has room");
    file
}
/// Each of the two threads counts from 0x10, and hears twice.
#[test]
fn a_function_that_hears_of_an_end_can_end_it() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(&with_data(ends_twice_file())).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let end = run(&machine, what).end;
        assert_eq!(end.how, How::Exited, "{:#x}", end.code);
        assert_eq!(
            end.code, 0x1212,
            "another count, or another stack: {:#x}",
            end.code
        );
        nothing_is_left(machine);
    })
}

// The first thread ends the program with 5. The function that hears of it lets a second one go, which ends the program with 9, and then it ends
// its own thread with 7. The event's handle is in the first thread's data.
file!(
    leaves_in_the_middle_file,
    [
        50 "CreateEventW",
        51 "CreateThread",
        52 "ExitProcess",
        53 "ExitThread",
        54 "SetEvent",
        55 "WaitForSingleObject",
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
    "xor ecx, ecx",
    "mov edx, 1",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call qword ptr [rip + 50f]",
    "mov rcx, gs:[0x58]",
    "mov rcx, [rcx]",
    "mov [rcx], rax",
    "mov r9, rax",
    "xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 24f]",
    "mov qword ptr [rsp + 32], 0",
    "mov qword ptr [rsp + 40], 0",
    "call qword ptr [rip + 51f]",
    "mov ecx, 5",
    "call qword ptr [rip + 52f]",
    "ud2",
    // The second thread.
    "24: sub rsp, 40",
    "mov edx, -1",
    "call qword ptr [rip + 55f]",
    "mov ecx, 9",
    "call qword ptr [rip + 52f]",
    "ud2",
    // The function that hears.
    "25: test edx, edx",
    "jz 26f",
    "ret",
    "26: sub rsp, 40",
    "mov rcx, gs:[0x58]",
    "mov rcx, [rcx]",
    "mov rcx, [rcx]",
    "call qword ptr [rip + 54f]",
    "mov ecx, 7",
    "call qword ptr [rip + 53f]",
    "ud2",
);
/// Another thread ends the program meanwhile, or does so later. Both have to wait for the first one, so that one has to end it.
#[test]
fn whoever_ends_the_program_does_it() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(&with_data(leaves_in_the_middle_file())).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let end = run(&machine, what).end;
        assert_eq!((end.how, end.code), (How::Exited, 5));
        nothing_is_left(machine);
    })
}
