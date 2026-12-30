//! Libraries that a program loads while it runs. Each test makes all files itself. What Windows says is in `late_libraries.json`; that program makes its files itself, and here nobody can
//! write one yet.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
mod small;
use carrick::How;
use carrick_nt::{Folder, Parameters, Program};
use common::*;
use small::{
    ANSWER_IS_FIRST, CALLS_ANSWER, Does, ENTERS, LEAVES, PLACE_IS_FIRST, SAYS, Small, Wants,
    library, program,
};

const AT: &str = r"C:\app\p.exe";
/// `kernel32.dll`, in this order.
const NAMES: [Wants; 6] = [
    Wants::Name("LoadLibraryExA"),
    Wants::Name("GetProcAddress"),
    Wants::Name("GetLastError"),
    Wants::Name("ExitProcess"),
    Wants::Name("GetModuleHandleA"),
    Wants::Name("FreeLibrary"),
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
    let has_data = Small {
        has_thread_data: true,
        ..with_entry(&[], COUNTS)
    };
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
        ("app/has_data.dll", has_data.file()),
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
    let files = files(program(&[("KERNEL32.dll", &NAMES)], does).file());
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
        ("has_data.dll", 1),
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
