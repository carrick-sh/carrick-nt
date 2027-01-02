//! Programs that bring libraries along. Each test makes all of them itself.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
mod small;
use carrick::{How, Machine, Output};
use carrick_conformance_nt::programs::STARTS_ONE;
use carrick_nt::{BadProgram, Folder, IfMissing, Parameters, Program};
use carrick_nt_abi::{NtStatus, OurParameters, RtlUserProcessParameters};
use carrick_wire::bytes_of;
use common::*;
use small::{
    ADDS_10, ANSWER_IS_FIRST, BASE, CALLS_ANSWER, Does, ENTERS, LEAVES, Offers, PLACE_IS_FIRST,
    SAYS, SEVEN_IS_SECOND, Small, Wants, library, program,
};
use std::mem::offset_of;

const AT: &str = r"C:\app\p.exe";
/// `carrick_a.dll` gives back 10 more than `carrick_b.dll`, and that one counts how often it's called. It lies where Windows has its own.
fn beside(own: Vec<u8>) -> Folder {
    let a = [ENTERS, Does::Calls(0), ADDS_10, LEAVES];
    let a = library(&[("carrick_b.dll", &[SAYS])], &a).file();
    let b = library(&[], &[ENTERS, Does::Counts, LEAVES]).file();
    let sends_on = |to| {
        let names_b = [("carrick_b.dll", &[][..])];
        let its = Small {
            offers: Offers::Elsewhere("says", to),
            ..library(&names_b, &[LEAVES])
        };
        its.file()
    };
    let to_no_file = Small {
        offers: Offers::Elsewhere("says", "nobodys.Says"),
        ..library(&[("nobodys.dll", &[])], &[LEAVES])
    };
    let mut files = Folder::default();
    for (path, file) in [
        ("app/p.exe", own),
        ("app/carrick_a.dll", a),
        ("Windows/System32/carrick_b.dll", b),
        ("app/by_name.dll", sends_on("carrick_b.says")),
        ("app/by_number.dll", sends_on("carrick_b.#7")),
        ("app/to_nobody.dll", sends_on("carrick_a.says")),
        ("app/to_a_gap.dll", sends_on("carrick_b.Nobodys")),
        ("app/to_no_file.dll", to_no_file.file()),
    ] {
        files.file(path, file).expect("a name")
    }
    files
}
/// It ends with this code, however often it's started: no process sees what another one has counted.
fn ends_with(wants: &[(&str, &[Wants])], does: &[Does], code: u32) {
    let files = beside(program(wants, does).file());
    alone(move || {
        let machine = machine(2);
        let program = Program::from_files(AT, &files).expect("it can start");
        let told = Parameters {
            path: AT.into(),
            ..Parameters::default()
        };
        for _ in 0..3 {
            let end = run(&machine, program.launch(&told).expect("it can start")).end;
            assert_eq!((end.how, end.code), (How::Exited, code));
        }
        nothing_is_left(machine);
    })
}
#[test]
fn a_program_calls_a_library_of_its_own() {
    let wants: [(&str, &[Wants]); 2] = [
        ("carrick_a.dll", &[SAYS]),
        ("KERNEL32.dll", &[Wants::Name("ExitProcess")]),
    ];
    let calls = Does::Calls(0);
    let ends = [ANSWER_IS_FIRST, Does::Calls(2)];
    let does = [ENTERS, calls, calls, calls, ends[0], ends[1]];
    ends_with(&wants, &does, 13)
}
/// Nearly as long as Node's own `node.exe`, and it needs its last four bytes: they are its code.
#[test]
fn a_long_program_has_its_last_bytes() {
    const LEN: usize = 96 << 20;
    const CODE: u32 = 0x1234_5678;
    // Where the small file says how long its one part is on the drive, and where that part begins there.
    const HOW_LONG: usize = 0x158;
    const HEADS: usize = 0x400;
    /// `mov ecx, [rip + ...]`, with a distance that is filled in below.
    const TAKES_THE_END: [u8; 6] = [0x8b, 0x0d, 0x5a, 0xa5, 0x5a, 0xa5];
    let wants: [(&str, &[Wants]); 1] = [("KERNEL32.dll", &[Wants::Name("ExitProcess")])];
    let mut its = program(&wants, &[ENTERS, Does::Raw(&TAKES_THE_END), Does::Calls(0)]);
    its.len = LEN;
    let mut file = its.file();
    let at = file.windows(6).position(|its| its == TAKES_THE_END);
    let at = at.expect("the instruction is there");
    file.resize(HEADS + LEN, 0);
    let end = file.len() - 4;
    file[end..].copy_from_slice(bytes_of(&CODE));
    file[HOW_LONG..][..4].copy_from_slice(bytes_of(&(LEN as u32)));
    // Both lie in the same part, so the distance is the same in the file.
    let far = (end - (at + 6)) as u32;
    file[at + 2..at + 6].copy_from_slice(bytes_of(&far));
    alone(move || {
        let program = Program::new(&file).expect("it can start");
        let machine = machine(1);
        let what = program.launch(&Parameters::default());
        let end = run(&machine, what.expect("it can start")).end;
        assert_eq!((end.how, end.code), (How::Exited, CODE));
        nothing_is_left(machine);
    })
}
/// `ws2_32.dll` by the numbers that Windows has, and two functions that only say no. The last error says why (`first_calls.json`): for a socket, that nobody has called `WSAStartup`.
#[test]
fn a_function_can_say_no() {
    let names = ["GetLastError", "ExitProcess", "LoadLibraryExA"].map(Wants::Name);
    let wants: [(&str, &[Wants]); 3] = [
        ("KERNEL32.dll", &names),
        ("ws2_32.dll", &[Wants::Number(23)]),
        ("USER32.dll", &[Wants::Name("GetSystemMetrics")]),
    ];
    let ends = [Does::Calls(0), ANSWER_IS_FIRST, Does::Calls(1)];
    // `xor edx, edx` and `xor r8d, r8d`: no file, and no flags.
    const NOTHING_MORE: Does = Does::Raw(&[0x31, 0xd2, 0x45, 0x31, 0xc0]);
    let no_library = [Does::First("nobody.dll"), NOTHING_MORE, Does::Calls(2)];
    for (does, error) in [
        (&[Does::Calls(4)][..], 10093),
        (&[Does::Calls(6)], 120),
        (&no_library, 126),
    ] {
        ends_with(&wants, &[&[ENTERS], does, &ends].concat(), error)
    }
}
/// It finds a library by its name, and in that a function. The program doesn't name this one itself, and the name inside the file is another one.
#[test]
fn a_program_finds_a_library_that_is_there() {
    let names = ["GetModuleHandleA", "GetProcAddress", "ExitProcess"].map(Wants::Name);
    let wants: [(&str, &[Wants]); 2] = [("KERNEL32.dll", &names), ("carrick_a.dll", &[])];
    for name in ["CARRICK_B", r"c:\windows\system32\carrick_b.dll"] {
        let does = [
            ENTERS,
            Does::First(name),
            Does::Calls(0),
            PLACE_IS_FIRST,
            Does::Second("says"),
            Does::Calls(1),
            CALLS_ANSWER,
            ANSWER_IS_FIRST,
            Does::Calls(2),
        ];
        ends_with(&wants, &does, 1)
    }
}
/// A library that the program has brought along has numbers of its own. In a library of ours no number is right.
#[test]
fn a_function_is_found_by_its_number() {
    let names = [
        "GetModuleHandleA",
        "GetProcAddress",
        "GetLastError",
        "ExitProcess",
    ];
    let names = names.map(Wants::Name);
    let wants: [(&str, &[Wants]); 2] = [("KERNEL32.dll", &names), ("carrick_a.dll", &[])];
    // The function gives back 11, and the error is 182.
    for (name, then, code) in [
        ("carrick_a.dll", CALLS_ANSWER, 11),
        ("kernel32.dll", Does::Calls(2), 182),
    ] {
        let does = [
            ENTERS,
            Does::First(name),
            Does::Calls(0),
            PLACE_IS_FIRST,
            SEVEN_IS_SECOND,
            Does::Calls(1),
            then,
            ANSWER_IS_FIRST,
            Does::Calls(3),
        ];
        ends_with(&wants, &does, code)
    }
}
/// A library says that its function is another one's. The program gets that one, if the other library is there.
#[test]
fn a_program_is_sent_on_to_another_library() {
    let names = [
        "GetModuleHandleA",
        "GetProcAddress",
        "GetLastError",
        "ExitProcess",
    ];
    let names = names.map(Wants::Name);
    for (name, then, code) in [
        ("by_name.dll", CALLS_ANSWER, 1),
        ("by_number.dll", CALLS_ANSWER, 1),
        ("to_nobody.dll", Does::Calls(2), 126),
    ] {
        let wants: [(&str, &[Wants]); 2] = [("KERNEL32.dll", &names), (name, &[])];
        let does = [
            ENTERS,
            Does::First(name),
            Does::Calls(0),
            PLACE_IS_FIRST,
            Does::Second("says"),
            Does::Calls(1),
            then,
            ANSWER_IS_FIRST,
            Does::Calls(3),
        ];
        ends_with(&wants, &does, code)
    }
}
/// "STATUS_ENTRYPOINT_NOT_FOUND": what a program ends with on Windows if a library doesn't have a function that it names.
const NOT_THERE: u32 = 0xc000_0139;
/// `mov eax, [rax]`.
const READS_THERE: Does = Does::Raw(&[0x8b, 0x00]);
/// `mov ecx, 1` and `mov rdx, rax`.
const ASKS_IT_FIRST: Does = Does::Raw(&[0xb9, 1, 0, 0, 0, 0x48, 0x89, 0xc2]);
/// Both ways to start the program among these files: the machine does it, or another program.
fn both_ways(mut files: Folder) -> [(Folder, &'static str); 2] {
    let itself = files.clone();
    let starter = files.file("app/s.exe", STARTS_ONE.read());
    starter.expect("a name");
    [(itself, AT), (files, r"C:\app\s.exe")]
}
/// Its line is for `starts_one.exe`, and the other program doesn't look at it.
fn starts(machine: &Machine, program: Result<Program, BadProgram>, path: &str) -> Output {
    let told = Parameters {
        path: path.into(),
        command_line: format!("s.exe {AT}"),
        ..Parameters::default()
    };
    let launch = program.expect("it can start").launch(&told);
    run(machine, launch.expect("it can start"))
}
/// The program calls a function that nobody has. It says which one, and ends, whatever handlers it has. It's the same if another program has started it.
#[test]
fn a_missing_function_ends_the_program() {
    let names = [
        "GetModuleHandleA",
        "GetProcAddress",
        "AddVectoredExceptionHandler",
    ];
    let names: Vec<_> = names
        .into_iter()
        .chain(["ExitProcess", "Nobodys"])
        .map(Wants::Name)
        .collect();
    let wants: [(&str, &[Wants]); 4] = [
        ("KERNEL32.dll", &names),
        (
            "nobodys.dll",
            &[Wants::Name("RegOpenKeyExW"), Wants::Number(7)],
        ),
        ("to_a_gap.dll", &[SAYS]),
        ("to_no_file.dll", &[SAYS]),
    ];
    // Each exception goes to `ExitProcess` first, and that never comes back.
    let handler = [
        ENTERS,
        Does::First("kernel32.dll"),
        Does::Calls(0),
        PLACE_IS_FIRST,
        Does::Second("ExitProcess"),
        Does::Calls(1),
        ASKS_IT_FIRST,
        Does::Calls(2),
    ];
    let ends = [ANSWER_IS_FIRST, Does::Calls(3)];
    let calls = |nth| [&handler[..], &[Does::Calls(nth)], &ends].concat();
    let reads = [&handler[..], &[Does::Takes(4), READS_THERE], &ends].concat();
    let cases = [
        (reads, "KERNEL32.dll: Nobodys"),
        (calls(4), "KERNEL32.dll: Nobodys"),
        (calls(6), "nobodys.dll: RegOpenKeyExW"),
        (calls(7), "nobodys.dll: #7"),
        // Two libraries send the program on, and it names the function that nobody has.
        (calls(9), "carrick_b.dll: Nobodys"),
        (calls(11), "nobodys.dll: Says"),
    ];
    let files = cases.map(|(does, says)| (beside(program(&wants, &does).file()), says));
    alone(move || {
        let machine = machine(2);
        let each = files.into_iter();
        let each =
            each.flat_map(|(files, says)| both_ways(files).map(|(files, by)| (files, by, says)));
        for (files, by, says) in each {
            let program = Program::from_files_if_missing(by, &files, IfMissing::EndsWhenCalled);
            let its = starts(&machine, program, by);
            let text = String::from_utf8_lossy(&its.stderr.bytes);
            assert_eq!(
                (its.end.how, its.end.code),
                (How::Exited, NOT_THERE),
                "it got an answer. {text}"
            );
            assert_eq!(
                text,
                format!("{says} was called, and nobody has it here. The program ends.\r\n")
            );
        }
        nothing_is_left(machine);
    })
}
/// `mov rcx, rax` and `mov edx, 0x1000`: that page, all of it.
const THAT_PAGE: Does = Does::Raw(&[0x48, 0x89, 0xc1, 0xba, 0, 0x10, 0, 0]);
/// `mov r8d, 4` and `lea r9, [rsp+0x20]`: it can be written to, and the old protection goes there.
const OPENS: Does = Does::Raw(&[0x41, 0xb8, 4, 0, 0, 0, 0x4c, 0x8d, 0x4c, 0x24, 0x20]);
/// `mov r8d, 0x1000` and `mov r9d, 4`: MEM_COMMIT.
const COMMITS: Does = Does::Raw(&[0x41, 0xb8, 0, 0x10, 0, 0, 0x41, 0xb9, 4, 0, 0, 0]);
/// The same with 0x3000: MEM_RESERVE too.
const TAKES_IT: Does = Does::Raw(&[0x41, 0xb8, 0, 0x30, 0, 0, 0x41, 0xb9, 4, 0, 0, 0]);
/// `xor edx, edx` and `mov r8d, 0x8000`: MEM_RELEASE.
const RELEASES: Does = Does::Raw(&[0x31, 0xd2, 0x41, 0xb8, 0, 0x80, 0, 0]);
/// `mov r8d, 0x4000`: MEM_DECOMMIT.
const DECOMMITS: Does = Does::Raw(&[0x41, 0xb8, 0, 0x40, 0, 0]);
/// A program wants to open the page of a function that nobody has, in each way that there is, and then reads there. It gets no answer.
#[test]
fn nobody_opens_the_page_of_a_missing_function() {
    let names = [
        "Nobodys",
        "VirtualProtect",
        "VirtualAlloc",
        "VirtualFree",
        "ExitProcess",
    ];
    let wants: [(&str, &[Wants]); 1] = [("KERNEL32.dll", &names.map(Wants::Name))];
    let calls = |how, nth| [Does::Takes(0), THAT_PAGE, how, Does::Calls(nth)];
    let (commits, takes_it) = (calls(COMMITS, 2), calls(TAKES_IT, 2));
    let ways = [
        calls(OPENS, 1).to_vec(),
        commits.to_vec(),
        [calls(RELEASES, 3), takes_it].concat(),
        [calls(DECOMMITS, 3), commits].concat(),
    ];
    let reads = [Does::Takes(0), READS_THERE, ANSWER_IS_FIRST, Does::Calls(4)];
    let files = ways.map(|way| {
        let does = [&[ENTERS][..], &way, &reads].concat();
        beside(program(&wants, &does).file())
    });
    alone(move || {
        let machine = machine(2);
        for (files, by) in files.into_iter().flat_map(both_ways) {
            let program = Program::from_files_if_missing(by, &files, IfMissing::EndsWhenCalled);
            let its = starts(&machine, program, by);
            assert_eq!(
                (its.end.how, its.end.code),
                (How::Exited, NOT_THERE),
                "it got an answer"
            );
        }
        nothing_is_left(machine);
    })
}
/// Somebody who starts a program says whether it and all that it starts may lack something, and by itself none may. Without that the other program ends before its first step, as on Windows
/// (`entry_points.json`), and says nothing. It may still not lack a function that our own library has under another number, and one that is sent on to nobody.
#[test]
fn a_started_program_lacks_nothing_by_itself() {
    const NO_LIBRARY: u32 = 0xc000_0135;
    // `mov ecx, 7`.
    let ends = [ENTERS, Does::Raw(&[0xb9, 7, 0, 0, 0]), Does::Calls(0)];
    let exits = ("KERNEL32.dll", &[Wants::Name("ExitProcess")][..]);
    let all = [
        (
            ("KERNEL32.dll", &[Wants::Name("Nobodys")][..]),
            NOT_THERE,
            7,
        ),
        (("nobodys.dll", &[Wants::Name("nobody")][..]), NO_LIBRARY, 7),
        (
            ("KERNEL32.dll", &[Wants::Number(7)][..]),
            NOT_THERE,
            NOT_THERE,
        ),
        (("to_nobody.dll", &[SAYS][..]), NOT_THERE, NOT_THERE),
    ];
    let all = all.map(|(wants, strict, may)| {
        let mut files = beside(program(&[exits, wants], &ends).file());
        let starter = files.file("app/s.exe", STARTS_ONE.read());
        starter.expect("a name");
        (files, strict, may)
    });
    alone(move || {
        let machine = machine(2);
        let by = r"C:\app\s.exe";
        for (files, strict, may) in all {
            for (if_missing, code) in [
                (IfMissing::StopsTheStart, strict),
                (IfMissing::EndsWhenCalled, may),
            ] {
                let program = Program::from_files_if_missing(by, &files, if_missing);
                let its = starts(&machine, program, by);
                assert_eq!(
                    (its.end.how, its.end.code),
                    (How::Exited, code),
                    "{if_missing:?}: who may start without it"
                );
                assert_eq!(its.stderr.bytes, b"", "nobody has called it");
            }
        }
        nothing_is_left(machine);
    })
}
/// The program and two libraries have data for each thread. Each finds its own, and that of the last one begins at a multiple of 8,192, as its file says. It isn't the first one on the stack, where
/// it would lie right by chance.
#[test]
fn each_file_has_its_own_data_where_it_wants_it() {
    const KEEPS_IN_RBX: Does = Does::Raw(&[0x48, 0x89, 0xc3]);
    const KEEPS_IN_RDI: Does = Does::Raw(&[0x48, 0x89, 0xc7]);
    const COMPARES: Does = Does::Raw(&[
        0xb9, 1, 0, 0, 0, // mov ecx, 1
        0xf7, 0xc7, 0xff, 0x1f, 0, 0, // test edi, 0x1fff
        0x75, 41, // jne to the end
        0xb9, 2, 0, 0, 0, // mov ecx, 2
        0x65, 0x48, 0x3b, 0x3c, 0x25, 8, 0, 0, 0, // cmp rdi, gs:[8]
        0x74, 25, // je to the end
        0xb9, 3, 0, 0, 0, // mov ecx, 3
        0x48, 0x39, 0xd8, // cmp rax, rbx
        0x74, 15, // je to the end
        0x48, 0x39, 0xf8, // cmp rax, rdi
        0x74, 10, // je to the end
        0x48, 0x39, 0xfb, // cmp rbx, rdi
        0x74, 5, // je to the end
        0xb9, 7, 0, 0, 0, // mov ecx, 7
    ]);
    let does = [ENTERS, Does::OwnData, LEAVES];
    let with_data = |data_is| Small {
        has_thread_data: true,
        thread_data_is: data_is,
        ..library(&[], &does)
    };
    let wants: [(&str, &[Wants]); 3] = [
        ("one.dll", &[SAYS]),
        ("other.dll", &[SAYS]),
        ("KERNEL32.dll", &[Wants::Name("ExitProcess")]),
    ];
    let own = [
        ENTERS,
        Does::Calls(0),
        KEEPS_IN_RBX,
        Does::Calls(2),
        KEEPS_IN_RDI,
        Does::OwnData,
        COMPARES,
        Does::Calls(4),
    ];
    let own = Small {
        has_thread_data: true,
        ..program(&wants, &own)
    };
    let mut files = Folder::default();
    for (path, file) in [
        ("app/p.exe", own.file()),
        ("app/one.dll", with_data(0).file()),
        ("app/other.dll", with_data(14 << 20).file()),
    ] {
        files.file(path, file).expect("a name")
    }
    alone(move || {
        let machine = machine(1);
        let program = Program::from_files(AT, &files).expect("it can start");
        let told = Parameters {
            path: AT.into(),
            ..Parameters::default()
        };
        let end = run(&machine, program.launch(&told).expect("it can start")).end;
        assert_eq!(
            (end.how, end.code),
            (How::Exited, 7),
            "1: its data lies anywhere, 2: it lies right by chance, 3: two have one place"
        );
        nothing_is_left(machine);
    })
}
/// Our `ntdll` has filled in the program's own place in the list of images before the program begins, and then nobody can write there any more.
#[test]
fn the_list_of_images_is_for_reading() {
    let at = offset_of!(RtlUserProcessParameters, ours) + offset_of!(OurParameters, images);
    // `mov rax, [rax + images]`
    let finds = [&[0x48, 0x8b, 0x80][..], bytes_of(&(at as u32))].concat();
    let lies = [&[0x48, 0xba][..], bytes_of(&BASE)].concat();
    let does = [
        ENTERS,
        // `mov rax, gs:[0x60]` and `mov rax, [rax + 0x20]`.
        Does::Raw(&[
            0x65, 0x48, 0x8b, 0x04, 0x25, 0x60, 0, 0, 0, 0x48, 0x8b, 0x40, 0x20,
        ]),
        Does::Raw(finds.leak()),
        // `mov rdx, BASE`: the program lies where its file wants to.
        Does::Raw(lies.leak()),
        // `mov ecx, 1`, and if the program isn't there, it ends with that. Then it writes what is there, and ends with 2.
        Does::Raw(&[
            0xb9, 1, 0, 0, 0, 0x48, 0x39, 0x10, 0x75, 8, 0x48, 0x89, 0x10, 0xb9, 2, 0, 0, 0,
        ]),
        Does::Calls(0),
    ];
    let wants: [(&str, &[Wants]); 1] = [("KERNEL32.dll", &[Wants::Name("ExitProcess")])];
    let file = program(&wants, &does).file();
    alone(move || {
        let machine = machine(1);
        let program = Program::new(&file).expect("it can start");
        let what = program.launch(&Parameters::default());
        let end = run(&machine, what.expect("it can start")).end;
        let code = NtStatus::STATUS_ACCESS_VIOLATION.as_u32();
        assert_eq!(
            (end.how, end.code),
            (How::Faulted, code),
            "1: the program isn't there, 2: it can be written to"
        );
        nothing_is_left(machine);
    })
}
