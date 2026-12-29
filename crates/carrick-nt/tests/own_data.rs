//! The data that each thread has of its own because the program's file says so, and the functions that hear of a thread's beginning and end. What
//! Windows says to that comes with `tls_rules.exe`. Here is what a program does to our libraries that nobody has asked Windows about.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{End, How};
use carrick_nt::{Parameters, Program};
use carrick_wire::Writer;
use common::*;

// Each thread's data is a count, which begins with 0x10, a word, and 128 KiB of zeros. The one function counts how often it's called. When a
// thread ends, it ends the thread twice more, with the count. When the program ends, it terminates that, with both counts.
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
        56 "TerminateProcess",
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
    "26: mov ecx, [rax]",
    "cmp ecx, 0x14",
    "jae 28f",
    "sub rsp, 40",
    "call qword ptr [rip + 53f]",
    "ud2",
    "28: ret",
    "27: sub rsp, 40",
    "mov edx, [rax + 4]",
    "test edx, edx",
    "jz 29f",
    "shl edx, 8",
    "or edx, [rax]",
    "29: mov rcx, -1",
    "call qword ptr [rip + 56f]",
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
/// Each of the two threads counts from 0x10. The second hears of its beginning, and three times of its end: each `ExitThread` tells it anew, as on Windows (`ends_inside-ends.json`). The last one's
/// code counts. The first one hears of the program's beginning and end.
#[test]
fn a_function_that_hears_of_an_end_can_end_it() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(&with_data(ends_twice_file())).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let end = run(&machine, what).end;
        assert_eq!(end.how, How::Exited, "{:#x}", end.code);
        assert_eq!(
            end.code, 0x1312,
            "another count, or another stack: {:#x}",
            end.code
        );
        nothing_is_left(machine);
    })
}

// The first thread ends the program with 5. The function that hears of it sets the event that a second one waits for. That one would end the
// program with 9. Then the function ends its own thread with 7. The event's handle is in the first thread's data.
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
/// The other thread has gone by then, so nobody else could end the program after this one.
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

// The first thread makes one that waits for good, and one that is suspended and never begins. Then it ends the program with 5. The function that
// hears of it waits for both, a second at most, and terminates the program with the sum of what the waits say.
file!(
    asks_about_others_file,
    [
        50 "CreateEventW",
        51 "CreateThread",
        52 "ExitProcess",
        53 "TerminateProcess",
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
    "mov rbx, rax",
    "mov rdi, gs:[0x58]",
    "mov rdi, [rdi]",
    "xor esi, esi",
    // `CREATE_SUSPENDED` is 4, and the second one gets it.
    "22: xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 24f]",
    "mov r9, rbx",
    "mov [rsp + 32], rsi",
    "mov qword ptr [rsp + 40], 0",
    "call qword ptr [rip + 51f]",
    "mov [rdi + 2 * rsi], rax",
    "add esi, 4",
    "cmp esi, 8",
    "jne 22b",
    "mov ecx, 5",
    "call qword ptr [rip + 52f]",
    "ud2",
    // The other threads.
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
    "26: sub rsp, 56",
    "mov rdi, gs:[0x58]",
    "mov rdi, [rdi]",
    "xor esi, esi",
    "xor ebx, ebx",
    "27: mov rcx, [rdi + 8 * rsi]",
    "mov edx, 1000",
    "call qword ptr [rip + 55f]",
    "add ebx, eax",
    "inc esi",
    "cmp esi, 2",
    "jne 27b",
    "mov rcx, -1",
    "mov edx, ebx",
    "call qword ptr [rip + 53f]",
    "ud2",
);
#[test]
fn all_other_threads_have_ended_before() {
    alone(|| {
        let machine = machine(2);
        let what = Program::new(&with_data(asks_about_others_file())).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let end = run(&machine, what).end;
        assert_eq!(end.how, How::Exited, "{:#x}", end.code);
        assert_eq!(end.code, 0, "a wait for another thread took too long");
        nothing_is_left(machine);
    })
}

// The function that hears of the end with 6 asks for a thread, and terminates the program with the error. With 0x99 it says that there is one.
file!(
    makes_one_at_the_end_file,
    [
        51 "CreateThread",
        52 "ExitProcess",
        53 "TerminateProcess",
        55 "GetLastError",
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
    "mov ecx, 6",
    "call qword ptr [rip + 52f]",
    "ud2",
    // The function that hears, which is also what a new thread would run.
    "25: test edx, edx",
    "jz 26f",
    "ret",
    "26: sub rsp, 56",
    "xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 25b]",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 32], 0",
    "mov qword ptr [rsp + 40], 0",
    "call qword ptr [rip + 51f]",
    "mov edx, 0x99",
    "test rax, rax",
    "jnz 27f",
    "call qword ptr [rip + 55f]",
    "mov edx, eax",
    "27: mov rcx, -1",
    "call qword ptr [rip + 53f]",
    "ud2",
);
/// `ERROR_ACCESS_DENIED`.
#[test]
fn a_function_gets_no_thread_at_the_end() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(&with_data(makes_one_at_the_end_file())).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let end = run(&machine, what).end;
        assert_eq!((end.how, end.code), (How::Exited, 5));
        nothing_is_left(machine);
    })
}

// Six threads wait for one event. The first thread sets it, and all seven end the program, each with a code of its own: 0x10 to 0x16.
file!(
    all_end_it_file,
    [
        50 "CreateEventW",
        51 "CreateThread",
        52 "ExitProcess",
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
    "mov rbx, rax",
    "mov esi, 0x10",
    "22: xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 24f]",
    // An event's handle is a multiple of four and small, so the code has room above it.
    "mov r9, rsi",
    "shl r9, 32",
    "or r9, rbx",
    "mov qword ptr [rsp + 32], 0",
    "mov qword ptr [rsp + 40], 0",
    "call qword ptr [rip + 51f]",
    "inc esi",
    "cmp esi, 0x16",
    "jne 22b",
    "mov rcx, rbx",
    "call qword ptr [rip + 54f]",
    "mov ecx, 0x16",
    "call qword ptr [rip + 52f]",
    "ud2",
    // The other threads.
    "24: sub rsp, 40",
    "mov rbx, rcx",
    "mov ecx, ebx",
    "mov edx, -1",
    "call qword ptr [rip + 55f]",
    "mov rcx, rbx",
    "shr rcx, 32",
    "call qword ptr [rip + 52f]",
    "ud2",
    // The function that hears.
    "25: ret",
);
/// Whoever is first, nobody waits for good. `alone.rs` says whose code counts.
#[test]
fn all_threads_end_the_program_at_once() {
    alone(|| {
        let machine = machine(2);
        let what = Program::new(&with_data(all_end_it_file())).expect("it can start");
        for _ in 0..50 {
            let one = what.launch(&Parameters::default()).expect("it can start");
            let end = run(&machine, one).end;
            assert_eq!(end.how, How::Exited, "{:#x}", end.code);
            assert!((0x10..=0x16).contains(&end.code), "{:#x}", end.code);
        }
        nothing_is_left(machine);
    })
}

// It ends with 0, and the function that hears of it does what the word at 75 says.
file!(
    breaks_at_the_end_file,
    [
        50 "ExitProcess",
        51 "GetProcessHeap",
        52 "HeapAlloc",
        53 "HeapFree",
        54 "RaiseFailFastException",
    ],
    "jmp 21f",
    ".balign 16",
    // `IMAGE_TLS_DIRECTORY64`, at 0x1010: no first bytes, and 16 zeros.
    ".quad 0, 0",
    ".quad 0x140001000 + (73f - 20b), 0x140001000 + (74f - 20b)",
    ".long 16, 0",
    "73: .long 0, 0",
    "74: .quad 0x140001000 + (25f - 20b), 0",
    // At 0x1050.
    "75: .long 0, 0",
    "21: sub rsp, 56",
    "xor ecx, ecx",
    "call qword ptr [rip + 50f]",
    "ud2",
    "25: test edx, edx",
    "jz 26f",
    "ret",
    "26: sub rsp, 56",
    "mov eax, [rip + 75b]",
    "cmp eax, 1",
    "je 31f",
    "cmp eax, 2",
    "je 32f",
    "cmp eax, 3",
    "je 33f",
    // 0: it reads where nothing is. The 0 is the address of its caller for whoever looks for frames, and there is no way up from there.
    "mov qword ptr [rsp], 0",
    "mov eax, [0x1000]",
    "ud2",
    // `FAST_FAIL_FATAL_APP_EXIT` is 7.
    "31: mov ecx, 7",
    "int 0x29",
    "ud2",
    // A block that is given back twice.
    "32: call qword ptr [rip + 51f]",
    "mov rbx, rax",
    "mov rcx, rax",
    "xor edx, edx",
    "mov r8d, 64",
    "call qword ptr [rip + 52f]",
    "mov rsi, rax",
    "call 34f",
    "call 34f",
    // Then it reads where nothing is: that doesn't count.
    "mov qword ptr [rsp], 0",
    "mov eax, [0x1000]",
    "ud2",
    "33: xor ecx, ecx",
    "xor edx, edx",
    "xor r8d, r8d",
    "call qword ptr [rip + 54f]",
    "ud2",
    "34: sub rsp, 40",
    "mov rcx, rbx",
    "xor edx, edx",
    "mov r8, rsi",
    "call qword ptr [rip + 53f]",
    "add rsp, 40",
    "ret",
);
/// Whoever has started a program and gets a 0 takes that for a good end. So the two ways to say that a program is broken count also in the middle
/// of `ExitProcess(0)`. An ordinary mistake doesn't, and neither does a block that is given back twice, as on Windows (`end_breaks-heap.json`).
#[test]
fn a_program_that_breaks_on_its_way_out_says_so() {
    alone(|| {
        let machine = machine(1);
        let word = 0x200 + 0x50;
        let all = [
            ("a bad read", How::Exited, 0),
            ("__fastfail", How::Faulted, 0xc000_0409),
            ("a damaged heap", How::Exited, 0),
            ("RaiseFailFastException", How::Faulted, 0xc000_0602),
        ];
        let says = (0u32..).zip(all).map(|(does, (name, ..))| {
            let mut file = with_data(breaks_at_the_end_file());
            let mut to = Writer::new(&mut file[word..]);
            to.put(&does).expect("it has room");
            let what = Program::new(&file).expect("it can start");
            let what = what.launch(&Parameters::default()).expect("it can start");
            let End { how, code } = run(&machine, what).end;
            (name, how, code)
        });
        let says: Vec<_> = says.collect();
        assert_eq!(says, all, "whoever has started it hears of a good end");
        nothing_is_left(machine);
    })
}

// Its data keeps the stack of its beginning. It ends the program with 5, and the function that hears of it jumps out from there, with that stack. Then it reads
// where nothing is. Its filter says that the program is broken.
file!(
    jumps_past_the_end_file,
    [
        50 "ExitProcess",
        51 "SetUnhandledExceptionFilter",
    ],
    "jmp 21f",
    ".balign 16",
    // `IMAGE_TLS_DIRECTORY64`, at 0x1010: no first bytes, and 16 zeros.
    ".quad 0, 0",
    ".quad 0x140001000 + (73f - 20b), 0x140001000 + (74f - 20b)",
    ".long 16, 0",
    "73: .long 0, 0",
    "74: .quad 0x140001000 + (25f - 20b), 0",
    "21: mov rax, gs:[0x58]",
    "mov rax, [rax]",
    "mov [rax], rsp",
    "sub rsp, 40",
    "lea rcx, [rip + 24f]",
    "call qword ptr [rip + 51f]",
    "mov ecx, 5",
    "call qword ptr [rip + 50f]",
    "ud2",
    // The filter. `FAST_FAIL_FATAL_APP_EXIT` is 7.
    "24: mov ecx, 7",
    "int 0x29",
    "ud2",
    "25: test edx, edx",
    "jz 26f",
    "ret",
    "26: mov rax, gs:[0x58]",
    "mov rax, [rax]",
    "mov rsp, [rax]",
    "mov eax, [0x1000]",
    "ud2",
);
/// `docs/windows.md` says so: the program has left the function by itself and goes on, so its exceptions are ordinary ones again. If its filter weren't asked,
/// it would end with the 5.
#[test]
fn a_program_that_jumps_past_its_end_still_has_its_filter() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(&with_data(jumps_past_the_end_file())).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let End { how, code } = run(&machine, what).end;
        assert_eq!(
            (how, code),
            (How::Faulted, 0xc000_0409),
            "nobody has asked it"
        );
        nothing_is_left(machine);
    })
}

// Slots with a function (`FlsAlloc`) in a program whose file has data for each thread and no function: its list is there and empty. The slot's function hears 0x77 as the program ends, and
// ends it with that. If nobody hears, the program ends with 5.
file!(
    slots_and_an_empty_list_file,
    [
        50 "FlsAlloc",
        51 "FlsSetValue",
        52 "ExitProcess",
        53 "TerminateProcess",
    ],
    "jmp 21f",
    ".balign 16",
    // `IMAGE_TLS_DIRECTORY64`, at 0x1010: no first bytes, and 16 zeros.
    ".quad 0, 0",
    ".quad 0x140001000 + (73f - 20b), 0x140001000 + (74f - 20b)",
    ".long 16, 0",
    "73: .long 0, 0",
    "74: .quad 0",
    "21: sub rsp, 40",
    "lea rcx, [rip + 24f]",
    "call qword ptr [rip + 50f]",
    "mov ecx, eax",
    "mov edx, 0x77",
    "call qword ptr [rip + 51f]",
    "mov ecx, 5",
    "call qword ptr [rip + 52f]",
    "ud2",
    // The slot's function.
    "24: sub rsp, 40",
    "mov edx, ecx",
    "mov rcx, -1",
    "call qword ptr [rip + 53f]",
    "ud2",
);
#[test]
fn a_slot_hears_of_the_end_also_beside_an_empty_list() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(&with_data(slots_and_an_empty_list_file())).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let end = run(&machine, what).end;
        assert_eq!((end.how, end.code), (How::Exited, 0x77), "nobody hears");
        nothing_is_left(machine);
    })
}

// Two threads, one after the other. Each looks what its slot says, sets it to 1 and ends. The slot's function adds up what it hears. After it, a function in the program's list sets the slot
// to 0x10. Nobody hears of that: not the next thread, and not whoever gives the slot back. The program ends with the sum, and 0x100 for each value that a thread has found at its beginning.
file!(
    sets_it_late_file,
    [
        50 "FlsAlloc",
        51 "FlsSetValue",
        52 "ExitProcess",
        53 "FlsGetValue",
        54 "CreateThread",
        55 "WaitForSingleObject",
        56 "FlsFree",
    ],
    "jmp 21f",
    ".balign 16",
    // `IMAGE_TLS_DIRECTORY64`, at 0x1010: no first bytes, and 16 zeros.
    ".quad 0, 0",
    ".quad 0x140001000 + (73f - 20b), 0x140001000 + (74f - 20b)",
    ".long 16, 0",
    "73: .long 0, 0",
    "74: .quad 0x140001000 + (25f - 20b), 0",
    // The first thread's data has the sum and the slot, and `rdi` is where they are. The other threads get the address.
    "21: sub rsp, 56",
    "lea rcx, [rip + 26f]",
    "call qword ptr [rip + 50f]",
    "mov rdi, gs:[0x58]",
    "mov rdi, [rdi]",
    "mov [rdi + 4], eax",
    "mov esi, 2",
    "22: xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 24f]",
    "mov r9, rdi",
    "mov qword ptr [rsp + 32], 0",
    "mov qword ptr [rsp + 40], 0",
    "call qword ptr [rip + 54f]",
    "mov rcx, rax",
    "mov edx, -1",
    "call qword ptr [rip + 55f]",
    "dec esi",
    "jnz 22b",
    "mov ecx, [rdi + 4]",
    "call qword ptr [rip + 56f]",
    "mov ecx, [rdi]",
    "call qword ptr [rip + 52f]",
    "ud2",
    // A thread. Its own data says where the first one's is.
    "24: push rbx",
    "sub rsp, 32",
    "mov rbx, rcx",
    "mov rax, gs:[0x58]",
    "mov rax, [rax]",
    "mov [rax + 8], rcx",
    "mov ecx, [rbx + 4]",
    "call qword ptr [rip + 53f]",
    "shl eax, 8",
    "add [rbx], eax",
    "mov ecx, [rbx + 4]",
    "mov edx, 1",
    "call qword ptr [rip + 51f]",
    "add rsp, 32",
    "pop rbx",
    "ret",
    // The program's list hears, and a thread's end is 3.
    "25: cmp edx, 3",
    "jne 27f",
    "mov rax, gs:[0x58]",
    "mov rax, [rax]",
    "mov rcx, [rax + 8]",
    "mov ecx, [rcx + 4]",
    "mov edx, 0x10",
    "sub rsp, 40",
    "call qword ptr [rip + 51f]",
    "add rsp, 40",
    "27: ret",
    // The slot's function hears a value, on a thread or on the first one.
    "26: mov rax, gs:[0x58]",
    "mov rax, [rax]",
    "mov rdx, [rax + 8]",
    "test rdx, rdx",
    "cmovz rdx, rax",
    "add [rdx], ecx",
    "ret",
);
#[test]
fn nobody_finds_what_is_set_after_a_threads_end() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(&with_data(sets_it_late_file())).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let end = run(&machine, what).end;
        assert_eq!(end.how, How::Exited, "{:#x}", end.code);
        assert_eq!(end.code, 2, "each thread tells 1: {:#x}", end.code);
        nothing_is_left(machine);
    })
}

// The slot's function hears 0x66 as its thread ends, and leaves with a jump to where the thread was before. The slot says 0 there. The program ends with what the slot says in the function, and in the lowest byte what it says after the jump.
file!(
    leaves_its_function_file,
    [
        50 "FlsAlloc",
        51 "FlsSetValue",
        52 "ExitProcess",
        53 "FlsGetValue",
        54 "ExitThread",
    ],
    "sub rsp, 40",
    "lea rcx, [rip + 24f]",
    "call qword ptr [rip + 50f]",
    "mov [rsp + 32], eax",
    "mov ecx, eax",
    "mov edx, 0x66",
    "call qword ptr [rip + 51f]",
    // `NT_TIB` has a word that programs may use (`ArbitraryUserPointer`).
    "mov gs:[0x28], rsp",
    "mov ecx, 9",
    "call qword ptr [rip + 54f]",
    "ud2",
    // The slot's function. In it, the slot says the value.
    "24: sub rsp, 40",
    "mov rax, gs:[0x28]",
    "mov ecx, [rax + 32]",
    "call qword ptr [rip + 53f]",
    "mov esi, eax",
    "mov rsp, gs:[0x28]",
    "mov ecx, [rsp + 32]",
    "call qword ptr [rip + 53f]",
    "shl esi, 8",
    "lea ecx, [rsi + rax]",
    "call qword ptr [rip + 52f]",
    "ud2",
);
#[test]
fn a_slot_says_nothing_once_its_function_is_left() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(leaves_its_function_file()).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let end = run(&machine, what).end;
        assert_eq!(end.how, How::Exited, "{:#x}", end.code);
        assert_eq!(
            end.code, 0x6600,
            "0x66 in the function, 0 above it: {:#x}",
            end.code
        );
        nothing_is_left(machine);
    })
}

// The same with an exception's way out: `RtlUnwindEx` leaves the function and all frames above it. Where the program goes on, it asks its slot, goes four pages down its stack, which is far below the function, and asks again.
// It ends with what the slot says in the function, there, and further down.
file!(
    unwinds_out_of_its_function_file,
    [
        50 "FlsAlloc",
        51 "FlsSetValue",
        52 "ExitProcess",
        53 "FlsGetValue",
        54 "ExitThread",
        55 "RtlUnwindEx",
    ],
    "jmp 21f",
    ".balign 16",
    // Two `RUNTIME_FUNCTION`s, at 0x1010, and what each does to its stack: 40 bytes, and 161 times 8.
    ".long 0x1000 + (21f - 20b), 0x1000 + (22f - 20b), 0x1000 + (71f - 20b)",
    ".long 0x1000 + (24f - 20b), 0x1000 + (26f - 20b), 0x1000 + (72f - 20b)",
    "71: .byte 1, 4, 1, 0, 4, 0x42, 0, 0",
    "72: .byte 1, 7, 2, 0, 7, 0x01, 161, 0",
    "21: sub rsp, 40",
    "lea rcx, [rip + 24f]",
    "call qword ptr [rip + 50f]",
    "mov [rsp + 32], eax",
    "mov ecx, eax",
    "mov edx, 0x66",
    "call qword ptr [rip + 51f]",
    // `NT_TIB` has a word that programs may use (`ArbitraryUserPointer`).
    "mov gs:[0x28], rsp",
    "mov ecx, 9",
    "call qword ptr [rip + 54f]",
    "ud2",
    // Here it goes on.
    "25: mov ecx, [rsp + 32]",
    "call qword ptr [rip + 53f]",
    "shl eax, 8",
    "or [rsp + 36], eax",
    "mov ecx, [rsp + 32]",
    "sub rsp, 0x1000",
    "mov [rsp], ecx",
    "sub rsp, 0x1000",
    "mov [rsp], ecx",
    "sub rsp, 0x1000",
    "mov [rsp], ecx",
    "sub rsp, 0x1000",
    "mov [rsp], ecx",
    "call qword ptr [rip + 53f]",
    "mov ecx, [rsp + 0x4024]",
    "or ecx, eax",
    "call qword ptr [rip + 52f]",
    "ud2",
    "22:",
    // The slot's function.
    "24: sub rsp, 1288",
    "mov rax, gs:[0x28]",
    "mov ecx, [rax + 32]",
    "call qword ptr [rip + 53f]",
    "shl eax, 16",
    "mov rcx, gs:[0x28]",
    "mov [rcx + 36], eax",
    "lea rdx, [rip + 25b]",
    "xor r8d, r8d",
    "xor r9d, r9d",
    // The place for the registers, and no history.
    "lea rax, [rsp + 48]",
    "mov [rsp + 32], rax",
    "mov qword ptr [rsp + 40], 0",
    "call qword ptr [rip + 55f]",
    "ud2",
    "26:",
);
/// The fourth entry of its list says where its functions are described.
fn with_functions(file: &[u8]) -> Vec<u8> {
    let mut file = file.to_vec();
    let mut entry = Writer::new(&mut file[64 + 24 + 112 + 3 * 8..]);
    entry.put(&0x1010u32).expect("it has room");
    entry.put(&24u32).expect("it has room");
    file
}
#[test]
fn a_slot_says_nothing_further_down_either() {
    alone(|| {
        let machine = machine(1);
        let what = with_functions(unwinds_out_of_its_function_file());
        let what = Program::new(&what).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let end = run(&machine, what).end;
        assert_eq!(end.how, How::Exited, "{:#x}", end.code);
        assert_eq!(
            end.code, 0x66_0000,
            "0x66 in the function, 0 above it, 0 further down: {:#x}",
            end.code
        );
        nothing_is_left(machine);
    })
}
