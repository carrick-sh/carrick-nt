//! What our own libraries do that no recording can show.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::How;
use carrick_nt::{Parameters, Program};
use common::*;

// For each length from 0 to 33 it asks 64 times for random bytes, and collects all bits that ever came, in 48 bytes. So a byte that is asked
// for isn't 0 in the end, but once in 2^512. It ends with 0. Otherwise the lowest byte is the length, and there is 0x100 if one byte is
// missing, 0x200 if there is one too many, and 0x300 if a call says no.
file!(
    random_lengths_file,
    [
        50 "LoadLibraryW",
        51 "GetProcAddress",
        52 "ExitProcess",
    ],
    "sub rsp, 0xc8",
    "lea rcx, [rip + 28f]",
    "call qword ptr [rip + 50f]",
    "mov rcx, rax",
    "lea rdx, [rip + 29f]",
    "call qword ptr [rip + 51f]",
    "mov r14, rax",
    "xor r12d, r12d",
    "pxor xmm0, xmm0",
    // The next length. What came is at 0x60, and all that ever came is at 0x90.
    "21: pxor xmm0, xmm0",
    "movdqu [rsp + 0x90], xmm0",
    "movdqu [rsp + 0xa0], xmm0",
    "movdqu [rsp + 0xb0], xmm0",
    "mov r13d, 64",
    "22: pxor xmm0, xmm0",
    "movdqu [rsp + 0x60], xmm0",
    "movdqu [rsp + 0x70], xmm0",
    "movdqu [rsp + 0x80], xmm0",
    "lea rcx, [rsp + 0x60]",
    "mov rdx, r12",
    "call r14",
    "mov ebx, 0x300",
    "cmp eax, 1",
    "jne 25f",
    "xor eax, eax",
    "23: mov rcx, [rsp + rax + 0x60]",
    "or [rsp + rax + 0x90], rcx",
    "add eax, 8",
    "cmp eax, 48",
    "jne 23b",
    "dec r13d",
    "jnz 22b",
    "xor eax, eax",
    "24: movzx ecx, byte ptr [rsp + rax + 0x90]",
    "mov ebx, 0x200",
    "cmp rax, r12",
    "jae 26f",
    "mov ebx, 0x100",
    "test ecx, ecx",
    "jz 25f",
    "jmp 27f",
    "26: test ecx, ecx",
    "jnz 25f",
    "27: inc eax",
    "cmp eax, 48",
    "jne 24b",
    "inc r12d",
    "cmp r12d, 34",
    "jne 21b",
    "xor ebx, ebx",
    "xor r12d, r12d",
    "25: lea ecx, [rbx + r12]",
    "call qword ptr [rip + 52f]",
    "ud2",
    ".balign 2",
    "28: .word 'b', 'c', 'r', 'y', 'p', 't', 'p', 'r', 'i', 'm', 'i', 't', 'i', 'v', 'e', 's', 0",
    "29: .asciz \"ProcessPrng\"",
);
/// Our kernel gives 16 at a time, and a program asks for as many as it likes.
#[test]
fn as_many_random_bytes_as_a_program_wants() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(random_lengths_file()).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let end = run(&machine, what).end;
        assert_eq!(end.how, How::Exited);
        assert_eq!(end.code, 0, "another count of bytes: {:#x}", end.code);
        nothing_is_left(machine);
    })
}
