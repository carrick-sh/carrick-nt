//! Libraries that a program loads while it runs. Each test makes all files itself. What Windows says is in `late_libraries.json` and
//! `late_orders.json`, and both of those programs run here too.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
mod small;
use carrick::How;
use carrick_conformance_nt::{
    programs::{
        CALLS_FIRST, Kept, LATE_LIBRARIES, LATE_ORDERS, LEFT_TWICE, STARTS_ONE, UNWINDING, root,
    },
    receipt::OracleReceipt,
};
use carrick_nt::{Folder, Parameters, Program, Room};
use carrick_pe_loader::{PeHeaders, Wanted};
use carrick_wire::{Cursor, bytes_of};
use common::*;
use small::{
    ANSWER_IS_FIRST, CALLS_ANSWER, Does, ENTERS, LEAVES, PLACE_IS_FIRST, SAYS, Small, Wants,
    count_of, library, program,
};

const AT: &str = r"C:\app\p.exe";
/// `kernel32.dll`, in this order.
const NAMES: [Wants; 17] = [
    Wants::Name("LoadLibraryExA"),
    Wants::Name("GetProcAddress"),
    Wants::Name("GetLastError"),
    Wants::Name("ExitProcess"),
    Wants::Name("GetModuleHandleA"),
    Wants::Name("FreeLibrary"),
    Wants::Name("CreateThread"),
    Wants::Name("WaitForSingleObject"),
    Wants::Name("ExitThread"),
    Wants::Name("TerminateProcess"),
    Wants::Name("GetModuleHandleExW"),
    Wants::Name("RtlLookupFunctionEntry"),
    Wants::Name("SetLastError"),
    Wants::Name("GetProcessIoCounters"),
    Wants::Name("VirtualQuery"),
    Wants::Name("VirtualAlloc"),
    Wants::Name("VirtualFree"),
];
const LOADS: Does = Does::Calls(0);
const FINDS_FUNCTION: Does = Does::Calls(1);
const LAST_ERROR: Does = Does::Calls(2);
const EXITS: Does = Does::Calls(3);
const FINDS: Does = Does::Calls(4);
const FREES: Does = Does::Calls(5);
/// `xor edx, edx` and `xor r8d, r8d`: no file, and no flags.
const NOTHING_MORE: Does = Does::Raw(&[0x31, 0xd2, 0x45, 0x31, 0xc0]);

/// It says how often it was called. Its entry point is the same function, so 1 is the yes to its beginning.
const COUNTS: &[Does] = &[ENTERS, Does::Counts, LEAVES];
/// `xor eax, eax`, and back.
const SAYS_NO: &[Does] = &[Does::Raw(&[0x31, 0xc0, 0xc3])];
fn with_entry<'a>(wants: &[(&'a str, &[Wants])], does: &'a [Does]) -> Small<'a> {
    Small {
        has_entry: true,
        ..library(wants, does)
    }
}
fn files(own: Vec<u8>) -> Folder {
    let mut files = Folder::default();
    let counts = || with_entry(&[], COUNTS).file();
    let mut damaged = counts();
    damaged[0x44] = 0;
    for (path, file) in [
        ("app/p.exe", own),
        ("app/late.dll", counts()),
        ("app/more/addon.node", counts()),
        ("Windows/System32/in_windows.dll", counts()),
        ("app/ucrtbase.dll", counts()),
        ("app/no.dll", with_entry(&[], SAYS_NO).file()),
        ("app/damaged.dll", damaged),
        (
            "app/needs_nobody.dll",
            with_entry(&[("nobody.dll", &[SAYS])], COUNTS).file(),
        ),
        (
            "app/needs_nothing_there.dll",
            with_entry(&[("kernel32.dll", &[SAYS])], COUNTS).file(),
        ),
        (
            "app/needs_ours.dll",
            with_entry(
                &[("kernel32.dll", &[Wants::Name("GetCurrentThreadId")])],
                COUNTS,
            )
            .file(),
        ),
    ] {
        files.file(path, file).expect("a name")
    }
    files
}
/// It ends with this code, however often it's started.
fn ends_with(does: &[Does], code: u32, why: &str) {
    ends_with_these(does, vec![], code, why)
}
/// The same with files of its own beside it.
fn ends_with_these(does: &[Does], more: Vec<(&str, Vec<u8>)>, code: u32, why: &str) {
    let mut files = files(program(&[("KERNEL32.dll", &NAMES)], does).file());
    for (name, file) in more {
        files.file(&format!("app/{name}"), file).expect("a name")
    }
    files_end_with(files, code, why)
}
/// And with a program of its own.
fn files_end_with(files: Folder, code: u32, why: &str) {
    let why = why.to_owned();
    alone(move || {
        let machine = machine(2);
        let program = Program::from_files(AT, &files).expect("it can start");
        let told = Parameters {
            path: AT.into(),
            ..Parameters::default()
        };
        for _ in 0..3 {
            let end = run(&machine, program.launch(&told).expect("it can start")).end;
            assert_eq!((end.how, end.code), (How::Exited, code), "{why}");
        }
        nothing_is_left(machine);
    })
}
/// The same twice: the program is started from outside, and then by another one.
fn files_end_both_ways(mut files: Folder, code: u32, why: &str) {
    let starter = r"C:\app\s.exe";
    files.file("app/s.exe", STARTS_ONE.read()).expect("a name");
    let why = why.to_owned();
    alone(move || {
        let machine = machine(2);
        for (path, line) in [(AT, ""), (starter, "s.exe p.exe")] {
            let program = Program::from_files(path, &files).expect("it can start");
            let told = Parameters {
                path: path.into(),
                command_line: line.into(),
                folder: r"C:\app".into(),
                ..Parameters::default()
            };
            for _ in 0..3 {
                let end = run(&machine, program.launch(&told).expect("it can start")).end;
                let ends = (end.how, end.code);
                assert_eq!(ends, (How::Exited, code), "{path} {line}: {why}");
            }
        }
        nothing_is_left(machine);
    })
}
/// By its name alone, with or without its ending, by its whole path, and from Windows' folder. The library's own function counts, and the first call was its beginning.
#[test]
fn a_program_loads_a_library_as_it_runs() {
    for name in [
        "late",
        "LATE.DLL",
        r"C:\app\more\addon.node",
        "in_windows.dll",
        "needs_ours.dll",
    ] {
        let does = [
            ENTERS,
            Does::First(name),
            NOTHING_MORE,
            LOADS,
            PLACE_IS_FIRST,
            Does::Second("says"),
            FINDS_FUNCTION,
            CALLS_ANSWER,
            ANSWER_IS_FIRST,
            EXITS,
        ];
        ends_with(&does, 2, name)
    }
}
/// Null and the reason, and nothing of it is left.
#[test]
fn a_library_that_cannot_come_says_why() {
    for (name, error) in [
        ("nobody.dll", 126),
        (r"C:\app\nowhere\late.dll", 126),
        ("ucrtbase.dll", 126),
        ("damaged.dll", 193),
        ("needs_nobody.dll", 126),
        ("needs_nothing_there.dll", 127),
        ("no.dll", 1114),
    ] {
        let does = [
            ENTERS,
            Does::First(name),
            NOTHING_MORE,
            LOADS,
            LAST_ERROR,
            ANSWER_IS_FIRST,
            EXITS,
        ];
        ends_with(&does, error, name);
        let does = [
            ENTERS,
            Does::First(name),
            NOTHING_MORE,
            LOADS,
            Does::First(name),
            FINDS,
            ANSWER_IS_FIRST,
            EXITS,
        ];
        ends_with(&does, 0, name)
    }
}
/// The file beside the program is the one that is meant, also if it can't come. Nobody takes another one of the same name from Windows' folder for it.
#[test]
fn a_name_means_the_first_file() {
    let loads = [ENTERS, Does::First("same.dll"), NOTHING_MORE, LOADS];
    let finds = [Does::First("same.dll"), FINDS];
    let ends = [ANSWER_IS_FIRST, EXITS];
    let calls = [
        PLACE_IS_FIRST,
        Does::Second("says"),
        FINDS_FUNCTION,
        CALLS_ANSWER,
    ];
    let ends_with = |lies_beside, does: &[&[Does]], code, why| {
        let does = does.concat();
        let mut files = files(program(&[("KERNEL32.dll", &NAMES)], &does).file());
        let mut puts = |path, file| files.file(path, file).expect("a name");
        puts("Windows/System32/same.dll", with_entry(&[], COUNTS).file());
        if lies_beside {
            let needs = with_entry(&[("nobody.dll", &[SAYS])], COUNTS);
            puts("app/same.dll", needs.file())
        }
        files_end_with(files, code, why)
    };
    let why = "the first one needs a library that isn't there";
    ends_with(true, &[&loads, &[LAST_ERROR], &ends], 126, why);
    ends_with(true, &[&loads, &finds, &ends], 0, "and nothing has come");
    let all: &[&[Does]] = &[&loads, &finds, &calls, &ends];
    ends_with(false, all, 2, "only Windows' folder has one")
}
/// Two loads and one free: it's still there, and its `DllMain` has heard of one beginning. After the second free it's gone, and a third load begins anew.
#[test]
fn a_library_goes_with_its_last_load() {
    let loads = [Does::First("late.dll"), NOTHING_MORE, LOADS];
    let finds = [Does::First("late"), FINDS, PLACE_IS_FIRST];
    let asks = [
        Does::Second("says"),
        FINDS_FUNCTION,
        CALLS_ANSWER,
        ANSWER_IS_FIRST,
        EXITS,
    ];
    let does = |all: &[&[Does]]| [&[ENTERS][..], &all.concat()].concat();
    let once = does(&[&loads, &loads, &finds, &[FREES], &finds, &asks]);
    ends_with(&once, 2, "it's still there");
    let gone = [LAST_ERROR, ANSWER_IS_FIRST, EXITS];
    let twice = [
        &loads[..],
        &loads,
        &finds,
        &[FREES],
        &finds,
        &[FREES],
        &finds,
    ];
    ends_with(&does(&[&twice.concat(), &gone]), 126, "it's gone");
    let anew = does(&[&twice.concat(), &loads, &[PLACE_IS_FIRST], &asks]);
    ends_with(&anew, 2, "it begins anew")
}

// In all of these `r15` is where the list of addresses begins: 0 `LoadLibraryExA`, 8 `GetProcAddress`, 16 `GetLastError`, 24 `ExitProcess`, 32 `GetModuleHandleA`, 40 `FreeLibrary`,
// 48 `CreateThread`, 56 `WaitForSingleObject`, 64 `ExitThread`, 72 `TerminateProcess`, 80 `GetModuleHandleExW`, 88 `RtlLookupFunctionEntry`, 96 `SetLastError`,
// 104 `GetProcessIoCounters`.

/// Bytes that a test has worked out.
fn made(bytes: Vec<u8>) -> Does {
    Does::Raw(bytes.leak())
}
// Four threads load, look, call and free, all the same library, two hundred times each. A fifth one has no load of its own: it asks for the library and for its function, and whatever it hears is
// right. It ends with 0, or with the number of what went wrong.
code!(
    loads_and_frees,
    "sub rsp, 0x58",
    "xor esi, esi",
    "2: xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 10f]",
    "lea r9, [rip + 20f]",
    "cmp esi, 4",
    "cmove r8, r9",
    "mov r9, r15",
    "mov qword ptr [rsp + 0x20], 0",
    "mov qword ptr [rsp + 0x28], 0",
    "call [r15 + 48]",
    "mov [rsp + 0x30 + 8 * rsi], rax",
    "inc esi",
    "cmp esi, 5",
    "jne 2b",
    "3: dec esi",
    "mov rcx, [rsp + 0x30 + 8 * rsi]",
    "mov edx, -1",
    "call [r15 + 56]",
    "test esi, esi",
    "jnz 3b",
    "lea rcx, [rip + 40f]",
    "call [r15 + 32]",
    "mov ecx, 9",
    "xor edx, edx",
    "test rax, rax",
    "cmovz ecx, edx",
    "call [r15 + 24]",
    // One that loads and frees.
    "10: push rbx",
    "push rsi",
    "push r15",
    "sub rsp, 0x20",
    "mov r15, rcx",
    "mov esi, 200",
    "11: lea rcx, [rip + 40f]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "mov ecx, 1",
    "test rax, rax",
    "jz 30f",
    "mov rbx, rax",
    "mov rcx, rax",
    "lea rdx, [rip + 41f]",
    "call [r15 + 8]",
    "mov ecx, 2",
    "test rax, rax",
    "jz 30f",
    "call rax",
    // Its beginning was the first call.
    "mov ecx, 3",
    "cmp eax, 2",
    "jb 30f",
    "mov rcx, rbx",
    "call [r15 + 40]",
    "mov ecx, 4",
    "test eax, eax",
    "jz 30f",
    "dec esi",
    "jnz 11b",
    "12: add rsp, 0x20",
    "pop r15",
    "pop rsi",
    "pop rbx",
    "ret",
    // One that only asks.
    "20: push rbx",
    "push rsi",
    "push r15",
    "sub rsp, 0x20",
    "mov r15, rcx",
    "mov esi, 2000",
    "21: lea rcx, [rip + 40f]",
    "call [r15 + 32]",
    "test rax, rax",
    "jz 22f",
    "mov rcx, rax",
    "lea rdx, [rip + 41f]",
    "call [r15 + 8]",
    "22: dec esi",
    "jnz 21b",
    "jmp 12b",
    "30: call [r15 + 24]",
    "40: .asciz \"late.dll\"",
    "41: .asciz \"says\"",
);
/// The last free of one thread meets the load and the question of another. Nobody finds a library that has gone or hasn't begun.
#[test]
fn threads_load_and_free_the_same_library() {
    let does = [Does::Table, Does::Raw(loads_and_frees())];
    ends_with(&does, 0, "what went wrong")
}

// `rcx` is the name of the library.
code!(
    loads_and_waits,
    "sub rsp, 0x40",
    "mov r9, rcx",
    "xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 10f]",
    // The thread needs both, so they stay.
    "push r15",
    "push r9",
    "mov r9, rsp",
    "sub rsp, 0x30",
    "mov [rsp + 0x20], rdx",
    "mov [rsp + 0x28], rdx",
    "call [r15 + 48]",
    "mov rbx, rax",
    "jmp 11f",
    "10: sub rsp, 0x28",
    "mov rax, [rcx + 8]",
    "mov rcx, [rcx]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [rax]",
    "xor eax, eax",
    "add rsp, 0x28",
    "ret",
    "11:",
);
// It waits until its own word is 1, and ends the program with 40.
code!(
    ends_in_the_middle,
    "2: mov rcx, -2",
    "mov edx, 1",
    "call [r15 + 56]",
    "cmp dword ptr [rbx], 0",
    "je 2b",
    "mov ecx, 40",
    "call [r15 + 24]",
);
/// `sub rsp, 0x28`, `xor ecx, ecx`, `call [r15 + 32]`, and `lea rbx, [rax + count]`: where the program has its count.
fn its_count() -> [Does; 2] {
    its_count_behind(NAMES.len())
}
/// The same if the program wants so many functions.
fn its_count_behind(functions: usize) -> [Does; 2] {
    let its = [&[0x48, 0x8d, 0x98][..], bytes_of(&count_of(functions))].concat();
    [Does::Raw(&[0x31, 0xc9, 0x41, 0xff, 0x57, 0x20]), made(its)]
}
/// A library whose entry point has 0x20 bytes for others, `r15` and in `rbx` the program's count. Its reason is in `esi`.
const COMES: Does = Does::Raw(&[
    // `push rbx`, `push rsi`, `push r15`, `sub rsp, 0x20`, `mov esi, edx`.
    0x53, 0x56, 0x41, 0x57, 0x48, 0x83, 0xec, 0x20, 0x89, 0xd6,
]);
/// `mov eax, 1`, and all of it back.
const SAYS_YES: Does = Does::Raw(&[
    0xb8, 1, 0, 0, 0, 0x48, 0x83, 0xc4, 0x20, 0x41, 0x5f, 0x5e, 0x5b, 0xc3,
]);
fn that_hears(does: &[Does]) -> Vec<u8> {
    that_hears_of(COMES, its_count(), does)
}
fn that_hears_of(comes: Does, [table, count]: [Does; 2], does: &[Does]) -> Vec<u8> {
    let all = [&[comes, Does::Table, table, count], does, &[SAYS_YES]].concat();
    with_entry(&[("kernel32.dll", &NAMES)], &all).file()
}
// It begins for a tenth of a second. At the end it ends the program with 50 and how far its beginning came.
code!(
    begins_slowly,
    "cmp esi, 1",
    "jne 2f",
    "mov dword ptr [rbx], 1",
    // Its own thread, which can't have ended.
    "mov rcx, -2",
    "mov edx, 100",
    "call [r15 + 56]",
    "cmp eax, 0x102",
    "jne 2f",
    "mov dword ptr [rbx], 2",
    "2: test esi, esi",
    "jnz 3f",
    "mov edx, [rbx]",
    "add edx, 50",
    "mov rcx, -1",
    "call [r15 + 72]",
    "3:",
);
/// Another thread ends the program while a library begins. The end waits until that is over, and the library hears of both.
#[test]
fn the_program_ends_while_a_library_begins() {
    let slow = that_hears(&[Does::Raw(begins_slowly())]);
    let [asks, count] = its_count();
    let does = [
        Does::Raw(&[0x48, 0x83, 0xec, 0x08]),
        Does::Table,
        Does::First("slow.dll"),
        Does::Raw(loads_and_waits()),
        asks,
        count,
        Does::Raw(ends_in_the_middle()),
    ];
    ends_with_these(&does, vec![("slow.dll", slow)], 52, "it has begun")
}

// At its end, `two.dll` has heard of its own already. It asks for that one, for a function in it, and frees it. Then it loads itself once more. It ends the program with 70, or with
// the number of what went wrong.
code!(
    ends_and_asks,
    "test esi, esi",
    "jnz 9f",
    "mov ebx, 61",
    "lea rcx, [rip + 2f]",
    "call [r15 + 32]",
    "mov rdi, rax",
    "test rax, rax",
    "jz 5f",
    "mov ebx, 62",
    "mov rcx, rdi",
    "lea rdx, [rip + 3f]",
    "call [r15 + 8]",
    "test rax, rax",
    "jz 5f",
    "mov ebx, 63",
    "mov rcx, rdi",
    "call [r15 + 40]",
    "cmp eax, 1",
    "jne 5f",
    "mov ebx, 64",
    "lea rcx, [rip + 4f]",
    "call [r15 + 32]",
    "mov rdi, rax",
    "lea rcx, [rip + 4f]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "cmp rax, rdi",
    "jne 5f",
    "mov ebx, 70",
    "5: mov edx, ebx",
    "mov rcx, -1",
    "call [r15 + 72]",
    "2: .asciz \"two.dll\"",
    "3: .asciz \"says\"",
    "4: .asciz \"one.dll\"",
    "9:",
);
/// The program ends, and one library after the other hears of it. All of them are still there, also for a library that asks as it hears of its own end.
#[test]
fn a_library_asks_for_others_at_the_end() {
    let does = [
        ENTERS,
        Does::First("one.dll"),
        NOTHING_MORE,
        LOADS,
        Does::First("two.dll"),
        NOTHING_MORE,
        LOADS,
        Does::Raw(&[0x31, 0xc9]),
        EXITS,
    ];
    let both = vec![
        ("one.dll", that_hears(&[Does::Raw(ends_and_asks())])),
        ("two.dll", with_entry(&[], COUNTS).file()),
    ];
    ends_with_these(&does, both, 70, "all of them are still there")
}

// Loads two, waits for a thread that does nothing, and ends with the program's count.
code!(
    begins_and_ends_a_thread,
    "mov rsi, rbx",
    "sub rsp, 0x30",
    "xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 2f]",
    "xor r9d, r9d",
    "mov [rsp + 0x20], rdx",
    "mov [rsp + 0x28], rdx",
    "call [r15 + 48]",
    "mov rcx, rax",
    "mov edx, -1",
    "call [r15 + 56]",
    "mov ecx, [rsi]",
    "call [r15 + 24]",
    "2: xor eax, eax",
    "ret",
);
/// Whoever came first hears of a thread's beginning first, and of its end last. The digits are the reasons, and 4 more for the second library.
#[test]
fn a_late_library_hears_of_threads() {
    // `shl dword [rbx], 3`, `lea eax, [rsi + more]`, `or [rbx], eax`.
    let notes = |more| that_hears(&[made(vec![0xc1, 0x23, 3, 0x8d, 0x46, more, 0x09, 0x03])]);
    let [asks, count] = its_count();
    let does = [
        ENTERS,
        Does::Table,
        Does::First("one.dll"),
        NOTHING_MORE,
        LOADS,
        Does::First("two.dll"),
        NOTHING_MORE,
        LOADS,
        asks,
        count,
        Does::Raw(begins_and_ends_a_thread()),
    ];
    let both = vec![("one.dll", notes(0)), ("two.dll", notes(4))];
    ends_with_these(&does, both, 0o15_26_73, "the reasons, one after the other")
}

/// Each library loads the next one as it begins. The seventeenth inside the others is refused before its file is read, with error 8.
#[test]
fn sixteen_libraries_load_each_other() {
    let name = |nth: u8| -> &'static str { format!("l{nth:02}.dll").leak() };
    let nested = |nth: u8| {
        // `cmp esi, 1`, and past all of it if it isn't that. `test rax, rax`, and past the rest if one came.
        let last = made(vec![
            0x6b, 0xc0, 100, 0x83, 0xc0, nth, 0x89, 0xc1, 0x41, 0xff, 0x57, 0x18,
        ]);
        let its = [
            Does::Raw(&[0x83, 0xfe, 1, 0x75, 7 + 5 + 6 + 5 + 4 + 12]),
            Does::First(name(nth + 1)),
            NOTHING_MORE,
            LOADS,
            Does::Raw(&[0x48, 0x85, 0xc0, 0x75, 4 + 12]),
            Does::Raw(&[0x41, 0xff, 0x57, 0x10]),
            last,
        ];
        (name(nth), that_hears(&its))
    };
    let does = [
        ENTERS,
        Does::First(name(0)),
        NOTHING_MORE,
        LOADS,
        ANSWER_IS_FIRST,
        EXITS,
    ];
    let why = "the error and which library had it";
    ends_with_these(&does, (0..18).map(nested).collect(), 815, why)
}

// `rcx` is the name of the first, and it's loaded. The second has no room beside it.
code!(
    has_room_for_one,
    "sub rsp, 0x28",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "mov rbx, rax",
    "mov esi, 1",
    "test rax, rax",
    "jz 9f",
    "lea rcx, [rip + 8f]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "mov esi, 2",
    "test rax, rax",
    "jnz 9f",
    "call [r15 + 16]",
    "mov esi, 3",
    "cmp eax, 8",
    "jne 9f",
    "mov rcx, rbx",
    "call [r15 + 40]",
    "lea rcx, [rip + 8f]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "mov esi, 4",
    "test rax, rax",
    "jz 9f",
    "xor esi, esi",
    "9: mov ecx, esi",
    "call [r15 + 24]",
    "8: .asciz \"large.dll\"",
);
/// All files of one program have 128 MiB, 4,096 imports and 131,072 functions and names together, whenever they come. Whoever frees one has its room again.
#[test]
fn late_libraries_share_the_limits_of_the_others() {
    let thread = Wants::Name("GetCurrentThreadId");
    let many = vec![thread; 2200];
    let wants = [("kernel32.dll", &many[..])];
    let large = [
        Small {
            len: 70 << 20,
            ..with_entry(&[], COUNTS)
        },
        with_entry(&wants, COUNTS),
        Small {
            more_names: 65_535,
            ..with_entry(&[], COUNTS)
        },
    ];
    let does = [
        Does::Table,
        Does::First("first.dll"),
        Does::Raw(has_room_for_one()),
    ];
    for (large, what) in large.iter().zip(["bytes", "imports", "names"]) {
        let both = vec![("first.dll", large.file()), ("large.dll", large.file())];
        ends_with_these(&does, both, 0, what)
    }
}

// 2,000 times: loads it and frees it.
code!(
    again_and_again,
    "sub rsp, 0x28",
    "mov rsi, rcx",
    "mov edi, 2000",
    "2: mov rcx, rsi",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "test rax, rax",
    "jz 3f",
    "mov rcx, rax",
    "call [r15 + 40]",
    "test eax, eax",
    "jz 3f",
    "dec edi",
    "jnz 2b",
    "3: mov ecx, edi",
    "call [r15 + 24]",
);
// The same, and then it goes on.
code!(
    again_and_again_and_looks,
    "sub rsp, 0x28",
    "mov rsi, rcx",
    "mov edi, 2000",
    "2: mov rcx, rsi",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "test rax, rax",
    "jz 3f",
    "mov rcx, rax",
    "call [r15 + 40]",
    "test eax, eax",
    "jz 3f",
    "dec edi",
    "jnz 2b",
    "jmp 4f",
    "3: mov ecx, edi",
    "call [r15 + 24]",
    "4:",
);
/// What [`COUNTS`] does, and behind it so many bytes that nobody runs. The file has all of them, so each of its pages is there once it's loaded.
fn filled(len: usize) -> [Does; 4] {
    let bytes = vec![0xcc; len].leak();
    [ENTERS, Does::Counts, LEAVES, Does::Raw(bytes)]
}
/// A library of 1 MiB, 2,000 times. All of them together would have more room than the machine.
#[test]
fn a_library_that_goes_takes_all_with_it() {
    let filled = filled(1 << 20);
    let its = with_entry(&[], &filled);
    let does = [
        Does::Table,
        Does::First("some.dll"),
        Does::Raw(again_and_again()),
    ];
    ends_with_these(
        &does,
        vec![("some.dll", its.file())],
        0,
        "rounds that are left",
    )
}
/// `filled.dll` has 1 MiB, and this one needs it through another one. So 2,000 rounds work only if all three go each time. After the last round nobody finds it.
#[test]
fn a_library_goes_with_those_that_it_needed() {
    let (top, between) = (
        [ENTERS, Does::Counts, LEAVES],
        [ENTERS, Does::Counts, LEAVES],
    );
    let does = [
        Does::Table,
        Does::First("top.dll"),
        Does::Raw(again_and_again_and_looks()),
        Does::First("filled.dll"),
        FINDS,
        PLACE_IS_FIRST,
        EXITS,
    ];
    let files = vec![
        (
            "top.dll",
            with_entry(&[("between.dll", &[SAYS])], &top).file(),
        ),
        (
            "between.dll",
            with_entry(&[("filled.dll", &[SAYS])], &between).file(),
        ),
        ("filled.dll", with_entry(&[], &filled(1 << 20)).file()),
    ];
    ends_with_these(&does, files, 0, "rounds that are left, or where it is")
}
// 2,000 times: loads it, and nobody gives it.
code!(
    never_there,
    "sub rsp, 0x28",
    "mov rsi, rcx",
    "mov edi, 2000",
    "2: mov rcx, rsi",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "test rax, rax",
    "jnz 3f",
    "dec edi",
    "jnz 2b",
    "jmp 4f",
    "3: mov ecx, edi",
    "call [r15 + 24]",
    "4:",
);
/// A library whose load fails has read another one of 1 MiB already, 2,000 times. Neither of them is there afterwards, nor its memory.
#[test]
fn a_load_that_fails_leaves_nothing() {
    for (whose, what) in [
        ("kernel32.dll", "a function isn't there"),
        ("nobody.dll", "a library isn't there"),
    ] {
        let wants: [(&str, &[Wants]); 2] = [("filled.dll", &[SAYS]), (whose, &[SAYS])];
        let does = [
            Does::Table,
            Does::First("fails.dll"),
            Does::Raw(never_there()),
            Does::First("filled.dll"),
            FINDS,
            PLACE_IS_FIRST,
            EXITS,
        ];
        let files = vec![
            ("fails.dll", with_entry(&wants, COUNTS).file()),
            ("filled.dll", with_entry(&[], &filled(1 << 20)).file()),
        ];
        ends_with_these(&does, files, 0, what)
    }
}

// Loads it, and asks whose its memory is. Then it wants to take a page there, and to give all of it back, and loses it as libraries go. It ends with the first thing that isn't so.
code!(
    asks_whose_it_is,
    "sub rsp, 0x58",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "mov rbx, rax",
    "mov edi, 1",
    "test rax, rax",
    "jz 9f",
    "call 5f",
    // `MEM_COMMIT`, `PAGE_EXECUTE_READWRITE` and `MEM_IMAGE`.
    "mov edi, 2",
    "cmp dword ptr [rsp + 0x40], 0x1000",
    "jne 9f",
    "mov edi, 3",
    "cmp dword ptr [rsp + 0x48], 0x1000000",
    "jne 9f",
    "mov rcx, rbx",
    "mov edx, 1",
    "mov r8d, 0x1000",
    "mov r9d, 4",
    "call [r15 + 120]",
    "mov edi, 4",
    "test rax, rax",
    "jnz 9f",
    "call [r15 + 16]",
    "mov edi, 5",
    "cmp eax, 5",
    "jne 9f",
    "mov rcx, rbx",
    "xor edx, edx",
    "mov r8d, 0x8000",
    "call [r15 + 128]",
    "mov edi, 6",
    "test eax, eax",
    "jnz 9f",
    "mov rcx, rbx",
    "call [r15 + 40]",
    "mov edi, 7",
    "test eax, eax",
    "jz 9f",
    "call 5f",
    // `MEM_FREE`.
    "mov edi, 8",
    "cmp dword ptr [rsp + 0x40], 0x10000",
    "jne 9f",
    "xor edi, edi",
    "9: mov ecx, edi",
    "call [r15 + 24]",
    "5: mov rcx, rbx",
    "lea rdx, [rsp + 0x28]",
    "mov r8d, 48",
    "sub rsp, 0x28",
    "call [r15 + 112]",
    "add rsp, 0x28",
    "ret",
);
/// As of the program's own file (`memory_pages.json`).
#[test]
fn a_late_library_is_an_image() {
    let does = [
        Does::Table,
        Does::First("late.dll"),
        Does::Raw(asks_whose_it_is()),
    ];
    ends_with(&does, 0, "whose memory it is")
}

// Our kernel takes back what a late library has, and nothing else that it has given: not the program's own file, not `ntdll.dll`, not memory of the program's own, nothing from its middle, and
// nothing twice. It ends with the first thing that isn't so.
code!(
    gives_images_back,
    "sub rsp, 0x28",
    "xor ecx, ecx",
    "call [r15 + 32]",
    "mov edi, 1",
    "mov r10, rax",
    "call 5f",
    "cmp eax, 0xc000001a",
    "jne 9f",
    "lea rcx, [rip + 8f]",
    "call [r15 + 32]",
    "mov edi, 2",
    "mov r10, rax",
    "call 5f",
    "cmp eax, 0xc000001a",
    "jne 9f",
    "xor ecx, ecx",
    "mov edx, 1",
    "mov r8d, 0x3000",
    "mov r9d, 4",
    "call [r15 + 120]",
    "mov edi, 3",
    "mov r10, rax",
    "call 5f",
    "cmp eax, 0xc000001a",
    "jne 9f",
    "call 6f",
    "mov edi, 4",
    "test eax, eax",
    "jnz 9f",
    "lea r10, [rbx + 0x1000]",
    "call 5f",
    "cmp eax, 0xc000009f",
    "jne 9f",
    "mov edi, 5",
    "lea r10, [rbx + 1]",
    "call 5f",
    "cmp eax, 0xc000009f",
    "jne 9f",
    "mov edi, 6",
    "mov r10, rbx",
    "call 5f",
    "test eax, eax",
    "jnz 9f",
    "mov edi, 7",
    "mov r10, rbx",
    "call 5f",
    "test eax, eax",
    "jz 9f",
    // Nobody gets an image without a byte.
    "mov edi, 8",
    "xor r10d, r10d",
    "call 7f",
    "test eax, eax",
    "jz 9f",
    "xor edi, edi",
    "9: mov ecx, edi",
    "call [r15 + 24]",
    // `FreesImage`, and then `TakesImage` with 70,001 bytes.
    "5: mov eax, 99",
    "syscall",
    "ret",
    "6: mov r10d, 70001",
    // Anywhere.
    "7: xor edx, edx",
    // For a library.
    "xor r8d, r8d",
    "mov eax, 98",
    "syscall",
    "mov rbx, rdx",
    "ret",
    "8: .asciz \"ntdll.dll\"",
);
#[test]
fn only_a_late_library_goes() {
    let does = [Does::Table, Does::Raw(gives_images_back())];
    let own = program(&[("KERNEL32.dll", &NAMES)], &does).file();
    files_end_both_ways(files(own), 0, "an image that was there from the start")
}

// 1,000 times: takes 70,001 bytes for an image, writes to its first and its last page, and gives it back. Then it asks how much memory is free, and does all of that once more. It ends with 0 if
// the answer is the same. It keeps one more, and nobody has read all of its bytes by then.
code!(
    takes_and_gives_images,
    "sub rsp, 0x28",
    "mov edi, 2",
    "1: mov esi, 1000",
    "2: call 6f",
    "jnz 8f",
    "mov r10, rbx",
    "mov eax, 99",
    "syscall",
    "test eax, eax",
    "jnz 8f",
    "dec esi",
    "jnz 2b",
    // `TellsFreeMemory`.
    "mov eax, 58",
    "syscall",
    "dec edi",
    "jz 3f",
    "mov r14, r8",
    "jmp 1b",
    "3: mov ecx, 1",
    "cmp r14, r8",
    "jne 9f",
    "call 6f",
    "jnz 8f",
    "xor ecx, ecx",
    "9: call [r15 + 24]",
    "8: mov ecx, 2",
    "jmp 9b",
    "6: mov r10d, 70001",
    // Anywhere.
    "xor edx, edx",
    // For a library.
    "xor r8d, r8d",
    "mov eax, 98",
    "syscall",
    "mov rbx, rdx",
    "test eax, eax",
    "jnz 7f",
    "mov byte ptr [rbx], 1",
    "mov byte ptr [rbx + 70000], 1",
    "xor eax, eax",
    "7: ret",
);
/// After 2,000 rounds as much is free as after 1,000, and the machine has nothing left at the end.
#[test]
fn an_image_costs_nothing_once_it_has_gone() {
    let does = [Does::Table, Does::Raw(takes_and_gives_images())];
    ends_with(&does, 0, "1: less memory is free, 2: a call has failed")
}

// 1,000 times: it can't load the library, and the reason is the one in `r14d`.
code!(
    fails_again_and_again,
    "sub rsp, 0x28",
    "mov rsi, rcx",
    "mov edi, 1000",
    "2: mov rcx, rsi",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "test rax, rax",
    "jnz 3f",
    "call [r15 + 16]",
    "cmp eax, r14d",
    "jne 3f",
    "dec edi",
    "jnz 2b",
    "3: mov ecx, edi",
    "call [r15 + 24]",
);
/// All bytes of these lie in their places before anybody knows that something is wrong. Each has a megabyte, and the machine hasn't room for a thousand.
#[test]
fn a_library_that_fails_late_leaves_nothing() {
    let filled = filled(1 << 20);
    let large = |wants: &[(&'static str, &[Wants])]| with_entry(wants, &filled).file();
    let mut hits_itself = large(&[]);
    // "Base Relocation Table": it begins with a page, and its first entry is 8 bytes behind that. Both together now mean the table itself.
    let heads = PeHeaders::parse_as(&hits_itself, Wanted::Library).expect("its heads");
    let table = heads.data_directory(5).expect("a table").virtual_address.0;
    let at = (heads.optional.size_of_headers + table - 0x1000) as usize;
    let itself = 0xa000 | (table & 0xfff) as u16;
    hits_itself[at..at + 4].copy_from_slice(bytes_of(&(table & !0xfff)));
    hits_itself[at + 8..at + 10].copy_from_slice(bytes_of(&itself));
    for (file, error, why) in [
        (large(&[("nobody.dll", &[SAYS])]), 126u32, "a library"),
        (large(&[("kernel32.dll", &[SAYS])]), 127, "a function"),
        (hits_itself, 193, "a table that changes itself"),
    ] {
        let does = [
            Does::Table,
            Does::First("bad.dll"),
            made([&[0x41, 0xbe][..], bytes_of(&error)].concat()),
            Does::Raw(fails_again_and_again()),
        ];
        ends_with_these(&does, vec![("bad.dll", file)], 0, why)
    }
}

/// Its bytes go from the file straight to where they lie. The machine has room for them once, and not twice.
#[test]
fn a_library_needs_its_memory_once() {
    const LEN: usize = 40 << 20;
    let large = with_entry(&[], &filled(LEN)).file();
    let does = [
        ENTERS,
        Does::First("large.dll"),
        NOTHING_MORE,
        LOADS,
        PLACE_IS_FIRST,
        FREES,
        ANSWER_IS_FIRST,
        EXITS,
    ];
    let mut files = files(program(&[("KERNEL32.dll", &NAMES)], &does).file());
    files.file("app/large.dll", large).expect("a name");
    alone(move || {
        let machine = machine_with(2, 2 * LEN as u64);
        let program = Program::from_files(AT, &files).expect("it can start");
        let told = Parameters {
            path: AT.into(),
            ..Parameters::default()
        };
        let end = run(&machine, program.launch(&told).expect("it can start")).end;
        assert_eq!((end.how, end.code), (How::Exited, 1), "it can't be loaded");
        nothing_is_left(machine);
    })
}

// Loads it, asks for it with the flags in `r14d`, frees it as often as `edi` says, and ends with whether it's there.
code!(
    asks_with_flags,
    "sub rsp, 0x28",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "mov rbx, rax",
    "mov ecx, r14d",
    "lea rdx, [rip + 8f]",
    "lea r8, [rsp + 0x20]",
    "call [r15 + 80]",
    "cmp [rsp + 0x20], rbx",
    "mov ecx, 5",
    "jne 9f",
    "2: mov rcx, rbx",
    "call [r15 + 40]",
    "dec edi",
    "jnz 2b",
    "lea rcx, [rip + 7f]",
    "call [r15 + 32]",
    "xor ecx, ecx",
    "test rax, rax",
    "setnz cl",
    "9: call [r15 + 24]",
    "7: .asciz \"late\"",
    ".balign 2",
    "8: .short 'l', 'a', 't', 'e', 0",
);
/// `GetModuleHandleExW` counts as a load, or pins the library for good, or changes nothing (`late_libraries.json`).
#[test]
fn a_question_can_count_or_pin() {
    const COUNTS_TOO: u8 = 0;
    const PINS: u8 = 1;
    const ONLY_ASKS: u8 = 2;
    for (flags, frees, is_there) in [
        (COUNTS_TOO, 1, 1),
        (COUNTS_TOO, 2, 0),
        (PINS, 3, 1),
        (ONLY_ASKS, 1, 0),
    ] {
        // `mov r14d, flags`, `mov edi, frees`.
        let both = made(vec![0x41, 0xbe, flags, 0, 0, 0, 0xbf, frees, 0, 0, 0]);
        let does = [
            both,
            Does::Table,
            Does::First("late"),
            Does::Raw(asks_with_flags()),
        ];
        ends_with(&does, is_there, &format!("flags {flags}, {frees} frees"))
    }
}

/// A `DllMain` that does something else than to say yes. What the program's load comes to, and its error.
#[test]
fn a_library_begins_badly() {
    let begins = |does: &'static [u8]| {
        let past = [0x83, 0xfe, 1, 0x75, does.len() as u8];
        that_hears(&[made([&past[..], does].concat())])
    };
    let does = |name| {
        [
            ENTERS,
            Does::First(name),
            NOTHING_MORE,
            LOADS,
            LAST_ERROR,
            ANSWER_IS_FIRST,
            EXITS,
        ]
    };
    // `cmp edx, 1`, `jne`, `ud2`, `ret`. It takes nothing from the stack, so it needs no list of its functions.
    let fails = &[Does::Raw(&[0x83, 0xfa, 1, 0x75, 2, 0x0f, 0x0b, 0xc3])];
    let fails = vec![("fails.dll", with_entry(&[], fails).file())];
    ends_with_these(&does("fails.dll"), fails, 1114, "an exception is a no");
    // `mov ecx, 33`, `call [r15 + 24]`.
    let exits = begins(&[0xb9, 33, 0, 0, 0, 0x41, 0xff, 0x57, 0x18]);
    ends_with_these(
        &does("exits.dll"),
        vec![("exits.dll", exits)],
        33,
        "it ends the program",
    );
    // Its own name again. It gets itself, and its handle is where it lies. Otherwise the program ends with 0.
    let itself = [
        Does::Raw(&[0x83, 0xfe, 1, 0x75, 7 + 5 + 6 + 3 + 2 + 2 + 4]),
        Does::First("itself.dll"),
        NOTHING_MORE,
        LOADS,
        Does::Raw(&[
            0x48, 0x85, 0xc0, 0x75, 6, 0x31, 0xc9, 0x41, 0xff, 0x57, 0x18,
        ]),
    ];
    let itself = vec![("itself.dll", that_hears(&itself))];
    let does = [
        ENTERS,
        Does::First("itself.dll"),
        NOTHING_MORE,
        LOADS,
        // `test rax, rax`, `setnz cl`, `movzx ecx, cl`.
        Does::Raw(&[0x48, 0x85, 0xc0, 0x0f, 0x95, 0xc1, 0x0f, 0xb6, 0xc9]),
        EXITS,
    ];
    ends_with_these(&does, itself, 1, "it loads itself")
}
// It loads itself as it begins, gives the program that handle, and says no. At its end it counts.
code!(
    keeps_itself_and_says_no,
    "cmp esi, 1",
    "jne 2f",
    "lea rcx, [rip + 7f]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "mov [rbx + 8], rax",
    "xor eax, eax",
    "jmp 3f",
    "2: inc dword ptr [rbx]",
    "mov eax, 1",
    "3: add rsp, 0x20",
    "pop r15",
    "pop rsi",
    "pop rbx",
    "ret",
    "7: .asciz \"keeps.dll\"",
);
// The load fails with 1114, and the library has no name any more. It hears its end when its own handle is freed, and only once. It ends with 0, or with the number of what went wrong.
code!(
    frees_what_said_no,
    "lea rcx, [rip + 7f]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "mov esi, 1",
    "test rax, rax",
    "jnz 9f",
    "call [r15 + 16]",
    "mov esi, 2",
    "cmp eax, 1114",
    "jne 9f",
    "mov esi, 3",
    "cmp dword ptr [rbx], 0",
    "jne 9f",
    "lea rcx, [rip + 7f]",
    "call [r15 + 32]",
    "mov esi, 4",
    "test rax, rax",
    "jnz 9f",
    "mov rcx, [rbx + 8]",
    "call [r15 + 40]",
    "mov esi, 5",
    "test eax, eax",
    "jz 9f",
    "mov esi, 6",
    "cmp dword ptr [rbx], 1",
    "jne 9f",
    "mov rcx, [rbx + 8]",
    "call [r15 + 40]",
    "mov esi, 7",
    "test eax, eax",
    "jnz 9f",
    "xor esi, esi",
    "9: mov ecx, esi",
    "call [r15 + 24]",
    "7: .asciz \"keeps.dll\"",
);
/// Windows says so of a library that another one loads as it begins (`late_orders.json`). Here it's the library itself.
#[test]
fn a_handle_from_the_inside_is_good_after_a_no() {
    let library = that_hears(&[Does::Raw(keeps_itself_and_says_no())]);
    let [table, count] = its_count();
    let does = [
        ENTERS,
        Does::Table,
        table,
        count,
        Does::Raw(frees_what_said_no()),
    ];
    ends_with_these(&does, vec![("keeps.dll", library)], 0, "what went wrong");
}
// Waits for the thread that loads `gone.dll`. Then another library loads as ever, and nobody finds the first one after that.
code!(
    goes_on_after_it,
    "mov rcx, rbx",
    "mov edx, -1",
    "call [r15 + 56]",
    "lea rcx, [rip + 8f]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "mov ecx, 2",
    "test rax, rax",
    "jz 9f",
    "lea rcx, [rip + 7f]",
    "call [r15 + 32]",
    "xor ecx, ecx",
    "test rax, rax",
    "setnz cl",
    "9: call [r15 + 24]",
    "7: .asciz \"gone\"",
    "8: .asciz \"late\"",
);
/// A `DllMain` ends its own thread. The lock goes on to the next one.
#[test]
fn a_library_ends_the_thread_that_loads_it() {
    // `cmp esi, 1`, `jne`, `mov ecx, 5`, `call [r15 + 64]`.
    let gone = that_hears(&[Does::Raw(&[
        0x83, 0xfe, 1, 0x75, 9, 0xb9, 5, 0, 0, 0, 0x41, 0xff, 0x57, 0x40,
    ])]);
    let does = [
        Does::Raw(&[0x48, 0x83, 0xec, 0x08]),
        Does::Table,
        Does::First("gone.dll"),
        Does::Raw(loads_and_waits()),
        Does::Raw(goes_on_after_it()),
    ];
    ends_with_these(&does, vec![("gone.dll", gone)], 0, "what went wrong")
}

/// The program's file as a library, for "IMAGE_FILE_DLL". Whoever loads it runs the program as a `DllMain`.
fn as_a_library(mut file: Vec<u8>) -> Vec<u8> {
    let head = usize::from(file[0x3c]) + 256 * usize::from(file[0x3d]);
    file[head + 23] |= 0x20;
    file
}
/// These programs raise exceptions, unwind frames and call their handlers, and say what they see. Loaded late as a library, each says the very same as on Windows. So the unwinder knows a
/// late library's functions.
///
/// Only what `r15` has outside of these programs' own frames isn't compared. They use its lowest byte alone there, and the rest is from whoever has called them: nothing at a program's
/// start, and whatever our loader has there for a library.
#[test]
fn an_exception_goes_through_a_late_library() {
    for (name, kept) in [
        ("unwinding", UNWINDING),
        ("left_twice", LEFT_TWICE),
        ("calls_first", CALLS_FIRST),
    ] {
        let file = root().join("tests/oracle/receipts").join(name);
        let theirs = OracleReceipt::from_file(file.with_extension("json")).expect("a recording");
        let theirs = theirs.decode_stdout().expect("what Windows wrote");
        let does = [ENTERS, Does::First("it"), NOTHING_MORE, LOADS];
        let mut files = files(program(&[("KERNEL32.dll", &NAMES)], &does).file());
        files
            .file("app/it.dll", as_a_library(kept.read()))
            .expect("a name");
        alone(move || {
            let machine = machine(2);
            let program = Program::from_files(AT, &files).expect("it can start");
            let told = Parameters {
                path: AT.into(),
                ..Parameters::default()
            };
            let its = run(&machine, program.launch(&told).expect("it can start"));
            let without_ours = |said: &[u8]| -> Vec<String> {
                let said = String::from_utf8_lossy(said).into_owned();
                let lines = said
                    .split("\r\n")
                    .map(|line| match line.split_once(" r15 ") {
                        Some((before, _)) if before.contains("registers: in elsewhere") => before,
                        _ => line,
                    });
                lines.map(str::to_owned).collect()
            };
            let ours = without_ours(&its.stdout.bytes);
            assert_eq!(ours, without_ours(&theirs), "{name}");
            nothing_is_left(machine);
        })
    }
}
// `rcx` is the library's name, and `r14` and `r13` where a function of it and its entry are in the image. 0 if the entry is found while the library is there, and none after its free.
code!(
    asks_before_and_after,
    "sub rsp, 0x28",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "mov rbx, rax",
    "lea rcx, [rbx + r14]",
    "lea rdx, [rsp + 0x20]",
    "xor r8d, r8d",
    "call [r15 + 88]",
    "mov ecx, 1",
    "add r13, rbx",
    "cmp rax, r13",
    "jne 9f",
    "mov ecx, 2",
    "cmp [rsp + 0x20], rbx",
    "jne 9f",
    "mov rcx, rbx",
    "call [r15 + 40]",
    "lea rcx, [rbx + r14]",
    "lea rdx, [rsp + 0x20]",
    "xor r8d, r8d",
    "call [r15 + 88]",
    "xor ecx, ecx",
    "test rax, rax",
    "setnz cl",
    "lea ecx, [rcx + 2 * rcx]",
    "9: call [r15 + 24]",
);
/// An address in a library that has gone means "no function here", and nobody falls over.
#[test]
fn a_library_that_has_gone_has_no_functions() {
    let mut file = as_a_library(UNWINDING.read());
    let heads = PeHeaders::parse_as(&file, Wanted::Library).expect("its heads");
    // "Exception Table": the first entry begins with where its function is.
    let table = heads
        .data_directory(3)
        .expect("it has functions")
        .virtual_address;
    let section = heads.sections.iter().find(|its| its.name == ".pdata");
    let at = section.expect("it's the section").pointer_to_raw_data as usize;
    let function = Cursor::starting(&file, at)
        .and_then(|mut its| its.take::<u32>())
        .expect("its first entry");
    // Without an entry point nothing of it runs.
    let head = usize::from(file[0x3c]) + 256 * usize::from(file[0x3d]);
    file[head + 40..head + 44].fill(0);
    let number = |mov: [u8; 2], its: u32| made([&mov[..], bytes_of(&its)].concat());
    let does = [
        number([0x41, 0xbe], function),
        number([0x41, 0xbd], table.0),
        Does::Table,
        Does::First("it.dll"),
        Does::Raw(asks_before_and_after()),
    ];
    ends_with_these(&does, vec![("it.dll", file)], 0, "what went wrong")
}
// The second thread asks for a function that isn't there, again and again, and reads all names for that. The word at `rbx` says how often. The first one loads the library, waits until the
// other one has read in it once and is at it again, and frees it. That's twenty times.
code!(
    asks_and_frees,
    "push rbx",
    "push r15",
    "mov r9, rsp",
    "sub rsp, 0x30",
    "xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 10f]",
    "mov [rsp + 0x20], rdx",
    "mov [rsp + 0x28], rdx",
    "call [r15 + 48]",
    "mov r12, rax",
    "mov edi, 20",
    "2: lea rcx, [rip + 40f]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "mov ecx, 1",
    "test rax, rax",
    "jz 9f",
    "mov rsi, rax",
    "mov ecx, [rbx]",
    "3: pause",
    "cmp [rbx], ecx",
    "je 3b",
    "mov rcx, rsi",
    "call [r15 + 40]",
    "mov ecx, 2",
    "test eax, eax",
    "jz 9f",
    // Its end has noted 1 there.
    "mov ecx, 3",
    "cmp dword ptr [rbx + 8], 1",
    "jne 9f",
    "mov dword ptr [rbx + 8], 0",
    "dec edi",
    "jnz 2b",
    "mov dword ptr [rbx + 4], 1",
    "mov rcx, r12",
    "mov edx, -1",
    "call [r15 + 56]",
    "xor ecx, ecx",
    "9: call [r15 + 24]",
    "10: sub rsp, 0x28",
    "mov r15, [rcx]",
    "mov rbx, [rcx + 8]",
    "11: lea rcx, [rip + 40f]",
    "call [r15 + 32]",
    "test rax, rax",
    "jz 12f",
    "mov rcx, rax",
    "lea rdx, [rip + 41f]",
    "call [r15 + 8]",
    "inc dword ptr [rbx]",
    "12: cmp dword ptr [rbx + 4], 0",
    "je 11b",
    "xor eax, eax",
    "add rsp, 0x28",
    "ret",
    "40: .asciz \"many.dll\"",
    "41: .asciz \"sayt\"",
);
// It notes its end.
code!(
    notes_its_end,
    "test esi, esi",
    "jnz 2f",
    "inc dword ptr [rbx + 8]",
    "2:",
);
// It asks for its own function by its own handle, and for itself by its name and by an address in it. Each yes is 1 as it begins, and 10 as it goes.
code!(
    asks_about_itself,
    "lea rcx, [rip]",
    "and rcx, -0x10000",
    "lea rdx, [rip + 3f]",
    "call [r15 + 8]",
    "call 5f",
    "lea rcx, [rip + 4f]",
    "call [r15 + 32]",
    "call 5f",
    "mov ecx, 6",
    "lea rdx, [rip]",
    "lea r8, [rbx + 8]",
    "call [r15 + 80]",
    "call 5f",
    "jmp 9f",
    "3: .asciz \"says\"",
    "4: .asciz \"goes.dll\"",
    "5: test rax, rax",
    "jz 6f",
    "mov eax, 1",
    "mov ecx, 10",
    "test esi, esi",
    "cmovz eax, ecx",
    "add [rbx], eax",
    "6: ret",
    "9:",
);
code!(exits_with_the_count, "mov ecx, [rbx]", "call [r15 + 24]");
/// A library's own `DllMain` still finds it while that hears of the end (`late_goes.json`).
#[test]
fn a_library_finds_itself_as_it_goes() {
    let [table, count] = its_count();
    let does = [
        ENTERS,
        Does::Table,
        table,
        count,
        Does::First("goes.dll"),
        NOTHING_MORE,
        LOADS,
        PLACE_IS_FIRST,
        FREES,
        Does::Raw(exits_with_the_count()),
    ];
    let goes = that_hears(&[Does::Raw(asks_about_itself())]);
    let why = "three yes as it begins, and three as it goes";
    ends_with_these(&does, vec![("goes.dll", goes)], 33, why)
}
// As it goes, the library says so in the word at `rbx + 8`, waits for the one at `rbx + 4`, for five seconds at most, and then for a tenth of a second. Then it notes 1.
code!(
    goes_for_a_while,
    "test esi, esi",
    "jnz 5f",
    "mov dword ptr [rbx + 8], 1",
    "mov esi, 5000",
    "2: cmp dword ptr [rbx + 4], 0",
    "jne 3f",
    // Its own thread, which can't have ended.
    "mov rcx, -2",
    "mov edx, 1",
    "call [r15 + 56]",
    "dec esi",
    "jnz 2b",
    "3: mov rcx, -2",
    "mov edx, 100",
    "call [r15 + 56]",
    "mov dword ptr [rbx], 1",
    "5:",
);
// The second thread frees the library, and the first one asks for it once it goes. It ends with the number of the first answer that is wrong.
code!(
    asks_as_it_goes,
    "sub rsp, 0x60",
    "mov ecx, 1",
    "test rax, rax",
    "jz 9f",
    "mov rsi, rax",
    "mov [rsp + 0x40], r15",
    "mov [rsp + 0x48], rax",
    "xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 10f]",
    "lea r9, [rsp + 0x40]",
    "mov [rsp + 0x20], rdx",
    "mov [rsp + 0x28], rdx",
    "call [r15 + 48]",
    "mov rdi, rax",
    "2: mov rcx, -2",
    "mov edx, 1",
    "call [r15 + 56]",
    "cmp dword ptr [rbx + 8], 0",
    "je 2b",
    // By an address, without counting: the same.
    "mov ecx, 6",
    "lea rdx, [rsi + 0x1000]",
    "lea r8, [rsp + 0x50]",
    "call [r15 + 80]",
    "mov ecx, 2",
    "test eax, eax",
    "jz 9f",
    "cmp [rsp + 0x50], rsi",
    "jne 9f",
    // Its function: 87.
    "mov rcx, rsi",
    "lea rdx, [rip + 41f]",
    "call [r15 + 8]",
    "mov ecx, 3",
    "test rax, rax",
    "jnz 9f",
    "call [r15 + 16]",
    "mov ecx, 4",
    "cmp eax, 87",
    "jne 9f",
    // One more free: yes.
    "mov rcx, rsi",
    "call [r15 + 40]",
    "mov ecx, 5",
    "test eax, eax",
    "jz 9f",
    // By an address, and it wants to count: 126.
    "mov ecx, 4",
    "lea rdx, [rsi + 0x1000]",
    "lea r8, [rsp + 0x50]",
    "call [r15 + 80]",
    "mov ecx, 6",
    "test eax, eax",
    "jnz 9f",
    "call [r15 + 16]",
    "mov ecx, 7",
    "cmp eax, 126",
    "jne 9f",
    // Nobody has waited for all that.
    "mov ecx, 8",
    "cmp dword ptr [rbx], 0",
    "jne 9f",
    // By its name: it waits, and then nobody is there.
    "mov dword ptr [rbx + 4], 1",
    "lea rcx, [rip + 40f]",
    "call [r15 + 32]",
    "mov ecx, 9",
    "test rax, rax",
    "jnz 9f",
    "call [r15 + 16]",
    "mov ecx, 10",
    "cmp eax, 126",
    "jne 9f",
    "mov ecx, 11",
    "cmp dword ptr [rbx], 1",
    "jne 9f",
    "mov rcx, rdi",
    "mov edx, -1",
    "call [r15 + 56]",
    "xor ecx, ecx",
    "9: call [r15 + 24]",
    "10: sub rsp, 0x28",
    "mov rax, [rcx]",
    "mov rcx, [rcx + 8]",
    "call [rax + 40]",
    "xor eax, eax",
    "add rsp, 0x28",
    "ret",
    "40: .asciz \"goes.dll\"",
    "41: .asciz \"says\"",
);
/// While a library goes in one thread, another one gets its answers as on Windows, and only its name has to wait (`late_goes.json`).
#[test]
fn another_thread_asks_as_a_library_goes() {
    let [table, count] = its_count();
    let does = [
        ENTERS,
        Does::Table,
        table,
        count,
        Does::First("goes.dll"),
        NOTHING_MORE,
        LOADS,
        Does::Raw(asks_as_it_goes()),
    ];
    let goes = that_hears(&[Does::Raw(goes_for_a_while())]);
    ends_with_these(
        &does,
        vec![("goes.dll", goes)],
        0,
        "the number of the answer",
    )
}
/// A thread reads a library's 60,000 names while another one frees it for the last time. The library stays until all of them are read, and the free is back only when the library has heard
/// its end.
#[test]
fn a_question_meets_the_last_free() {
    let [asks, count] = its_count();
    let hears = [
        COMES,
        Does::Table,
        asks,
        count,
        Does::Raw(notes_its_end()),
        SAYS_YES,
    ];
    let many = Small {
        more_names: 60_000,
        ..with_entry(&[("kernel32.dll", &NAMES)], &hears)
    };
    let does = [
        ENTERS,
        Does::Table,
        asks,
        count,
        Does::Raw(asks_and_frees()),
    ];
    ends_with_these(&does, vec![("many.dll", many.file())], 0, "what went wrong")
}

// As it begins it says where it lies, waits for a tenth of a second and notes 1.
code!(
    begins_for_a_while,
    "cmp esi, 1",
    "jne 2f",
    "lea rcx, [rip + 3f]",
    "call [r15 + 32]",
    "mov [rbx + 8], rax",
    // Its own thread, which can't have ended.
    "mov rcx, -2",
    "mov edx, 100",
    "call [r15 + 56]",
    "mov dword ptr [rbx], 1",
    "jmp 2f",
    "3: .asciz \"slow.dll\"",
    "2:",
);
// It waits until the library has said where it lies, and asks for its function. It ends with 1 if the library has come so far by then, and with 2 more if there is no function.
code!(
    asks_meanwhile,
    "2: mov rcx, -2",
    "mov edx, 1",
    "call [r15 + 56]",
    "mov rcx, [rbx + 8]",
    "test rcx, rcx",
    "jz 2b",
    "lea rdx, [rip + 3f]",
    "call [r15 + 8]",
    "mov ecx, [rbx]",
    "lea edx, [rcx + 2]",
    "test rax, rax",
    "cmovz ecx, edx",
    "call [r15 + 24]",
    "3: .asciz \"says\"",
);
/// Another thread asks for a function while the library begins, and hears of it once the library has begun (`late_ends.json`, "a library begins in another thread").
#[test]
fn a_question_waits_for_a_beginning() {
    let slow = that_hears(&[Does::Raw(begins_for_a_while())]);
    let [asks, count] = its_count();
    let does = [
        Does::Raw(&[0x48, 0x83, 0xec, 0x08]),
        Does::Table,
        Does::First("slow.dll"),
        Does::Raw(loads_and_waits()),
        asks,
        count,
        Does::Raw(asks_meanwhile()),
    ];
    let why = "the answer comes after the beginning";
    ends_with_these(&does, vec![("slow.dll", slow)], 1, why)
}

// As it begins it says where it lies, and waits until the program has noted 1 behind the count. After ten seconds it goes on all the same, and notes 1 itself.
code!(
    begins_until_somebody_has_asked,
    "cmp esi, 1",
    "jne 2f",
    "mov esi, 10000",
    "lea rcx, [rip + 3f]",
    "call [r15 + 32]",
    "mov [rbx + 8], rax",
    "4: cmp dword ptr [rbx + 4], 1",
    "je 2f",
    // Its own thread, which can't have ended.
    "mov rcx, -2",
    "mov edx, 1",
    "call [r15 + 56]",
    "dec esi",
    "jnz 4b",
    "mov dword ptr [rbx], 1",
    "jmp 2f",
    "3: .asciz \"slow.dll\"",
    "2:",
);
// It waits until the library has said where it lies. Then it asks for that one by its name, and for the function of one that has begun long since, which is another late one's. It ends with 0, or with 1 if
// that waited, and with 2 or 4 more if there was no answer.
code!(
    asks_for_others_meanwhile,
    "2: mov rcx, -2",
    "mov edx, 1",
    "call [r15 + 56]",
    "mov rsi, [rbx + 8]",
    "test rsi, rsi",
    "jz 2b",
    "xor edi, edi",
    "lea rcx, [rip + 3f]",
    "call [r15 + 32]",
    "cmp rax, rsi",
    "setne dil",
    "add edi, edi",
    "lea rcx, [rip + 4f]",
    "call [r15 + 32]",
    "mov rcx, rax",
    "lea rdx, [rip + 5f]",
    "call [r15 + 8]",
    "test rax, rax",
    "jnz 6f",
    "or edi, 4",
    "6: mov ecx, [rbx]",
    "mov dword ptr [rbx + 4], 1",
    "or ecx, edi",
    "call [r15 + 24]",
    "3: .asciz \"slow.dll\"",
    "4: .asciz \"front.dll\"",
    "5: .asciz \"says\"",
);
/// `late_ends.json`, "a library begins in another thread": a handle by its name, and the functions of other libraries, come while it begins.
#[test]
fn only_the_library_itself_is_waited_for() {
    let slow = that_hears(&[Does::Raw(begins_until_somebody_has_asked())]);
    let front = Small {
        offers: small::Offers::Elsewhere("says", "late.says"),
        ..with_entry(&[], COUNTS)
    };
    let [asks, count] = its_count();
    let does = [
        ENTERS,
        Does::First("late.dll"),
        NOTHING_MORE,
        LOADS,
        Does::First("front.dll"),
        NOTHING_MORE,
        LOADS,
        Does::Table,
        Does::First("slow.dll"),
        Does::Raw(loads_and_waits()),
        asks,
        count,
        Does::Raw(asks_for_others_meanwhile()),
    ];
    let both = vec![("slow.dll", slow), ("front.dll", front.file())];
    ends_with_these(&does, both, 0, "nobody waits for another one")
}

// As the program ends, it frees `two.dll` and loads it again, and then loads one that nobody has loaded.
code!(
    frees_and_loads,
    "test esi, esi",
    "jnz 9f",
    "lea rcx, [rip + 2f]",
    "call [r15 + 32]",
    "mov rsi, rax",
    "mov rcx, rax",
    "call [r15 + 40]",
    "cmp eax, 1",
    "jne 8f",
    "lea rcx, [rip + 2f]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "cmp rax, rsi",
    "jne 8f",
    "lea rcx, [rip + 3f]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "test rax, rax",
    "jnz 9f",
    "8: mov dword ptr [rbx], 0xbad",
    "jmp 9f",
    "2: .asciz \"two.dll\"",
    "3: .asciz \"new.dll\"",
    "9:",
);
/// `late_ends.json`, "at the end, p frees q and loads it again" and "p loads a new one". The digits are the reasons, 4 more for each further library: three begin, two of them hear of the end, the new one begins, and
/// the first one hears of the end.
#[test]
fn nothing_goes_at_the_end() {
    // `shl dword [rbx], 4`, `lea eax, [rsi + more]`, `or [rbx], eax`.
    let notes = |more| made(vec![0xc1, 0x23, 4, 0x8d, 0x46, more, 0x09, 0x03]);
    let load = |name| [Does::First(name), NOTHING_MORE, LOADS];
    let does = [
        &[ENTERS][..],
        &load("first.dll"),
        &load("one.dll"),
        &load("two.dll"),
        &[Does::Raw(&[0x31, 0xc9]), EXITS],
    ]
    .concat();
    let all = vec![
        (
            "first.dll",
            that_hears(&[notes(0), Does::Raw(ends_with_the_count())]),
        ),
        (
            "one.dll",
            that_hears(&[notes(4), Does::Raw(frees_and_loads())]),
        ),
        ("two.dll", that_hears(&[notes(8)])),
        ("new.dll", that_hears(&[notes(12)])),
    ];
    ends_with_these(&does, all, 0x159_84d0, "who hears what")
}

/// As [`COMES`], and `esi` has 8 times the third argument too: `lea esi, [rdx + 8 * r8]`.
const COMES_WITH_ITS_THIRD: Does = Does::Raw(&[
    0x53, 0x56, 0x41, 0x57, 0x48, 0x83, 0xec, 0x20, 0x42, 0x8d, 0x34, 0xc2,
]);
// If the program ends, that's its code: `mov edx, [rbx]`, and `TerminateProcess`.
code!(
    ends_with_the_count,
    "test esi, 3",
    "jnz 2f",
    "mov edx, [rbx]",
    "mov rcx, -1",
    "call [r15 + 72]",
    "2:",
);
/// "The program ends with libraries that it has loaded" (`late_libraries.json`): the third argument is 1 then, and 0 as it begins.
#[test]
fn a_library_hears_that_the_program_ends() {
    // `shl dword [rbx], 4`, `or [rbx], esi`.
    let notes = made(vec![0xc1, 0x23, 4, 0x09, 0x33]);
    let does = [notes, Does::Raw(ends_with_the_count())];
    let its = that_hears_of(COMES_WITH_ITS_THIRD, its_count(), &does);
    let loads = [ENTERS, Does::First("its.dll"), NOTHING_MORE, LOADS];
    let exits = [Does::Raw(&[0x31, 0xc9]), EXITS];
    let does = [&loads[..], &exits].concat();
    ends_with_these(
        &does,
        vec![("its.dll", its)],
        0x18,
        "it begins, and it ends",
    )
}
/// The last thread ends, and nobody has asked for the end of the program. It hears of it all the same, and its own code counts.
#[test]
fn a_library_hears_that_nobody_is_left() {
    let ends = made(vec![0xc7, 0x03, 60, 0, 0, 0]);
    let its = that_hears(&[ends, Does::Raw(ends_with_the_count())]);
    let does = [
        ENTERS,
        Does::First("its.dll"),
        NOTHING_MORE,
        LOADS,
        Does::Raw(&[0x31, 0xc9]),
        Does::Calls(8),
    ];
    ends_with_these(&does, vec![("its.dll", its)], 60, "it hears of the end")
}
/// One library from the start and a late one. Whoever is there from the start hears first that something begins, and last that it ends. Nobody has asked Windows about both together
/// (`docs/windows.md`). The digits are the reasons, and 4 more for the one from the start.
#[test]
fn late_libraries_are_behind_the_others() {
    let place = its_count_behind(NAMES.len() + 2);
    // `shl dword [rbx], 3`, `lea eax, [rsi + more]`, `or [rbx], eax`.
    let notes = |more| made(vec![0xc1, 0x23, 3, 0x8d, 0x46, more, 0x09, 0x03]);
    let late = that_hears_of(COMES, place, &[notes(0)]);
    let first = that_hears_of(COMES, place, &[notes(4), Does::Raw(ends_with_the_count())]);
    let [asks, count] = place;
    let does = [
        ENTERS,
        Does::Table,
        Does::First("other.dll"),
        NOTHING_MORE,
        LOADS,
        asks,
        count,
        Does::Raw(begins_and_ends_a_thread()),
    ];
    let own = program(&[("KERNEL32.dll", &NAMES), ("first.dll", &[SAYS])], &does);
    let mut files = files(own.file());
    for (name, file) in [("app/first.dll", first), ("app/other.dll", late)] {
        files.file(name, file).expect("a name")
    }
    files_end_with(files, 0o5162_3704, "the reasons, one after the other")
}
/// One library says that its function is another one's, and both came late.
#[test]
fn a_function_can_be_another_late_librarys() {
    let front = Small {
        offers: small::Offers::Elsewhere("says", "late.says"),
        ..with_entry(&[], COUNTS)
    };
    let does = [
        ENTERS,
        Does::First("late.dll"),
        NOTHING_MORE,
        LOADS,
        Does::First("front.dll"),
        NOTHING_MORE,
        LOADS,
        PLACE_IS_FIRST,
        Does::Second("says"),
        FINDS_FUNCTION,
        CALLS_ANSWER,
        ANSWER_IS_FIRST,
        EXITS,
    ];
    ends_with_these(
        &does,
        vec![("front.dll", front.file())],
        2,
        "it's the other one's",
    )
}
/// Where a file of [`small`] says where its list of delayed imports lies.
const WHERE_DELAYED: core::ops::Range<usize> = 0x130..0x134;
/// Windows never looks at a list of delayed imports (`late_delayed.json`). So nobody misses the library that it names, and the list may lie nowhere.
#[test]
fn delayed_imports_are_nobodys_matter() {
    let names_nobody = Small {
        has_delayed: true,
        ..with_entry(&[], COUNTS)
    };
    let names_nobody = names_nobody.file();
    let mut lies_nowhere = names_nobody.clone();
    lies_nowhere[WHERE_DELAYED].copy_from_slice(bytes_of(&0x0100_0000u32));
    let does = [
        ENTERS,
        Does::First("its.dll"),
        NOTHING_MORE,
        LOADS,
        PLACE_IS_FIRST,
        Does::Second("says"),
        FINDS_FUNCTION,
        CALLS_ANSWER,
        ANSWER_IS_FIRST,
        EXITS,
    ];
    for (its, why) in [
        (names_nobody, "no library has that name"),
        (lies_nowhere, "the list lies nowhere"),
    ] {
        ends_with_these(&does, vec![("its.dll", its)], 2, why)
    }
}
/// Node's addons ask the program that loads them for its functions: in a list of imports, or later by its handle, as the code behind a delayed import does (`late_delayed.json`).
#[test]
fn a_late_library_finds_the_programs_functions() {
    // Its first import is `kernel32.dll`'s in both, so the places are the same.
    let from_the_list = with_entry(
        &[("p.exe", &[Wants::Name("tells")])],
        &[ENTERS, Does::Calls(0), LEAVES],
    );
    let by_the_handle = Small {
        has_delayed: true,
        ..with_entry(
            &[(
                "kernel32.dll",
                &[
                    Wants::Name("GetModuleHandleA"),
                    Wants::Name("GetProcAddress"),
                ],
            )],
            &[
                ENTERS,
                Does::Raw(&[0x31, 0xc9]),
                Does::Calls(0),
                PLACE_IS_FIRST,
                Does::Second("tells"),
                Does::Calls(1),
                CALLS_ANSWER,
                LEAVES,
            ],
        )
    };
    for (its, why) in [
        (from_the_list, "a list of imports names the program"),
        (by_the_handle, "it asks by the program's handle"),
    ] {
        // `tells` is the program's first instruction too. It gives back 77 if somebody has come this far already, and that's how it's told from the beginning.
        let mut does = vec![Does::Raw(tells())];
        does.extend([
            ENTERS,
            Does::First("its.dll"),
            NOTHING_MORE,
            LOADS,
            PLACE_IS_FIRST,
            Does::Second("says"),
            FINDS_FUNCTION,
            CALLS_ANSWER,
            ANSWER_IS_FIRST,
            EXITS,
        ]);
        let own = Small {
            offers: small::Offers::Name("tells"),
            ..program(&[("KERNEL32.dll", &NAMES)], &does)
        };
        let mut files = files(own.file());
        files.file("app/its.dll", its.file()).expect("a name");
        files_end_with(files, 77, why)
    }
}
// It ends with the number of the first answer that is wrong.
code!(
    loads_itself,
    "xor ecx, ecx",
    "call [r15 + 32]",
    "mov rdi, rax",
    "mov ebx, 1",
    "lea rcx, [rip + 40f]",
    "call 5f",
    "lea rcx, [rip + 41f]",
    "call 5f",
    // Once more than it was loaded.
    "mov rcx, rdi",
    "call [r15 + 40]",
    "test eax, eax",
    "jz 9f",
    "xor ebx, ebx",
    "9: mov ecx, ebx",
    "call [r15 + 24]",
    // The same handle, and one free for it.
    "5: sub rsp, 0x28",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "cmp rax, rdi",
    "jne 9b",
    "inc ebx",
    "mov rcx, rax",
    "call [r15 + 40]",
    "test eax, eax",
    "jz 9b",
    "inc ebx",
    "add rsp, 0x28",
    "ret",
    "40: .asciz \"p.exe\"",
    "41: .asciz \"C:\\\\app\\\\p.exe\"",
);
/// `late_goes.json`, "the program is asked for".
#[test]
fn a_program_loads_itself() {
    let does = [ENTERS, Does::Table, Does::Raw(loads_itself())];
    ends_with(&does, 0, "the number of the answer")
}
// The first call goes on behind it. Each later one says 77.
code!(
    tells,
    "lea rax, [rip + 2f]",
    "cmp dword ptr [rax], 0",
    "jne 3f",
    "inc dword ptr [rax]",
    "jmp 4f",
    ".balign 4",
    "2: .long 0",
    "3: mov eax, 77",
    "ret",
    "4:",
);

// `rcx` is the library's name. It isn't loaded, with error 8, and in between nobody has read more than 4096 bytes.
code!(
    fails_without_a_read,
    "sub rsp, 0x98",
    "mov rsi, rcx",
    "mov rcx, -1",
    "lea rdx, [rsp + 0x20]",
    "call [r15 + 104]",
    "mov rcx, rsi",
    "xor edx, edx",
    "xor r8d, r8d",
    "call [r15]",
    "mov esi, 1",
    "test rax, rax",
    "jnz 9f",
    "call [r15 + 16]",
    "mov esi, 2",
    "cmp eax, 8",
    "jne 9f",
    "mov rcx, -1",
    "lea rdx, [rsp + 0x50]",
    "call [r15 + 104]",
    // "ReadTransferCount" is the fourth of six.
    "mov rax, [rsp + 0x50 + 24]",
    "sub rax, [rsp + 0x20 + 24]",
    "mov esi, 3",
    "cmp rax, 4096",
    "ja 9f",
    "xor esi, esi",
    "9: mov ecx, esi",
    "call [r15 + 24]",
);
/// A file that is longer than what is left of the 128 MiB is refused before anybody reads it.
#[test]
fn a_file_that_is_too_long_isnt_read() {
    let large = Small {
        len: 120 << 20,
        ..library(&[], COUNTS)
    };
    let mut long = with_entry(&[], COUNTS).file();
    long.resize(9 << 20, 0);
    let does = [
        Does::Table,
        Does::First("long.dll"),
        Does::Raw(fails_without_a_read()),
    ];
    let own = program(&[("KERNEL32.dll", &NAMES), ("large.dll", &[SAYS])], &does);
    let mut files = files(own.file());
    for (name, file) in [("app/large.dll", large.file()), ("app/long.dll", long)] {
        files.file(name, file).expect("a name")
    }
    files_end_both_ways(files, 0, "what went wrong")
}

// Which libraries it has: as many as it needs room for, then with the longest length that can be said, then with `late.dll`, and after that has gone. It ends with 77, or with the number of
// what is wrong. What lies behind the list is a number that nobody else writes.
file!(
    lists_libraries,
    [
        50 "K32EnumProcessModules",
        51 "LoadLibraryW",
        52 "FreeLibrary",
        53 "ExitProcess",
    ],
    "sub rsp, 0x848",
    "xor edx, edx",
    "xor r8d, r8d",
    "call 8f",
    "mov r12d, [rsp + 0x30]",
    "mov qword ptr [rsp + r12 + 0x40], 0x2a2a",
    "lea rdx, [rsp + 0x40]",
    "mov r8d, -1",
    "call 8f",
    "mov ebx, 1",
    "cmp [rsp + 0x30], r12d",
    "jne 7f",
    "mov ebx, 2",
    "cmp qword ptr [rsp + r12 + 0x40], 0x2a2a",
    "jne 7f",
    "lea rcx, [rip + 9f]",
    "call qword ptr [rip + 51f]",
    "mov r13, rax",
    "mov ebx, 3",
    "test rax, rax",
    "jz 7f",
    "mov qword ptr [rsp + r12 + 0x48], 0x2a2a",
    "lea rdx, [rsp + 0x40]",
    "mov r8d, -1",
    "call 8f",
    "mov ebx, 4",
    "lea eax, [r12 + 8]",
    "cmp [rsp + 0x30], eax",
    "jne 7f",
    "mov ebx, 5",
    "cmp [rsp + r12 + 0x40], r13",
    "jne 7f",
    "mov ebx, 6",
    "cmp qword ptr [rsp + r12 + 0x48], 0x2a2a",
    "jne 7f",
    "mov rcx, r13",
    "call qword ptr [rip + 52f]",
    "lea rdx, [rsp + 0x40]",
    "mov r8d, -1",
    "call 8f",
    "mov ebx, 7",
    "cmp [rsp + 0x30], r12d",
    "jne 7f",
    "mov ebx, 77",
    "7: mov ecx, ebx",
    "call qword ptr [rip + 53f]",
    "ud2",
    // Its own list. How much room that needs goes to the caller's [rsp + 0x30].
    "8: mov rcx, -1",
    "lea r9, [rsp + 0x38]",
    "sub rsp, 0x28",
    "call qword ptr [rip + 50f]",
    "add rsp, 0x28",
    "ret",
    ".balign 2",
    "9: .word 'l', 'a', 't', 'e', '.', 'd', 'l', 'l', 0",
);
/// Whatever room a program says that there is, no more is written than there are libraries. One that has come while it runs is the last one, and is gone when nobody wants it any more.
#[test]
fn a_list_of_libraries_ends_where_they_end() {
    alone(|| {
        let own = lists_libraries().to_vec();
        let program = Program::from_files(AT, &files(own)).expect("it can start");
        let told = Parameters {
            path: AT.into(),
            ..Parameters::default()
        };
        let machine = machine(1);
        let its = run(&machine, program.launch(&told).expect("it can start")).end;
        assert_eq!((its.how, its.code), (How::Exited, 77), "what is wrong");
        nothing_is_left(machine);
    })
}

// Two libraries that come late: it writes the path of each to its output, two bytes for each letter. When the first one has gone, nobody has a path there. It ends with 77, or with the last error.
file!(
    asks_for_paths,
    [
        50 "GetModuleFileNameW",
        51 "LoadLibraryW",
        52 "FreeLibrary",
        53 "ExitProcess",
        54 "GetStdHandle",
        55 "WriteFile",
        56 "GetLastError",
    ],
    "sub rsp, 0x848",
    "lea rcx, [rip + 9f]",
    "call 8f",
    "mov r12, rbx",
    "lea rcx, [rip + 5f]",
    "call 8f",
    "mov rcx, r12",
    "call qword ptr [rip + 52f]",
    "mov rcx, r12",
    "lea rdx, [rsp + 0x40]",
    "mov r8d, 300",
    "call qword ptr [rip + 50f]",
    "mov ecx, 1",
    "test eax, eax",
    "jnz 7f",
    "call qword ptr [rip + 56f]",
    "mov ecx, eax",
    "cmp eax, 126",
    "jne 7f",
    "mov ecx, 77",
    "7: call qword ptr [rip + 53f]",
    "ud2",
    // It leaves the library in RBX. The path is at the caller's [rsp + 0x40].
    "8: sub rsp, 0x38",
    "call qword ptr [rip + 51f]",
    "mov rbx, rax",
    "mov rcx, rax",
    "lea rdx, [rsp + 0x80]",
    "mov r8d, 300",
    "call qword ptr [rip + 50f]",
    "lea esi, [rax + rax]",
    "mov ecx, -11",
    "call qword ptr [rip + 54f]",
    "mov rcx, rax",
    "lea rdx, [rsp + 0x80]",
    "mov r8d, esi",
    "lea r9, [rsp + 0x30]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 55f]",
    "add rsp, 0x38",
    "ret",
    ".balign 2",
    "9: .word 'l', 'a', 't', 'e', '.', 'd', 'l', 'l', 0",
    "5: .word 'i', 'n', '_', 'w', 'i', 'n', 'd', 'o', 'w', 's', '.', 'd', 'l', 'l', 0",
);
/// A library has the path of its file, wherever that lies, for as long as it's there.
#[test]
fn a_late_library_has_the_path_of_its_file() {
    alone(|| {
        let own = asks_for_paths().to_vec();
        let program = Program::from_files(AT, &files(own)).expect("it can start");
        let told = Parameters {
            path: AT.into(),
            ..Parameters::default()
        };
        let machine = machine(1);
        let its = run(&machine, program.launch(&told).expect("it can start"));
        let mut units = Cursor::new(&its.stdout.bytes);
        let units = core::iter::from_fn(|| units.take::<u16>());
        let said = String::from_utf16(&units.collect::<Vec<_>>()).expect("a text");
        assert_eq!(
            said, r"C:\app\late.dllC:\Windows\System32\in_windows.dll",
            "both paths"
        );
        assert_eq!((its.end.how, its.end.code), (How::Exited, 77));
        nothing_is_left(machine);
    })
}

/// What a recorded program says here, with a folder in memory for the files that it makes, and what it has said on Windows.
fn both(kept: Kept, name: &str) -> [String; 2] {
    let room = Room {
        files: 200.try_into().expect("some"),
        bytes: 4 << 20,
    };
    let mut files = Folder::default();
    files.in_memory(room).expect("nobody else is called so");
    files.file("app/p.exe", kept.read()).expect("a name");
    let program = Program::from_files(AT, &files).expect("it can start");
    let told = Parameters {
        path: AT.into(),
        command_line: name.into(),
        environment: vec![("TMP".into(), r"C:\t".into())],
        ..Parameters::default()
    };
    let machine = machine(4);
    let its = run(&machine, program.launch(&told).expect("it can start"));
    assert_eq!((its.end.how, its.end.code), (How::Exited, 0), "{name}");
    nothing_is_left(machine);
    let file = root().join(format!("tests/oracle/receipts/{name}.json"));
    let theirs = OracleReceipt::from_file(file).expect("a recording");
    let ours = String::from_utf8(its.stdout.bytes).expect("a text");
    [ours, theirs.execution.stdout_raw]
}
/// A library that loads others as it begins, and one of them or all say no. Who begins when, who goes, and what each call says is all as on Windows, line by line.
#[test]
fn libraries_that_load_others_go_as_on_windows() {
    alone(|| {
        let [ours, theirs] = both(LATE_ORDERS, "late_orders");
        // Nobody looks for the library to which another one sends somebody on, so that one isn't there (`docs/windows.md`).
        let known = ours.replace("  nothing, error 126", "  nothing, error 127");
        assert_eq!(ours.matches("  nothing, error 126").count(), 3);
        assert_eq!(known, theirs)
    })
}
/// How libraries come with those that they need, are counted, wait for each other, say no, and go, also as the program ends. All is as on Windows, line by line, but for the `.tls` lists.
#[test]
fn libraries_come_with_others_as_on_windows() {
    alone(|| {
        let [ours, theirs] = both(LATE_LIBRARIES, "late_libraries");
        // A late library with such a list gets its data here, and is called (`docs/windows.md`). On Windows one that names nobody doesn't.
        const OWN: &str = "  the first thread's own data is ";
        let known = ours
            .lines()
            .filter(|line| !line.starts_with("  t hears in its list: "));
        let known = known.map(|line| match line.strip_prefix(OWN) {
            Some("4711") => format!("{OWN}{}\r\n", 1u64 << 63),
            _ => format!("{line}\r\n"),
        });
        assert_eq!(known.collect::<String>(), theirs)
    })
}
/// Two libraries that name each other, and nobody has asked Windows about those that come late. Each begins once, the one that is asked for last, and both stay for good.
#[test]
fn a_circle_of_late_libraries_stays() {
    let one = with_entry(&[("other.dll", &[SAYS])], COUNTS).file();
    let other = with_entry(&[("one.dll", &[SAYS])], COUNTS).file();
    let does = [
        ENTERS,
        Does::First("one.dll"),
        NOTHING_MORE,
        LOADS,
        PLACE_IS_FIRST,
        FREES,
        Does::First("other.dll"),
        FINDS,
        PLACE_IS_FIRST,
        FREES,
        Does::First("one.dll"),
        FINDS,
        PLACE_IS_FIRST,
        Does::Second("says"),
        FINDS_FUNCTION,
        CALLS_ANSWER,
        ANSWER_IS_FIRST,
        EXITS,
    ];
    let files = vec![("one.dll", one), ("other.dll", other)];
    ends_with_these(
        &does,
        files,
        2,
        "it began once, and this is its second call",
    )
}
