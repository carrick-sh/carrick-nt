//! How a thread ends all others of its program, as the kernel has it. What `ExitProcess` makes of that, `own_data.rs` says.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick_wire::bytes_of;
use common::*;
use ours::*;

// The first thread makes another one, whose handle is 16, and asks where that one is until it's in the middle of its wait for itself. That
// never ends. If the second word here isn't 0, it stops the other one there. Then it wants to be alone, and looks at the other one without waiting.
// It ends with 77 if that one has ended, and with 78 if not.
code!(
    ends_one_that_waits,
    "mov rbx, rcx",
    "lea r10, [rip + 5f]",
    "xor edx, edx",
    "xor r8d, r8d",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    "2: mov dword ptr [rbx + 0x130], 0x100001",
    "mov r10d, 16",
    "lea rdx, [rbx + 0x100]",
    "mov eax, 31",
    "syscall",
    "lea rax, [rip + 6f]",
    "cmp rax, [rbx + 0x1f8]",
    "jne 2b",
    "cmp qword ptr [rbx + 8], 0",
    "je 3f",
    "mov r10d, 16",
    "mov eax, 29",
    "syscall",
    // It answers once more, so it stands still by now.
    "mov r10d, 16",
    "lea rdx, [rbx + 0x100]",
    "mov eax, 31",
    "syscall",
    "3: xor r10d, r10d",
    "xor edx, edx",
    "xor r8d, r8d",
    "mov eax, 47",
    "syscall",
    "mov r10d, 16",
    "xor edx, edx",
    "mov eax, 14",
    "syscall",
    "mov edx, 77",
    "test eax, eax",
    "jz 4f",
    "mov edx, 78",
    "4: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
    // The other one. -2 is the thread itself.
    "5: mov r10, -2",
    "mov edx, -1",
    "mov eax, 14",
    "syscall",
    "6: ud2",
);
fn ends_with_the_others(is_stopped: u64) {
    alone(move || {
        let machine = machine(2);
        let data: Vec<_> = [0, is_stopped].iter().flat_map(bytes_of).copied().collect();
        let output = run(
            &machine,
            program(ends_one_that_waits(), DATA, THREAD, &data),
        );
        assert_eq!(output.end, DONE, "it's still there");
        nothing_is_left(machine);
    })
}
#[test]
fn a_thread_in_a_wait_ends_with_the_others() {
    ends_with_the_others(0)
}
#[test]
fn a_suspended_thread_ends_with_the_others() {
    ends_with_the_others(1)
}

// The first thread makes a second one, and waits until that one is in the kernel, where it stays until somebody ends it. Then the first one wants
// to be alone, and ends the program with 77. The second one asks with 9, and with the second word here: that says what it does then. If it comes
// back, the program ends with 79.
#[cfg(carrick_planted)]
code!(
    two_at_once,
    "mov rbx, rcx",
    "lea r10, [rip + 5f]",
    "mov rdx, rbx",
    "xor r8d, r8d",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    "2: cmp qword ptr [rbx], 0",
    "jne 3f",
    "mov r10d, 1",
    "mov eax, 15",
    "syscall",
    "jmp 2b",
    "3: xor r10d, r10d",
    "xor edx, edx",
    "xor r8d, r8d",
    "mov eax, 47",
    "syscall",
    "mov edx, 77",
    "4: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
    "5: mov r10d, 9",
    "mov rdx, rcx",
    "mov r8, [rcx + 8]",
    "mov eax, 47",
    "syscall",
    "mov edx, 79",
    "jmp 4b",
);
/// No luck is in it: the first one waits for the second, and that one does what it does only once it has heard that it has to go.
#[cfg(carrick_planted)]
fn how_two_end(what: u64) -> carrick::End {
    let machine = machine(2);
    let data: Vec<_> = [0, what].iter().flat_map(bytes_of).copied().collect();
    let output = run(&machine, program(two_at_once(), DATA, THREAD, &data));
    nothing_is_left(machine);
    output.end
}
#[cfg(carrick_planted)]
#[test]
fn the_first_one_to_end_the_program_does_it() {
    alone(|| {
        let end = how_two_end(carrick_guest_nt::late::SECOND);
        assert_eq!(end, DONE, "the second one's code");
        // Somebody ends the whole process while a thread waits to be alone. That end counts, and the thread never comes back. It stands in this
        // test, because the planted build runs only those that a mistake names.
        let end = how_two_end(carrick_guest_nt::late::ENDS);
        assert_eq!((end.how, end.code), (carrick::How::Exited, 9))
    })
}
