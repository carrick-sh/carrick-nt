//! Data that each thread has of its own because of a library that the program loads while it runs (its `.tls` list). What Windows says is in `late_linked.json`.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::How;
use carrick_nt::{Folder, Parameters, Program};
use carrick_wire::{Cursor, Writer};
use common::*;

// The library. Each thread has 4711, a word, and as many zeros as its file says. It writes down whatever it hears, a digit each: the reason, and 8 more in its list, or 4 more in `DllMain`. If its data
// isn't there as it hears of a beginning, the digit is 15. The place for that is the program's, and that one lies where it wants to be. As the program ends, `DllMain` ends it with all the digits.
file!(
    library_file,
    [50 "TerminateProcess"],
    "jmp 21f",
    ".balign 16",
    // `IMAGE_TLS_DIRECTORY64`, at 0x1010.
    ".quad 0x140001000 + (71f - 20b), 0x140001000 + (72f - 20b)",
    ".quad 0x140001000 + (73f - 20b), 0x140001000 + (74f - 20b)",
    ".long 0x2000, 7 << 20",
    // The list of what moves with it, at 0x1038.
    ".long 0x1000, 20",
    ".word 0xa010, 0xa018, 0xa020, 0xa028, 0xa060, 0",
    ".balign 8",
    // At 0x1050.
    "71: .long 4711, 0",
    "72:",
    // Its number, at 0x1058. It has another one there than it gets.
    "73: .long 99, 0",
    // Its list, at 0x1060, and what it says to its beginning, at 0x1070.
    "74: .quad 0x140001000 + (25f - 20b), 0",
    "75: .long 1",
    "25: lea r10d, [rdx + 8]",
    "jmp 26f",
    "21: lea r10d, [rdx + 4]",
    "26: lea eax, [rdx - 1]",
    "cmp eax, 1",
    "ja 28f",
    "mov eax, [rip + 73b]",
    "mov r11, gs:[0x58]",
    "mov r11, [r11 + 8 * rax]",
    "test r11d, 63",
    "jnz 27f",
    "cmp dword ptr [r11], 4711",
    "je 28f",
    "27: mov r10d, 15",
    "28: movabs r11, 0x140001010",
    "shl qword ptr [r11], 4",
    "or [r11], r10",
    "cmp r10d, 4",
    "jne 29f",
    "test r8, r8",
    "jz 29f",
    "mov rdx, [r11]",
    "mov rcx, -1",
    "sub rsp, 40",
    "call qword ptr [rip + 50f]",
    "ud2",
    "29: mov eax, [rip + 75b]",
    "ret",
);
/// The library's file, with so many zeros in each thread's data and this answer to its beginning.
fn library(zeros: u32, says: u32) -> Vec<u8> {
    let mut file = library_file().to_vec();
    let mut puts = |at: usize, all: &[u32]| {
        let mut to = Writer::new(&mut file[at..]);
        for its in all {
            to.put(its).expect("it has room")
        }
    };
    const DIRECTORIES: usize = 64 + 24 + 112;
    puts(DIRECTORIES + 5 * 8, &[0x1038, 20]);
    puts(DIRECTORIES + 9 * 8, &[0x1010, 40]);
    // "IMAGE_FILE_EXECUTABLE_IMAGE", "IMAGE_FILE_LARGE_ADDRESS_AWARE" and "IMAGE_FILE_DLL", behind the length of the heads.
    puts(64 + 4 + 16, &[240 | 0x2022 << 16]);
    writes_to_itself(&mut file);
    let mut puts = |at: usize, its: u32| {
        let mut to = Writer::new(&mut file[0x200 + at..]);
        to.put(&its).expect("it has room")
    };
    puts(0x30, zeros);
    puts(0x70, says);
    file
}
/// Its section can be written too: "IMAGE_SCN_MEM_WRITE".
fn writes_to_itself(file: &mut [u8]) {
    const RIGHTS: usize = 64 + 24 + 240 + 36;
    let was: u32 = Cursor::new(&file[RIGHTS..]).take().expect("its rights");
    let mut to = Writer::new(&mut file[RIGHTS..]);
    to.put(&(was | 0x8000_0000)).expect("it has room")
}
/// The program with the library beside it, three times in one machine. It ends with this code each time, and leaves nothing.
fn ends_with(program: &[u8], libraries: &[(&str, Vec<u8>)], code: u32, why: &str) {
    ends(program, libraries, (How::Exited, code), why)
}
fn ends(program: &[u8], libraries: &[(&str, Vec<u8>)], (how, code): (How, u32), why: &str) {
    let mut own = program.to_vec();
    writes_to_itself(&mut own);
    let mut files = Folder::default();
    files.file("app/p.exe", own).expect("a name");
    for (name, file) in libraries {
        let name = format!("app/{name}");
        files.file(&name, file.clone()).expect("a name")
    }
    let why = why.to_owned();
    alone(move || {
        const AT: &str = r"C:\app\p.exe";
        let machine = machine(4);
        let program = Program::from_files(AT, &files).expect("it can start");
        let told = Parameters {
            path: AT.into(),
            ..Parameters::default()
        };
        for _ in 0..3 {
            let end = run(&machine, program.launch(&told).expect("it can start")).end;
            let said = (end.how, format!("{:#x}", end.code));
            assert_eq!(said, (how, format!("{code:#x}")), "{why}");
        }
        nothing_is_left(machine);
    })
}

// The digits, at 0x140001010. An old thread is there before the library. The first one, a new one and the old one each find the first bytes, whoever has changed its own. Then the library goes, and the
// first thread's list has nothing for it. It ends with 0x51 if the digits are those of `late_linked.json`, or else with the number of what went wrong, or the last eight digits.
file!(
    three_threads_file,
    [
        50 "LoadLibraryExA",
        51 "CreateThread",
        52 "WaitForSingleObject",
        53 "GetExitCodeThread",
        54 "ExitProcess",
        55 "CreateEventW",
        56 "SetEvent",
        57 "FreeLibrary",
    ],
    "jmp 21f",
    ".balign 16",
    "70: .quad 0",
    "76: .quad 0",
    // Two events: the old thread is there, and it may look.
    "77: .quad 0, 0",
    "78: .asciz \"no.dll\"",
    "79: .asciz \"data.dll\"",
    // `eax` is 1 if this thread has `ecx` there, and its zeros.
    "80: mov rax, [rip + 76b]",
    "mov eax, [rax + 0x1058]",
    "mov r8, gs:[0x58]",
    "mov r8, [r8 + 8 * rax]",
    "xor eax, eax",
    "cmp [r8], ecx",
    "jne 81f",
    "cmp dword ptr [r8 + 0x2004], 0",
    "sete al",
    "81: ret",
    "82: sub rsp, 40",
    "mov rcx, [rip + 77b]",
    "call qword ptr [rip + 56f]",
    "mov rcx, [rip + 77b + 8]",
    "mov edx, -1",
    "call qword ptr [rip + 52f]",
    "mov ecx, 4711",
    "call 80b",
    "add rsp, 40",
    "ret",
    "83: mov ecx, 4711",
    "jmp 80b",
    // A thread that runs `rcx`.
    "84: sub rsp, 56",
    "mov r8, rcx",
    "xor ecx, ecx",
    "xor edx, edx",
    "xor r9d, r9d",
    "mov [rsp + 32], rcx",
    "mov [rsp + 40], rcx",
    "call qword ptr [rip + 51f]",
    "add rsp, 56",
    "ret",
    // What the thread `rcx` has said at its end.
    "85: push rbx",
    "sub rsp, 48",
    "mov rbx, rcx",
    "mov edx, -1",
    "call qword ptr [rip + 52f]",
    "mov rcx, rbx",
    "lea rdx, [rsp + 40]",
    "call qword ptr [rip + 53f]",
    "mov eax, [rsp + 40]",
    "add rsp, 48",
    "pop rbx",
    "ret",
    "86: xor ecx, ecx",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "jmp qword ptr [rip + 55f]",
    "21: sub rsp, 40",
    "call 86b",
    "mov [rip + 77b], rax",
    "call 86b",
    "mov [rip + 77b + 8], rax",
    "lea rcx, [rip + 82b]",
    "call 84b",
    "mov rsi, rax",
    "mov rcx, [rip + 77b]",
    "mov edx, -1",
    "call qword ptr [rip + 52f]",
    // One that says no first. It had the number that the next one gets.
    "lea rcx, [rip + 78b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call qword ptr [rip + 50f]",
    "mov ebx, 1",
    "test rax, rax",
    "jnz 87f",
    "lea rcx, [rip + 79b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call qword ptr [rip + 50f]",
    "mov ebx, 2",
    "test rax, rax",
    "jz 87f",
    "mov [rip + 76b], rax",
    "mov ebx, 3",
    "cmp dword ptr [rax + 0x1058], 0",
    "jne 87f",
    "mov ecx, 4711",
    "call 80b",
    "mov ebx, 4",
    "dec eax",
    "jnz 87f",
    "mov rax, gs:[0x58]",
    "mov rax, [rax]",
    "mov dword ptr [rax], 5",
    "lea rcx, [rip + 83b]",
    "call 84b",
    "mov rcx, rax",
    "call 85b",
    "mov ebx, 5",
    "dec eax",
    "jnz 87f",
    "mov rcx, [rip + 77b + 8]",
    "call qword ptr [rip + 56f]",
    "mov rcx, rsi",
    "call 85b",
    "mov ebx, 6",
    "dec eax",
    "jnz 87f",
    "mov ecx, 5",
    "call 80b",
    "mov ebx, 7",
    "dec eax",
    "jnz 87f",
    "mov rcx, [rip + 76b]",
    "call qword ptr [rip + 57f]",
    "mov rax, gs:[0x58]",
    "mov ebx, 8",
    "cmp qword ptr [rax], 0",
    "jne 87f",
    "mov rbx, [rip + 70b]",
    // It starts, says no, and goes; and the one that stays: it starts, two threads, and it goes.
    "movabs rax, 0x958495a6b7b784",
    "cmp rbx, rax",
    "jne 87f",
    "mov ebx, 0x51",
    "87: mov ecx, ebx",
    "call qword ptr [rip + 54f]",
    "ud2",
);
/// `late_linked.json`, "linked.dll": the thread that loads it, an older one and a new one. The list hears each thing before `DllMain`, and nobody tells the older thread of the load.
#[test]
fn each_thread_has_the_data_of_a_late_library() {
    let libraries = [
        ("no.dll", library(0x2000, 0)),
        ("data.dll", library(0x2000, 1)),
    ];
    ends_with(three_threads_file(), &libraries, 0x51, "as on Windows")
}

// It loads the library, and ends as `rsi` says: with a call, or by coming back from its entry point.
file!(
    ends_file,
    [50 "LoadLibraryExA", 51 "ExitProcess"],
    "jmp 21f",
    ".balign 16",
    "70: .quad 0",
    "79: .asciz \"data.dll\"",
    // At 0x1030: whether it calls.
    ".balign 16",
    "72: .long 1",
    "21: sub rsp, 40",
    "lea rcx, [rip + 79b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call qword ptr [rip + 50f]",
    "mov ecx, 1",
    "cmp dword ptr [rip + 72b], 0",
    "je 73f",
    "call qword ptr [rip + 51f]",
    "73: add rsp, 40",
    "ret",
);
/// Its list and its `DllMain` hear that the program ends. If the last thread has just ended, only `DllMain` hears of that, as with the libraries from the start.
#[test]
fn a_late_list_hears_that_the_program_ends() {
    let libraries = [("data.dll", library(0, 1))];
    ends_with(
        ends_file(),
        &libraries,
        0x9584,
        "somebody calls ExitProcess",
    );
    let mut returns = ends_file().to_vec();
    returns[0x230] = 0;
    ends_with(&returns, &libraries, 0x9_5b74, "nobody is left");
}

// Four threads load one of two libraries, a hundred times each: they find their own data as it begins or as they have left it, change it, and start a thread that must find the first bytes. Then they free
// the library. A fifth one only makes threads, one after the other. The program ends with how often something was wrong.
file!(
    many_threads_file,
    [
        50 "LoadLibraryExA",
        51 "CreateThread",
        52 "WaitForSingleObject",
        53 "GetExitCodeThread",
        54 "ExitProcess",
        57 "FreeLibrary",
        58 "CloseHandle",
    ],
    "jmp 21f",
    ".balign 16",
    "70: .quad 0",
    "75: .long 0",
    "78: .asciz \"a.dll\"",
    "79: .asciz \"b.dll\"",
    // Where this thread's data is, for the library at `rcx`.
    "80: mov eax, [rcx + 0x1058]",
    "mov rdx, gs:[0x58]",
    "mov rax, [rdx + 8 * rax]",
    "ret",
    // The thread that looks. It says 1 if all is well.
    "81: call 80b",
    "mov edx, [rax]",
    "mov r8d, [rax + 0x2004]",
    "xor eax, eax",
    "test r8d, r8d",
    "jnz 82f",
    "cmp edx, 4711",
    "sete al",
    "82: ret",
    "83: mov eax, 1",
    "ret",
    // A thread that runs `rcx` with `rdx`.
    "84: sub rsp, 56",
    "mov r8, rcx",
    "mov r9, rdx",
    "xor ecx, ecx",
    "xor edx, edx",
    "mov [rsp + 32], rcx",
    "mov [rsp + 40], rcx",
    "call qword ptr [rip + 51f]",
    "add rsp, 56",
    "ret",
    // The same, and it's over. Whether it said 1.
    "85: push rbx",
    "sub rsp, 48",
    "call 84b",
    "mov rbx, rax",
    "mov rcx, rax",
    "mov edx, -1",
    "call qword ptr [rip + 52f]",
    "mov rcx, rbx",
    "lea rdx, [rsp + 40]",
    "call qword ptr [rip + 53f]",
    "mov rcx, rbx",
    "call qword ptr [rip + 58f]",
    "cmp dword ptr [rsp + 40], 1",
    "je 86f",
    "lock inc dword ptr [rip + 75b]",
    "86: add rsp, 48",
    "pop rbx",
    "ret",
    // One that loads the library with the name at `rcx`.
    "87: push rbx",
    "push rsi",
    "push rdi",
    "sub rsp, 32",
    "mov rsi, rcx",
    "mov edi, 100",
    "88: mov rcx, rsi",
    "xor edx, edx",
    "xor r8d, r8d",
    "call qword ptr [rip + 50f]",
    "mov rbx, rax",
    "mov rcx, rax",
    "call 80b",
    "cmp dword ptr [rax], 4711",
    "je 89f",
    "cmp dword ptr [rax], 5",
    "je 89f",
    "lock inc dword ptr [rip + 75b]",
    "89: mov dword ptr [rax], 5",
    "lea rcx, [rip + 81b]",
    "mov rdx, rbx",
    "call 85b",
    "mov rcx, rbx",
    "call qword ptr [rip + 57f]",
    "dec edi",
    "jnz 88b",
    "add rsp, 32",
    "pop rdi",
    "pop rsi",
    "pop rbx",
    "ret",
    // The one that makes threads.
    "90: push rdi",
    "sub rsp, 32",
    "mov edi, 200",
    "91: lea rcx, [rip + 83b]",
    "xor edx, edx",
    "call 85b",
    "dec edi",
    "jnz 91b",
    "add rsp, 32",
    "pop rdi",
    "ret",
    "21: sub rsp, 88",
    "xor esi, esi",
    "92: lea rcx, [rip + 87b]",
    "lea rdx, [rip + 78b]",
    "lea rax, [rip + 79b]",
    "test esi, 1",
    "cmovnz rdx, rax",
    "cmp esi, 4",
    "jne 93f",
    "lea rcx, [rip + 90b]",
    "93: call 84b",
    "mov [rsp + 40 + 8 * rsi], rax",
    "inc esi",
    "cmp esi, 5",
    "jne 92b",
    "94: dec esi",
    "mov rcx, [rsp + 40 + 8 * rsi]",
    "mov edx, -1",
    "call qword ptr [rip + 52f]",
    "test esi, esi",
    "jnz 94b",
    "mov ecx, [rip + 75b]",
    "call qword ptr [rip + 54f]",
    "ud2",
);
#[test]
fn threads_and_late_data_come_and_go() {
    let libraries = [("a.dll", library(0x2000, 1)), ("b.dll", library(0x2000, 1))];
    ends_with(many_threads_file(), &libraries, 0, "so often it was wrong");
}

// With a library whose data has a megabyte: 1,000 threads come and go, one after the other, and then 1,000 loads and frees with an older thread there. Each of them writes to all of its data. It ends
// with what is left to do. Each new thread's list lies where the last one's was, because nobody else asks the heap for anything meanwhile. If not, it ends with 3000.
file!(
    again_and_again_file,
    [
        50 "LoadLibraryExA",
        51 "CreateThread",
        52 "WaitForSingleObject",
        53 "GetExitCodeThread",
        54 "ExitProcess",
        57 "FreeLibrary",
        58 "CloseHandle",
    ],
    "jmp 21f",
    ".balign 16",
    "70: .quad 0",
    "79: .asciz \"data.dll\"",
    "82: mov rcx, -2",
    "mov edx, -1",
    "sub rsp, 40",
    "call qword ptr [rip + 52f]",
    "add rsp, 40",
    "ret",
    // Writes to all of this thread's data, for the library at `rsi` of the first thread.
    "86: push rdi",
    "mov rax, [rip + 76f]",
    "mov eax, [rax + 0x1058]",
    "mov rdx, gs:[0x58]",
    "mov rdi, [rdx + 8 * rax]",
    "mov ecx, 0x20000",
    "mov eax, 7",
    "rep stosq",
    "pop rdi",
    "ret",
    // It says where its list is.
    "83: sub rsp, 40",
    "call 86b",
    "mov rax, gs:[0x58]",
    "add rsp, 40",
    "ret",
    ".balign 8",
    "76: .quad 0",
    "84: sub rsp, 56",
    "mov r8, rcx",
    "xor ecx, ecx",
    "xor edx, edx",
    "xor r9d, r9d",
    "mov [rsp + 32], rcx",
    "mov [rsp + 40], rcx",
    "call qword ptr [rip + 51f]",
    "add rsp, 56",
    "ret",
    "85: lea rcx, [rip + 79b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "jmp qword ptr [rip + 50f]",
    "21: sub rsp, 40",
    "call 85b",
    "mov rsi, rax",
    "mov [rip + 76b], rax",
    "xor r12d, r12d",
    "mov edi, 1000",
    "22: lea rcx, [rip + 83b]",
    "call 84b",
    "mov rbx, rax",
    "test rax, rax",
    "jz 24f",
    "mov rcx, rax",
    "mov edx, -1",
    "call qword ptr [rip + 52f]",
    "mov rcx, rbx",
    "lea rdx, [rsp + 32]",
    "call qword ptr [rip + 53f]",
    "mov rcx, rbx",
    "call qword ptr [rip + 58f]",
    "mov eax, [rsp + 32]",
    "test r12d, r12d",
    "cmovz r12d, eax",
    "cmp r12d, eax",
    "je 25f",
    "mov edi, 3000",
    "jmp 24f",
    "25: dec edi",
    "jnz 22b",
    "lea rcx, [rip + 82b]",
    "call 84b",
    "mov rcx, rsi",
    "call qword ptr [rip + 57f]",
    "mov edi, 1000",
    "23: call 85b",
    "test rax, rax",
    "jz 24f",
    "mov [rip + 76b], rax",
    "call 86b",
    "mov rcx, [rip + 76b]",
    "call qword ptr [rip + 57f]",
    "dec edi",
    "jnz 23b",
    "24: mov ecx, edi",
    "call qword ptr [rip + 54f]",
    "ud2",
);
/// Whatever goes takes its data with it. If not, a machine with 128 MiB would be full long before.
#[test]
fn late_data_goes_with_its_thread_and_its_library() {
    let libraries = [("data.dll", library(1 << 20, 1))];
    ends_with(again_and_again_file(), &libraries, 0, "what is left to do");
}

// An old thread waits. Two libraries have four megabytes for each thread, and the first is there. Then all addresses are taken but for a few holes, and with `edi` it says what was wrong:
// 1 and 2: a thread comes although its data has no room, or for another reason than error 8.
// 3 and 4: the second library comes although only one of the two threads has room for its data, or for another reason.
// 5: the room for the first of the two isn't given back.
// 6 and 7: with more room, that library and a thread still don't come.
file!(
    no_room_file,
    [
        50 "LoadLibraryExA",
        51 "CreateThread",
        52 "WaitForSingleObject",
        53 "VirtualAlloc",
        54 "ExitProcess",
        55 "VirtualFree",
        56 "GetLastError",
        57 "CreateEventW",
        58 "SetEvent",
    ],
    "jmp 21f",
    ".balign 16",
    "70: .quad 0",
    // A thread is there, and has heard all that one hears as it begins.
    "77: .quad 0",
    "78: .asciz \"a.dll\"",
    "79: .asciz \"b.dll\"",
    // It says that it's there, and never ends by itself.
    "82: sub rsp, 40",
    "mov rcx, [rip + 77b]",
    "call qword ptr [rip + 58f]",
    "mov rcx, -2",
    "mov edx, -1",
    "call qword ptr [rip + 52f]",
    "84: sub rsp, 56",
    "lea r8, [rip + 82b]",
    "xor ecx, ecx",
    "xor edx, edx",
    "xor r9d, r9d",
    "mov [rsp + 32], rcx",
    "mov [rsp + 40], rcx",
    "call qword ptr [rip + 51f]",
    "add rsp, 56",
    "ret",
    // Waits until the newest thread is there.
    "83: mov rcx, [rip + 77b]",
    "mov edx, -1",
    "jmp qword ptr [rip + 52f]",
    "85: xor edx, edx",
    "xor r8d, r8d",
    "jmp qword ptr [rip + 50f]",
    // "MEM_RESERVE" and "PAGE_READWRITE": `rdx` bytes.
    "86: xor ecx, ecx",
    "mov r8d, 0x2000",
    "mov r9d, 4",
    "jmp qword ptr [rip + 53f]",
    // "MEM_RELEASE".
    "87: xor edx, edx",
    "mov r8d, 0x8000",
    "jmp qword ptr [rip + 55f]",
    "21: sub rsp, 40",
    "xor ecx, ecx",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call qword ptr [rip + 57f]",
    "mov [rip + 77b], rax",
    "call 84b",
    "call 83b",
    "lea rcx, [rip + 78b]",
    "call 85b",
    // Room for the library's file and its place, for a thread's stack, for the data of one thread, and for more. The first three together haven't room for the data of two.
    "mov edx, 0x80000",
    "call 86b",
    "mov r12, rax",
    "mov edx, 0x200000",
    "call 86b",
    "mov r13, rax",
    "mov edx, 0x480000",
    "call 86b",
    "mov r14, rax",
    "mov edx, 0x4000000",
    "call 86b",
    "mov r15, rax",
    // Everything else, in shorter and shorter pieces.
    "mov rsi, 1",
    "shl rsi, 46",
    "22: mov rdx, rsi",
    "call 86b",
    "test rax, rax",
    "jnz 22b",
    "shr rsi, 1",
    "cmp rsi, 0x100000",
    "jae 22b",
    "mov rcx, r12",
    "call 87b",
    "mov rcx, r13",
    "call 87b",
    "mov edi, 1",
    "call 84b",
    "test rax, rax",
    "jnz 24f",
    "mov edi, 2",
    "call qword ptr [rip + 56f]",
    "cmp eax, 8",
    "jne 24f",
    "mov rcx, r14",
    "call 87b",
    "mov edi, 3",
    "lea rcx, [rip + 79b]",
    "call 85b",
    "test rax, rax",
    "jnz 24f",
    "mov edi, 4",
    "call qword ptr [rip + 56f]",
    "cmp eax, 8",
    "jne 24f",
    "mov edi, 5",
    "mov edx, 0x420000",
    "call 86b",
    "test rax, rax",
    "jz 24f",
    "mov rcx, r15",
    "call 87b",
    "mov edi, 6",
    "lea rcx, [rip + 79b]",
    "call 85b",
    "test rax, rax",
    "jz 24f",
    "mov edi, 7",
    "call 84b",
    "test rax, rax",
    "jz 24f",
    // Otherwise it could be heard after the program has written down what was wrong.
    "call 83b",
    "mov edi, 0x51",
    // The library's digits come behind it.
    "24: mov [rip + 70b], edi",
    "mov ecx, edi",
    "call qword ptr [rip + 54f]",
    "ud2",
);
/// A thread or a library whose data has no room hears error 8, and nothing of it is left. With more room it comes.
#[test]
fn late_data_needs_room() {
    let libraries = [
        ("a.dll", library(4 << 20, 1)),
        ("b.dll", library(4 << 20, 1)),
    ];
    ends_with(no_room_file(), &libraries, 0x5184, "what was wrong");
}

// A thread that the program makes with a system call of its own. It fills its block as our `ntdll` would, and has no list. The library comes while it's there. At 0x1020 stands whether it reads its data
// all the same.
file!(
    past_our_calls_file,
    [
        50 "LoadLibraryExA",
        52 "WaitForSingleObject",
        53 "GetExitCodeThread",
        54 "ExitProcess",
        55 "CreateEventW",
        56 "SetEvent",
        58 "ExitThread",
    ],
    "jmp 21f",
    ".balign 16",
    "70: .quad 0",
    "76: .quad 0",
    "71: .long 0, 0",
    "77: .quad 0, 0",
    "79: .asciz \"data.dll\"",
    "82: mov [r9 + 0x30], r9",
    "mov [r9 + 8], r9",
    "mov [r9 + 16], r10",
    "mov [r9 + 72], r8",
    "mov rax, [rip + 76b]",
    "mov [r9 + 0x60], rax",
    "sub rsp, 40",
    "mov rcx, [rip + 77b]",
    "call qword ptr [rip + 56f]",
    "mov rcx, [rip + 77b + 8]",
    "mov edx, -1",
    "call qword ptr [rip + 52f]",
    "mov rax, gs:[0x58]",
    "cmp dword ptr [rip + 71b], 0",
    "je 83f",
    "mov rax, [rax]",
    "83: mov ecx, 7",
    "test rax, rax",
    "jz 84f",
    "mov ecx, 8",
    "84: call qword ptr [rip + 58f]",
    "86: xor ecx, ecx",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "jmp qword ptr [rip + 55f]",
    "21: sub rsp, 40",
    "mov rax, gs:[0x60]",
    "mov [rip + 76b], rax",
    "call 86b",
    "mov [rip + 77b], rax",
    "call 86b",
    "mov [rip + 77b + 8], rax",
    // Our own number for it, and only our `ntdll` has a right to that.
    "mov eax, 11",
    "lea r10, [rip + 82b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "mov r9d, 0x100000",
    "syscall",
    "mov rbx, rdx",
    "mov rcx, [rip + 77b]",
    "mov edx, -1",
    "call qword ptr [rip + 52f]",
    "lea rcx, [rip + 79b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call qword ptr [rip + 50f]",
    "mov ecx, 1",
    "test rax, rax",
    "jz 24f",
    "mov rcx, [rip + 77b + 8]",
    "call qword ptr [rip + 56f]",
    "mov rcx, rbx",
    "mov edx, -1",
    "call qword ptr [rip + 52f]",
    "mov rcx, rbx",
    "lea rdx, [rsp + 32]",
    "call qword ptr [rip + 53f]",
    "mov ecx, [rsp + 32]",
    // The library's digits come behind it.
    "24: mov [rip + 70b], rcx",
    "call qword ptr [rip + 54f]",
    "ud2",
);
/// It has null where others have their list. A library can come beside it, and it can end. If it reads its data, that is an exception like any other (`STATUS_ACCESS_VIOLATION`).
#[test]
fn a_thread_past_our_calls_has_no_late_data() {
    let quiet = [("data.dll", library(0, 1))];
    ends_with(past_our_calls_file(), &quiet, 0x784, "it ends with 7");
    let mut reads = past_our_calls_file().to_vec();
    reads[0x220] = 1;
    let fault = (How::Faulted, 0xc000_0005);
    ends(&reads, &quiet, fault, "it reads what isn't there");
}

// `data.dll` may be there, with four megabytes for each thread. Then all addresses are taken, and three times a thread doesn't come. After each time, a block as long as a thread's list lies where it lay before. If
// not, or if a thread comes, the program says which was wrong.
file!(
    refused_file,
    [
        50 "LoadLibraryExA",
        51 "CreateThread",
        53 "VirtualAlloc",
        54 "ExitProcess",
        55 "HeapFree",
        56 "GetLastError",
        57 "GetProcessHeap",
        58 "HeapAlloc",
    ],
    "jmp 21f",
    ".balign 16",
    "70: .quad 0",
    "79: .asciz \"data.dll\"",
    // A block comes and goes, and `rax` says where it lay.
    "82: push rbx",
    "sub rsp, 32",
    "call qword ptr [rip + 57f]",
    "mov rcx, rax",
    "xor edx, edx",
    "mov r8d, 2080",
    "call qword ptr [rip + 58f]",
    "mov rbx, rax",
    "call qword ptr [rip + 57f]",
    "mov rcx, rax",
    "xor edx, edx",
    "mov r8, rbx",
    "call qword ptr [rip + 55f]",
    "mov rax, rbx",
    "add rsp, 32",
    "pop rbx",
    "ret",
    "83: ret",
    "21: sub rsp, 56",
    "lea rcx, [rip + 79b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call qword ptr [rip + 50f]",
    "call 82b",
    "mov r12, rax",
    // "MEM_RESERVE" and "PAGE_READWRITE", in shorter and shorter pieces.
    "mov rsi, 1",
    "shl rsi, 46",
    "22: xor ecx, ecx",
    "mov rdx, rsi",
    "mov r8d, 0x2000",
    "mov r9d, 4",
    "call qword ptr [rip + 53f]",
    "test rax, rax",
    "jnz 22b",
    "shr rsi, 1",
    "cmp rsi, 0x10000",
    "jae 22b",
    "mov esi, 3",
    "23: xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 83b]",
    "xor r9d, r9d",
    "mov [rsp + 32], rcx",
    "mov [rsp + 40], rcx",
    "call qword ptr [rip + 51f]",
    "mov edi, 1",
    "test rax, rax",
    "jnz 24f",
    "mov edi, 2",
    "call qword ptr [rip + 56f]",
    "cmp eax, 8",
    "jne 24f",
    "mov edi, 3",
    "call 82b",
    "cmp rax, r12",
    "jne 24f",
    "dec esi",
    "jnz 23b",
    "mov edi, 0x51",
    // The library's digits come behind it.
    "24: mov [rip + 70b], edi",
    "mov ecx, edi",
    "call qword ptr [rip + 54f]",
    "ud2",
);
/// Once because its data has no room, and once because its stack has none. Its list has gone both times.
#[test]
fn a_thread_that_does_not_come_leaves_no_list() {
    let why = "a thread that doesn't come";
    let library = [("data.dll", library(4 << 20, 1))];
    ends_with(refused_file(), &library, 0x5184, why);
    ends_with(refused_file(), &[], 0x51, why);
}

// The digits, at 0x140001010. It loads the library twice and writes over its own data. Unless it's the second program, it starts itself once more, waits, and ends with 0xbad if that one's
// code isn't what a program that begins with nothing of another one's has.
file!(
    starts_itself_file,
    [
        50 "LoadLibraryExA",
        51 "GetCommandLineW",
        52 "CreateProcessW",
        53 "WaitForSingleObject",
        54 "GetExitCodeProcess",
        55 "ExitProcess",
    ],
    "jmp 21f",
    ".balign 16",
    "70: .quad 0",
    "71: .asciz \"data.dll\"",
    ".balign 16",
    // The startup information with "STARTF_USESTDHANDLES" and no handles, and behind it the new program's.
    "72: .long 104",
    ".fill 56, 1, 0",
    ".long 0x100",
    ".fill 40, 1, 0",
    "73: .quad 0, 0, 0",
    "74: .long 0",
    ".balign 2",
    "75: .short 'C', ':', 92, 'a', 'p', 'p', 92, 'p', '.', 'e', 'x', 'e', 0",
    "76: .short '2', 0",
    "21: sub rsp, 0x58",
    "mov ebx, 2",
    "22: lea rcx, [rip + 71b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call qword ptr [rip + 50f]",
    "test rax, rax",
    "jz 25f",
    "dec ebx",
    "jnz 22b",
    "mov rax, gs:[0x58]",
    "mov rax, [rax]",
    "cmp dword ptr [rax], 4711",
    "jne 25f",
    "mov dword ptr [rax], 5",
    "call qword ptr [rip + 51f]",
    "cmp word ptr [rax], '2'",
    "je 26f",
    "lea rcx, [rip + 75b]",
    "lea rdx, [rip + 76b]",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov [rsp + 0x20], r8",
    "mov [rsp + 0x28], r8",
    "mov [rsp + 0x30], r8",
    "mov [rsp + 0x38], r8",
    "lea rax, [rip + 72b]",
    "mov [rsp + 0x40], rax",
    "lea rax, [rip + 73b]",
    "mov [rsp + 0x48], rax",
    "call qword ptr [rip + 52f]",
    "test eax, eax",
    "jz 25f",
    "mov rcx, [rip + 73b]",
    "mov edx, -1",
    "call qword ptr [rip + 53f]",
    "mov rcx, [rip + 73b]",
    "lea rdx, [rip + 74b]",
    "call qword ptr [rip + 54f]",
    "cmp dword ptr [rip + 74b], 0x9584",
    "je 26f",
    "25: mov dword ptr [rip + 70b], 0xbad",
    "26: xor ecx, ecx",
    "call qword ptr [rip + 55f]",
    "ud2",
);
/// Whatever `ntdll` knows of late libraries and of their data belongs to one program: the table, the numbers, the lists of threads and the small locks. A new program begins with none of
/// it, also if it's the same file. It loads the library as the first one did, finds the first bytes, and its functions hear of one beginning.
#[test]
fn a_new_program_begins_without_its_makers_libraries() {
    let library = [("data.dll", library(8, 1))];
    ends_with(starts_itself_file(), &library, 0x9584, "the digits")
}
