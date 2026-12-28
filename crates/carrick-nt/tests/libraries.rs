//! What our own libraries do that no recording can show.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{How, LaunchSpec, Stdin};
use carrick_nt::{Parameters, Program};
use carrick_nt_user::{FOLDER, Message};
use carrick_wire::bytes_of;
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

// It copies its input to its output, 5,000 bytes at a time. It ends with the error of the last read.
file!(
    copies_file,
    [
        50 "GetStdHandle",
        51 "ReadFile",
        52 "WriteFile",
        53 "GetLastError",
        54 "ExitProcess",
    ],
    "push rbx",
    "push rsi",
    "sub rsp, 0x1408",
    "mov ecx, -10",
    "call qword ptr [rip + 50f]",
    "mov rbx, rax",
    "mov ecx, -11",
    "call qword ptr [rip + 50f]",
    "mov rsi, rax",
    "21: mov rcx, rbx",
    "lea rdx, [rsp + 0x50]",
    "mov r8d, 5000",
    "lea r9, [rsp + 0x40]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 51f]",
    "test eax, eax",
    "jz 22f",
    "mov rcx, rsi",
    "lea rdx, [rsp + 0x50]",
    "mov r8d, [rsp + 0x40]",
    "lea r9, [rsp + 0x48]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 52f]",
    "test eax, eax",
    "jnz 21b",
    "22: call qword ptr [rip + 53f]",
    "mov ecx, eax",
    "call qword ptr [rip + 54f]",
    "ud2",
);
/// Each of its reads and writes comes from `kernel32`. The end of its input is an error there, and it has a number.
#[test]
fn a_program_copies_its_input() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(copies_file()).expect("it can start");
        let input: Vec<_> = (0..200_000u32)
            .flat_map(|nth| [nth as u8, (nth >> 8) as u8])
            .collect();
        let what = LaunchSpec {
            stdin: Stdin::Bytes(input.clone()),
            stdout: ALL,
            ..what.launch(&Parameters::default()).expect("it can start")
        };
        let output = run(&machine, what);
        assert_eq!((output.end.how, output.end.code), (How::Exited, 109));
        assert!(output.stdout.bytes == input, "it has other bytes");
        nothing_is_left(machine);
    })
}

// It asks for the words of error 2, once with enough room and once for four letters, and for its folder. Its output has them with their zeros,
// 256 bytes for each, and then what each call has returned and the last error.
file!(
    words_file,
    [
        50 "FormatMessageW",
        51 "GetCurrentDirectoryW",
        52 "GetLastError",
        53 "GetStdHandle",
        54 "WriteFile",
        55 "ExitProcess",
    ],
    "sub rsp, 0x388",
    // Nobody has written there yet.
    "lea rdi, [rsp + 0x60]",
    "mov ecx, 0x318",
    "mov al, 0x2d",
    "rep stosb",
    "lea rax, [rsp + 0x60]",
    "mov r9d, 128",
    "call 21f",
    "mov [rsp + 0x360], eax",
    "lea rax, [rsp + 0x160]",
    "mov r9d, 5",
    "call 21f",
    "mov [rsp + 0x364], eax",
    "call qword ptr [rip + 52f]",
    "mov [rsp + 0x368], eax",
    "mov ecx, 4",
    "lea rdx, [rsp + 0x260]",
    "call qword ptr [rip + 51f]",
    "mov [rsp + 0x36c], eax",
    "mov ecx, -11",
    "call qword ptr [rip + 53f]",
    "mov rcx, rax",
    "lea rdx, [rsp + 0x60]",
    "mov r8d, 0x310",
    "lea r9, [rsp + 0x50]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 54f]",
    "xor ecx, ecx",
    "call qword ptr [rip + 55f]",
    "ud2",
    // So many letters (r9) go to this place (rax).
    "21: sub rsp, 0x48",
    "mov [rsp + 0x20], rax",
    "mov [rsp + 0x28], r9",
    "mov qword ptr [rsp + 0x30], 0",
    "mov ecx, 0x3200",
    "xor edx, edx",
    "mov r8d, 2",
    "mov r9d, 0x409",
    "call qword ptr [rip + 50f]",
    "add rsp, 0x48",
    "ret",
);
/// Whoever has too little room gets the beginning, and nothing behind its room changes.
#[test]
fn a_program_gets_words_as_long_as_its_room() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(words_file()).expect("it can start");
        let what = LaunchSpec {
            stdout: ALL,
            ..what.launch(&Parameters::default()).expect("it can start")
        };
        let output = run(&machine, what);
        assert_eq!((output.end.how, output.end.code), (How::Exited, 0));
        let words: Vec<_> = Message::of(0x3200, 2, 0x409)
            .expect("some")
            .letters()
            .collect();
        let folder: Vec<_> = FOLDER.encode_utf16().collect();
        let (texts, numbers) = output.stdout.bytes.split_at(0x300);
        for (text, its) in texts.chunks(256).zip([&words[..], &words[..4], &folder]) {
            let mut right: Vec<_> = its.iter().chain([&0]).flat_map(bytes_of).copied().collect();
            right.resize(256, 0x2d);
            assert_eq!(text, right, "not these words");
        }
        let right = [words.len() as u32, 0, 122, folder.len() as u32];
        assert_eq!(numbers, bytes_of(&right));
        nothing_is_left(machine);
    })
}
