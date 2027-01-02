//! Files, folders and `NUL`, compared with what Windows recorded.
use crate::common::{alone, machine, nothing_is_left, run};
use crate::{
    ALL_OF_THEM, Counts, Exceptions, as_recorded, as_recorded_among, differs, in_part_on,
    node_goes_on_as_on_windows, reads_as_on_windows, recorded, spends_as_on_windows,
};
use carrick::How;
use carrick_conformance_nt::programs::{
    DELETE_RULES, FILE_LOCKS, FILE_OPENS, Kept, NULL_DEVICE, RENAME_RULES, WRITE_EDGES,
    WRITE_PARTIAL, WRITE_RULES,
};
use carrick_nt::{Folder, IfMissing, Parameters, Program, Room};

/// For what one of these programs has at the same time.
fn room() -> Room {
    Room {
        files: 20.try_into().expect("room for some"),
        bytes: 16 << 20,
    }
}
/// Three rare names, a folder that isn't there, and what can be asked of the device by its name or a handle.
const NUL_DIFFERS: Exceptions = &[
    [
        "NUL:: there false error 123 kind 0\r\n",
        "NUL:: there true error 0 kind 2\r\n",
    ],
    [
        "  its whole path: error 777 `C:\\NUL:` true\r\n",
        "  its whole path: error 777 `\\\\.\\NUL` true\r\n",
    ],
    [
        "  its attributes: 0xffffffff error 123\r\n",
        "  its attributes: 0x20 error 777\r\n",
    ],
    [
        "NUL and a space: there false error 2 kind 0\r\n",
        "NUL and a space: there true error 0 kind 2\r\n",
    ],
    [
        "  its whole path: error 777 `` false\r\n",
        "  its whole path: error 777 `\\\\.\\NUL` true\r\n",
    ],
    [
        "  its attributes: 0xffffffff error 2\r\n",
        "  its attributes: 0x20 error 777\r\n",
    ],
    [
        "\\\\?\\NUL: there false error 3 kind 0\r\n",
        "\\\\?\\NUL: there true error 0 kind 2\r\n",
    ],
    [
        "  its attributes: 0xffffffff error 3\r\n",
        "  its attributes: 0xffffffff error 87\r\n",
    ],
    [
        "C:\\nobody\\NUL: there true error 0 kind 2\r\n",
        "C:\\nobody\\NUL: there false error 3 kind 0\r\n",
    ],
    [
        "  its attributes: 0x20 error 777\r\n",
        "  its attributes: 0xffffffff error 3\r\n",
    ],
    [
        "  to 100: 0 error 6 now -77\r\n",
        "  to 100: 1 error 777 now 100\r\n",
    ],
    [
        "  7 further: 0 error 6 now -77\r\n",
        "  7 further: 1 error 777 now 107\r\n",
    ],
    [
        "  the end: 0 error 6 now -77\r\n",
        "  the end: 1 error 777 now 0\r\n",
    ],
    [
        "  before the beginning: 0 error 6 now -77\r\n",
        "  before the beginning: 0 error 131 now -77\r\n",
    ],
    ["  its size: 0 error 6\r\n", "  its size: 1 error 777\r\n"],
    ["    -77\r\n", "    0\r\n"],
    ["  about it: 0 error 6\r\n", "  about it: 0 error 1\r\n"],
    ["  more: 0 error 6\r\n", "  more: 1 error 777\r\n"],
    [
        "    end 0 links 0 folder 0\r\n",
        "    end 0 links 1 folder 0\r\n",
    ],
    ["delete it: 0 error 2\r\n", "delete it: 0 error 5\r\n"],
];
/// Of a buffer whose end isn't there, nothing is written.
#[test]
fn half_a_buffer_isnt_written_as_on_windows() {
    as_recorded(&WRITE_PARTIAL, How::Exited)
}
#[test]
fn a_write_is_refused_as_on_windows() {
    as_recorded(&WRITE_EDGES, How::Exited)
}
/// Which names mean the device that takes everything, how it's opened, and what each handle of it may do.
///
/// It can't be opened here for reads that say where they begin, so that question doesn't count.
#[test]
fn nul_is_as_on_windows() {
    let counts: Counts = |line| !line.starts_with("overlapped:");
    differs(&NULL_DEVICE, "null_device", counts, NUL_DIFFERS)
}
/// If a part of a write's bytes isn't there, Windows has changed what lies before the file's end by then, and nobody promises how much of it. Here nothing changes.
const WRITES_DIFFER: Exceptions = &[
    [
        "    2 times `l`\r\n    1 times `o`\r\n",
        "    3 times `b`\r\n",
    ],
    [
        "    2 times `l`\r\n    1 times `o`\r\n",
        "    3 times `b`\r\n",
    ],
    [
        "    2 times `l`\r\n    1 times `o`\r\n",
        "    3 times `b`\r\n",
    ],
    [
        "    10000 times `a`\r\n",
        "    4928 times `b`\r\n    5072 times `a`\r\n",
    ],
];
/// What is written where, by one thread and by two, and where the handle is then. The program makes a folder of its own, and that is in the one in memory.
fn writes_its_files_on(cpus: u32) {
    in_memory_on(cpus, &WRITE_RULES, WRITES_DIFFER)
}
/// The program makes a folder of its own in the one in memory.
fn in_memory_on(cpus: u32, what: &'static Kept, exceptions: Exceptions) {
    let mut files = Folder::default();
    files.in_memory(room()).expect("nobody else is called so");
    in_part_on(
        cpus,
        what,
        (what.file.trim_end_matches(".exe"), How::Exited),
        (&[("TEMP", r"C:\t"), ("TMP", r"C:\t")], files),
        ALL_OF_THEM,
        exceptions,
    )
}
/// Files and folders go by a handle, by a name and with their last handle, also if that is the one of a program that ends or is killed.
#[test]
fn files_go_as_on_windows() {
    in_memory_on(1, &DELETE_RULES, &[])
}
/// Lines of `file_locks.exe` that are others here. `docs/windows.md` has the reasons.
const LOCKS_DIFFER: Exceptions = &[
    [
        "  another handle's view writes there: 120",
        "  another handle's view writes there: 0",
    ],
    ["  the copy is there: true", "  the copy is there: false"],
];
/// What a lock on a part of a file does: beside which others it comes, who reads and writes there, what an unlock has to name, which handles can do it, and when it goes. Nobody can wait for one yet, and
/// a file has fewer of them than on Windows.
#[test]
fn parts_of_files_are_locked_as_on_windows() {
    alone(|| {
        let mut files = Folder::default();
        files.in_memory(room()).expect("nobody else is called so");
        let itself = files.file("app/file_locks.exe", FILE_LOCKS.read());
        itself.expect("nobody else is called so");
        let machine = machine(1);
        // It asks for a view of the file too, and nobody has those yet.
        let program = Program::from_files_if_missing(
            r"C:\app\file_locks.exe",
            &files,
            IfMissing::EndsWhenCalled,
        );
        let program = program.expect("it can start");
        let recorded = recorded("file_locks").execution.stdout_raw;
        let parts = [
            ("p", "shared, then shared by the same handle"),
            ("r", "beside 10+10 another handle wants 0+10"),
            ("u", "an unlock where nobody has anything"),
            ("i", "shared at 10+10: its handle reads inside"),
            ("a", "a handle to read"),
            ("w", "shared without"),
            ("e", "the handle is closed, and a copy"),
            ("m", "shared at 5000 places"),
        ];
        let begins = parts.map(|(_, its)| recorded.find(its).expect(its));
        let mut differ = vec![];
        for (nth, (letter, _)) in parts.iter().enumerate() {
            if ["w", "m"].contains(letter) {
                continue;
            }
            let end = begins.get(nth + 1).copied();
            let end = end.expect("the last part doesn't count");
            let theirs = &recorded[begins[nth]..end];
            let told = Parameters {
                path: r"C:\app\file_locks.exe".to_string(),
                command_line: format!("file_locks {letter}"),
                environment: ["TEMP", "TMP"]
                    .map(|name| (name.to_string(), r"C:\t".to_string()))
                    .to_vec(),
                ..Parameters::default()
            };
            let output = run(&machine, program.launch(&told).expect("it can start"));
            let ours = String::from_utf8_lossy(&output.stdout.bytes).into_owned();
            let ours = ours.replace("the folder goes: true\r\n", "");
            for (ours, theirs) in ours.lines().zip(theirs.lines()) {
                if ours != theirs && !LOCKS_DIFFER.contains(&[ours, theirs]) {
                    differ.push(format!("{letter}: {ours}  (Windows: {theirs})"))
                }
            }
            let (many, wanted) = (ours.lines().count(), theirs.lines().count());
            if many != wanted {
                differ.push(format!("{letter}: {many} lines  (Windows: {wanted})"))
            }
            let end = output.end;
            if (end.how, end.code) != (How::Exited, 0) {
                differ.push(format!("{letter}: {end:?}"))
            }
        }
        assert!(
            differ.is_empty(),
            "it isn't as on Windows:\n{}",
            differ.join("\n")
        );
        nothing_is_left(machine);
    })
}
/// Questions of `rename_rules.exe` with another answer than on Windows, and what the kernel lacks for them.
const RENAMES_DIFFER: &[&str] = &[
    // A handle doesn't know the path of its file once that is in another folder.
    "into another folder, by its handle",
    "what a handle is told, if one thing is odd",
    "a file goes into another folder, and that gets a name",
];
/// Files and empty folders get other names, by a handle and by the old name, also if somebody has one open or the one that it replaces. There the program ends at the first question that needs a second
/// name for a file, because nobody can make one yet.
#[test]
fn files_get_other_names_as_on_windows() {
    alone(|| {
        let mut files = Folder::default();
        files.in_memory(room()).expect("nobody else is called so");
        let machine = machine(1);
        let program = Program::with_files(&RENAME_RULES.read(), &files).expect("it can start");
        let receipt = recorded("rename_rules");
        let told = Parameters {
            path: r"C:\app\rename_rules.exe".to_string(),
            command_line: receipt.execution.command.join(" "),
            environment: ["TEMP", "TMP"]
                .map(|name| (name.to_string(), r"C:\t".to_string()))
                .to_vec(),
            ..Parameters::default()
        };
        let output = run(&machine, program.launch(&told).expect("it can start"));
        let ours = String::from_utf8_lossy(&output.stdout.bytes).into_owned();
        let mut ours = questions(&ours);
        let end = (output.end.how, output.end.code, ours.pop());
        let second = "a second name is missing: error 5".to_string();
        let wanted = (How::Exited, 9, Some((second, String::new())));
        assert_eq!(end, wanted, "where it ends");
        // It has written what it asks, and no answer.
        let (last, none) = ours.pop().expect("a question");
        assert!(last.starts_with("a file is called `one` and `two`,") && none.is_empty());
        let theirs = receipt.decode_stdout().expect("what Windows wrote");
        // Windows puts such a file into a folder of its own, and here it's nowhere.
        let theirs = String::from_utf8_lossy(&theirs)
            .replace("is called somewhere else", "is called error 2");
        let mut theirs = questions(&theirs);
        theirs.truncate(ours.len());
        let mut differ = vec![];
        for ((ours, answers), (theirs, recorded)) in ours.iter().zip(&theirs) {
            assert_eq!(ours, theirs, "another question");
            if RENAMES_DIFFER.contains(&ours.as_str()) {
                differ.push(ours.as_str());
                assert_ne!(answers, recorded, "`{ours}` is as on Windows now")
            } else {
                assert_eq!(answers, recorded, "`{ours}` isn't as on Windows")
            }
        }
        assert_eq!(differ, RENAMES_DIFFER);
        nothing_is_left(machine);
    })
}
/// The questions of a program that writes what it asks at the start of a line, and the answers below it with a space before each.
fn questions(said: &str) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = Vec::new();
    for line in said.lines() {
        match all.last_mut() {
            Some((_, answers)) if line.starts_with(' ') => {
                answers.push_str(line);
                answers.push('\n')
            }
            _ => all.push((line.to_string(), String::new())),
        }
    }
    all
}
#[test]
fn files_are_written_as_on_windows() {
    writes_its_files_on(1)
}
/// Two threads of the program write with one handle at the same time.
#[test]
fn files_are_written_as_on_windows_by_two_cpus() {
    writes_its_files_on(2)
}
/// What each name is, what a program hears of a file, and where each read begins.
///
/// The program makes its file itself on Windows. Here it's there already.
#[test]
fn a_file_opens_as_on_windows() {
    let mut files = Folder::default();
    let folder = "temp/carrick_file_opens";
    files
        .file(&format!("{folder}/hello.txt"), b"twelve bytes".as_slice())
        .expect("a name");
    files.folder(&format!("{folder}/folder")).expect("a name");
    let variables = &[("TMP", r"C:\temp")];
    as_recorded_among(&FILE_OPENS, "file_opens", How::Exited, variables, files)
}
/// What is in a folder, as libuv lists it. Its questions for one name alone, for a pattern and for longer entries don't count: nobody on our way asks them.
#[test]
fn a_folder_has_its_names_as_on_windows() {
    let counts: Counts = |line| {
        let asked = [
            "all of it",
            "and on",
            "no room",
            "a folder",
            "a file",
            "nul",
            "no handle",
        ];
        asked.iter().any(|its| line.starts_with(its))
    };
    // Ours are in the order of their bytes.
    const NAMES_DIFFER: Exceptions = &[
        [
            "`Bee.txt` of 14, index 0 attributes 0x1 length 0 on the disk 0 ",
            "`a.txt` of 10, index 0 attributes 0x20 length 3 on the disk 8 ",
        ],
        [
            "`a.txt` of 10, index 0 attributes 0x1 length 3 on the disk 3 ",
            "`Bee.txt` of 14, index 0 attributes 0x20 length 0 on the disk 0 ",
        ],
        [
            "attributes 0x1 length 10 on the disk 10 ",
            "attributes 0x20 length 10 on the disk 16 ",
        ],
    ];
    reads_as_on_windows("folder", counts, NAMES_DIFFER)
}
/// The path behind a handle has the names as they are, and not as somebody has asked for them.
#[test]
fn a_handle_has_a_path_as_on_windows() {
    spends_as_on_windows("node_spends-path", &[])
}
/// Whether a letter was replaced as a text became narrow.
#[test]
fn a_program_hears_of_a_replaced_letter_as_on_windows() {
    node_goes_on_as_on_windows("c", &[])
}
