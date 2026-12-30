//! What our own libraries do that no recording can show.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{How, LaunchSpec, Stdin};
use carrick_conformance_nt::programs::ADAPTERS;
use carrick_nt::{Folder, Parameters, Program};
use carrick_nt_abi::{NtStatus, Win32Error, exception::Context};
use carrick_nt_user::Message;
use carrick_wire::{Cursor, bytes_of};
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

// It asks for its time zone. Its output has the answer with its 172 bytes, then what the call has returned and the last error.
file!(
    zone_file,
    [
        50 "GetTimeZoneInformation",
        51 "GetLastError",
        52 "GetStdHandle",
        53 "WriteFile",
        54 "SetLastError",
        55 "ExitProcess",
    ],
    "sub rsp, 0x128",
    // Nobody has written there yet.
    "lea rdi, [rsp + 0x60]",
    "mov ecx, 0xb4",
    "mov al, 0x2d",
    "rep stosb",
    "mov ecx, 777",
    "call qword ptr [rip + 54f]",
    "lea rcx, [rsp + 0x60]",
    "call qword ptr [rip + 50f]",
    "mov [rsp + 0x10c], eax",
    "call qword ptr [rip + 51f]",
    "mov [rsp + 0x110], eax",
    "mov ecx, -11",
    "call qword ptr [rip + 52f]",
    "mov rcx, rax",
    "lea rdx, [rsp + 0x60]",
    "mov r8d, 0xb4",
    "lea r9, [rsp + 0x50]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 53f]",
    "xor ecx, ecx",
    "call qword ptr [rip + 55f]",
    "ud2",
);
/// The machine's clock is on UTC, all year. The names are in the places that the public header has. No error is left, as on real Windows, which was
/// in another zone when it was asked (`machine_says.json`).
#[test]
fn a_program_is_on_utc() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(zone_file()).expect("it can start");
        let what = LaunchSpec {
            stdout: ALL,
            ..what.launch(&Parameters::default()).expect("it can start")
        };
        let output = run(&machine, what);
        assert_eq!((output.end.how, output.end.code), (How::Exited, 0));
        let mut expected = [0; 180];
        for name in [4, 88] {
            for (nth, letter) in b"UTC".iter().enumerate() {
                expected[name + 2 * nth] = *letter
            }
        }
        assert_eq!(output.stdout.bytes, expected, "no minutes, no summer, UTC");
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
        let folder: Vec<_> = r"C:\".encode_utf16().collect();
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

// It asks for its own registers, and writes them. Behind them are the place right behind the call, and its stack pointer.
file!(
    registers_file,
    [
        50 "RtlCaptureContext",
        51 "GetStdHandle",
        52 "WriteFile",
        53 "ExitProcess",
    ],
    "sub rsp, 0x568",
    "lea rcx, [rsp + 0x40]",
    "mov rax, 0x0a0a0a0a0a0a0a0a",
    "mov r11, 0x1111111111111111",
    "mov r15, 0x1515151515151515",
    "movq xmm9, r15",
    // The carry says something, so it has to be right.
    "stc",
    "call qword ptr [rip + 50f]",
    "25: mov [rsp + 0x520], rax",
    "lea rax, [rip + 25b]",
    "mov [rsp + 0x510], rax",
    "mov [rsp + 0x518], rsp",
    "mov ecx, -11",
    "call qword ptr [rip + 51f]",
    "mov rcx, rax",
    "lea rdx, [rsp + 0x40]",
    "mov r8d, 0x4e8",
    "lea r9, [rsp + 0x28]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 52f]",
    "xor ecx, ecx",
    "call qword ptr [rip + 53f]",
    "ud2",
);
/// Windows says the same of them, and that the CPU's debug registers aren't there (`rust_names.json`).
#[test]
fn a_program_finds_its_own_registers() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(registers_file()).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let output = run(&machine, what);
        assert_eq!((output.end.how, output.end.code), (How::Exited, 0));
        let mut from = Cursor::new(&output.stdout.bytes);
        let its: Context = from.take().expect("a whole record");
        let [behind, stack, rax]: [u64; 3] = from.take().expect("three more words");
        let has = its.registers;
        assert_eq!(has.parts, 0x10_000f, "which parts are there");
        assert_eq!(has.rip, behind, "it goes on somewhere else");
        assert_eq!(has.rsp, stack, "the stack is as in the call");
        assert_eq!([has.rax, rax], [0x0a0a_0a0a_0a0a_0a0a; 2]);
        assert_eq!(has.rcx, stack + 0x40, "the record's place was in rcx");
        assert_eq!(
            [has.r11, has.r15],
            [0x1111_1111_1111_1111, 0x1515_1515_1515_1515]
        );
        assert_eq!(its.float.xmm[9][0], has.r15, "a vector register");
        assert_eq!([has.cs, has.ss], [0x33, 0x2b], "the segments");
        assert_eq!([has.mxcsr, its.float.mxcsr], [0x1f80; 2]);
        assert_eq!(has.eflags & 1, 1, "the carry was set");
        nothing_is_left(machine);
    })
}

// It finds `NtReadFile` by its name, and reads its input with it: 5 bytes, and then into a place where nothing is. It writes the 16 bytes at the
// place, the status block, and each status.
file!(
    reads_file,
    [
        50 "GetModuleHandleA",
        51 "GetProcAddress",
        52 "GetStdHandle",
        53 "WriteFile",
        54 "ExitProcess",
    ],
    "sub rsp, 0xa8",
    "lea rcx, [rip + 28f]",
    "call qword ptr [rip + 50f]",
    "mov rcx, rax",
    "lea rdx, [rip + 29f]",
    "call qword ptr [rip + 51f]",
    "mov r14, rax",
    "mov ecx, -10",
    "call qword ptr [rip + 52f]",
    "mov r13, rax",
    "xor eax, eax",
    "mov [rsp + 0x60], rax",
    "mov [rsp + 0x68], rax",
    "lea rbx, [rsp + 0x60]",
    "lea rdi, [rsp + 0x80]",
    "21: mov rcx, r13",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "lea rax, [rsp + 0x70]",
    "mov [rsp + 0x20], rax",
    "mov [rsp + 0x28], rbx",
    "mov qword ptr [rsp + 0x30], 5",
    "mov qword ptr [rsp + 0x38], 0",
    "mov qword ptr [rsp + 0x40], 0",
    "call r14",
    "mov [rdi], eax",
    "add rdi, 4",
    "test ebx, ebx",
    "mov ebx, 0",
    "jnz 21b",
    "mov ecx, -11",
    "call qword ptr [rip + 52f]",
    "mov rcx, rax",
    "lea rdx, [rsp + 0x60]",
    "mov r8d, 40",
    "lea r9, [rsp + 0x50]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 53f]",
    "xor ecx, ecx",
    "call qword ptr [rip + 54f]",
    "ud2",
    "28: .asciz \"ntdll\"",
    "29: .asciz \"NtReadFile\"",
);
/// Rust's standard library reads this way, without `kernel32`. A read to nowhere leaves the block as it was (`rust_names.json`).
#[test]
fn a_program_reads_through_ntdll() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(reads_file()).expect("it can start");
        let what = LaunchSpec {
            stdin: Stdin::Bytes(b"hello, world".to_vec()),
            ..what.launch(&Parameters::default()).expect("it can start")
        };
        let output = run(&machine, what);
        assert_eq!((output.end.how, output.end.code), (How::Exited, 0));
        let mut from = Cursor::new(&output.stdout.bytes);
        let bytes: [u8; 16] = from.take().expect("the place");
        assert_eq!(&bytes, b"hello\0\0\0\0\0\0\0\0\0\0\0");
        let block: [u64; 2] = from.take().expect("the block");
        assert_eq!(block, [0, 5], "the status, and how many came");
        let each: [u32; 2] = from.take().expect("each status");
        let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
        assert_eq!(
            each.map(NtStatus::from_raw),
            [NtStatus::STATUS_SUCCESS, nowhere]
        );
        nothing_is_left(machine);
    })
}

// It opens a file, and asks for its volume five times: for all, for its number and what it can do, for nothing, for its system with room for one
// letter, and without a handle. It writes each answer with the last error, then all that came, and then what the file says of itself.
file!(
    asks_for_a_volume_file,
    [
        50 "CreateFileW",
        51 "GetVolumeInformationByHandleW",
        52 "GetLastError",
        53 "SetLastError",
        54 "GetFileInformationByHandle",
        55 "GetStdHandle",
        56 "WriteFile",
        57 "ExitProcess",
    ],
    "sub rsp, 0x208",
    "lea rdi, [rsp + 0x100]",
    "mov ecx, 0x100",
    "mov al, 0x2d",
    "rep stosb",
    "lea rcx, [rip + 28f]",
    "mov edx, 0x80000000",
    "mov r8d, 7",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 0x20], 3",
    "mov qword ptr [rsp + 0x28], 0",
    "mov qword ptr [rsp + 0x30], 0",
    "call qword ptr [rip + 50f]",
    "mov r13, rax",
    "mov ecx, 777",
    "call qword ptr [rip + 53f]",
    // Its eight arguments, one after the other.
    "lea rbx, [rsp + 0x40]",
    "lea r12, [rsp + 0x100]",
    "mov rdi, r12",
    "mov [rbx], r13",
    "lea rax, [r12 + 184]",
    "mov [rbx + 8], rax",
    "mov qword ptr [rbx + 16], 4",
    "lea rax, [r12 + 40]",
    "mov [rbx + 24], rax",
    "lea rax, [r12 + 44]",
    "mov [rbx + 32], rax",
    "lea rax, [r12 + 48]",
    "mov [rbx + 40], rax",
    "lea rsi, [r12 + 56]",
    "mov [rbx + 48], rsi",
    "mov qword ptr [rbx + 56], 64",
    "call 90f",
    "xor eax, eax",
    "mov [rbx + 8], rax",
    "mov [rbx + 16], rax",
    "mov [rbx + 32], rax",
    "mov [rbx + 48], rax",
    "mov [rbx + 56], rax",
    "call 90f",
    "xor eax, eax",
    "mov [rbx + 24], rax",
    "mov [rbx + 40], rax",
    "call 90f",
    "mov [rbx + 48], rsi",
    "mov qword ptr [rbx + 56], 2",
    "call 90f",
    "mov qword ptr [rbx], 0",
    "call 90f",
    "mov rcx, r13",
    "lea rdx, [r12 + 192]",
    "call qword ptr [rip + 54f]",
    "mov ecx, -11",
    "call qword ptr [rip + 55f]",
    "mov rcx, rax",
    "mov rdx, r12",
    "mov r8d, 244",
    "lea r9, [rsp + 0x90]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 56f]",
    "xor ecx, ecx",
    "call qword ptr [rip + 57f]",
    "ud2",
    "90: sub rsp, 0x48",
    "mov rcx, [rbx + 32]",
    "mov [rsp + 0x20], rcx",
    "mov rcx, [rbx + 40]",
    "mov [rsp + 0x28], rcx",
    "mov rcx, [rbx + 48]",
    "mov [rsp + 0x30], rcx",
    "mov rcx, [rbx + 56]",
    "mov [rsp + 0x38], rcx",
    "mov rcx, [rbx]",
    "mov rdx, [rbx + 8]",
    "mov r8, [rbx + 16]",
    "mov r9, [rbx + 24]",
    "call qword ptr [rip + 51f]",
    "mov [rdi], eax",
    "call qword ptr [rip + 52f]",
    "mov [rdi + 4], eax",
    "add rdi, 8",
    "add rsp, 0x48",
    "ret",
    ".balign 2",
    // `C:\b`
    "28: .word 67, 58, 92, 98, 0",
);
/// `folder_lists.json` has the same five answers for a file, a folder, and a handle that may only ask. That program makes its own files, so it
/// can't run here yet.
#[test]
fn a_file_lies_on_a_volume() {
    alone(|| {
        let machine = machine(1);
        let mut files = Folder::default();
        files.file("b", b"1".as_slice()).expect("a name");
        let what = Program::with_files(asks_for_a_volume_file(), &files).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let output = run(&machine, what);
        assert_eq!((output.end.how, output.end.code), (How::Exited, 0));
        let mut from = Cursor::new(&output.stdout.bytes);
        let each: [[u32; 2]; 5] = from.take().expect("each answer");
        let too_short = Win32Error::BAD_LENGTH.as_u32();
        let no_handle = Win32Error::INVALID_HANDLE.as_u32();
        let answers = [[1, 777], [1, 777], [1, 777], [0, too_short], [0, no_handle]];
        assert_eq!(each, answers, "yes or no, and the last error");
        let [number, longest, can, _]: [u32; 4] = from.take().expect("the numbers");
        assert_eq!(longest, 255);
        assert_eq!(
            can, 0x8_0006,
            "it keeps the case of names, has them in UTF-16, and is only for reading"
        );
        let system: [u16; 64] = from.take().expect("its system");
        assert!(system.starts_with(&"carrick\0".encode_utf16().collect::<Vec<_>>()));
        assert_eq!(system[8], 0x2d2d, "it goes on behind its end");
        let name: [u16; 4] = from.take().expect("its name");
        assert_eq!(name, [0, 0x2d2d, 0x2d2d, 0x2d2d], "it has no name");
        let of_the_file: [u32; 13] = from.take().expect("what the file says");
        assert_eq!(of_the_file[7], number, "the file is on another volume");
        nothing_is_left(machine);
    })
}
/// No machine has a network yet. The program that asks Windows about adapters hears so from every good question, and an error from every wrong one. Until
/// there is a recording, Microsoft's page says which ones are wrong.
#[test]
fn a_machine_has_no_adapter() {
    alone(|| {
        const NONE: &str = "232 last error 777";
        const WRONG: &str = "87 last error 777";
        const NOTHING_CHANGED: &str =
            ", the length is another one false, something is written false";
        let machine = machine(1);
        let program = Program::new(&ADAPTERS.read()).expect("it can start");
        let told = Parameters {
            command_line: "adapters.exe".into(),
            ..Parameters::default()
        };
        let output = run(&machine, program.launch(&told).expect("a launch"));
        assert_eq!((output.end.how, output.end.code), (How::Exited, 0));
        let is = String::from_utf8(output.stdout.bytes).expect("a text");
        for (question, expected) in [
            ("no room, and the length 0", NONE),
            ("room for 1 byte", NONE),
            ("both families", NONE),
            ("the family 2", NONE),
            ("the family 23", NONE),
            ("the flags 0xe", NONE),
            ("the family 1", WRONG),
            ("the highest family", WRONG),
            ("the highest flag", WRONG),
            ("something in the reserved place", WRONG),
        ] {
            let line = format!("{question}: {expected}{NOTHING_CHANGED}\r\n");
            assert!(is.contains(&line), "no {line:?} in {is}");
        }
        let line = format!("no place for the length: {WRONG}\r\n");
        assert!(is.contains(&line), "no {line:?} in {is}");
        nothing_is_left(machine);
    })
}
