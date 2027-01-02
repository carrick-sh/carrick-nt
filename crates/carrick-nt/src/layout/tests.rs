use super::*;
use crate::small::{ENTERS, LEAVES, Small, program};

use crate::launch::MOST;
use crate::libraries::Ours;
use carrick_conformance_nt::programs::kept;
use carrick_nt_payload::Image;
use carrick_pe_loader::needs::Found;
use carrick_wire::{Cursor, bytes_of};

fn hello() -> Vec<u8> {
    kept("hello_console.exe")
}
/// What each launch of it has.
fn listed(layout: &Layout) -> (Start, Vec<Part>) {
    let image = Image::read(&layout.list).expect("a list");
    (image.start(), image.parts().collect())
}
/// The payload of its launch. Nobody makes a file for that.
fn first(file: &[u8], told: &Parameters) -> Result<Vec<u8>, BadProgram> {
    laid_out(file, &[])?.0.list(told, &[])
}
fn right(file: &[u8]) -> Vec<u8> {
    first(file, &Parameters::default()).expect("it can start")
}
/// The parts that lie where this file does, with what the file says of each of its sections.
fn sections(file: &[u8], at: u64) -> Vec<(u64, u32)> {
    let headers = PeHeaders::parse(file).expect("a library");
    let sections = headers.sections.iter();
    sections
        .map(|its| (at + u64::from(its.virtual_address.0), its.characteristics))
        .collect()
}
/// "IMAGE_SCN_MEM_EXECUTE" and "IMAGE_SCN_MEM_WRITE" in "PE Format".
const MAY_RUN: u32 = 0x2000_0000;
const MAY_WRITE: u32 = 0x8000_0000;

/// Nobody has asked to start it without some functions.
fn laid_out(file: &[u8], more: &[Found<'_>]) -> Result<(Layout, Vec<u8>), BadProgram> {
    let more = Needs {
        all: more.to_vec(),
        left: Left::ALL,
    };
    let its = super::laid_out(file, &more, Gaps::default());
    its.map(|(layout, bytes, _)| (layout, bytes))
}
#[test]
fn every_part_of_our_libraries_lies_where_its_section_does() {
    let all = right(&hello());
    let image = Image::read(&all).expect("an image");
    let parts: Vec<_> = image.parts().collect();
    let mut known = 0;
    for its in &OURS {
        let sections = sections(its.file, its.at);
        assert!(!sections.is_empty());
        for (at, _) in &sections {
            let part = parts.iter().find(|part| part.pages.start.get() == *at);
            assert!(part.is_some(), "nothing begins at {at:#x}");
        }
        // Its headers too.
        known += sections.len() + 1;
    }
    // The short stack, the two blocks, what the program is told, the list of images, the heap, and the list of all this.
    assert_eq!(parts.len(), known + 7);
}
/// `address_waits.exe` asks for `WaitOnAddress` as programs in Rust do, by the name of a set.
#[test]
fn a_set_is_a_library() {
    const SET: &str = "api-ms-win-core-synch-l1-2-0.dll";
    let file = kept("address_waits.exe");
    let asks = carrick_pe_loader::parse_all_imports(&PeHeaders::parse(&file).unwrap(), &file);
    let mut asks = asks.expect("its imports").into_iter();
    assert!(
        asks.any(|one| one.dll_name == SET),
        "it asks by another name"
    );
    let program = laid_out(&file, &[]).map(|_| ());
    assert_eq!(program, Ok(()), "a program of Rust's kind doesn't start");
}
/// Our libraries are there, and behind them nothing of the program's own. Its `ntdll` fills in the first place, and it has to be able to.
#[test]
fn the_list_of_images_has_only_ours() {
    let (layout, bytes) = laid_out(&hello(), &[]).expect("it can start");
    let list = listed(&layout)
        .1
        .into_iter()
        .find(|its| its.pages.start.get() == IMAGES_AT);
    let list = list.expect("the list");
    assert_eq!(list.rights, Some(WRITE), "nobody can fill it in");
    let from = usize::try_from(list.bytes.from()).expect("a place");
    let len = usize::try_from(list.bytes.len()).expect("a length");
    let mut all = Cursor::new(&bytes[from..from + len]);
    let all: Vec<LoadedImage> = (0..layout.ours.images_count)
        .map(|_| all.take().expect("an image"))
        .collect();
    assert_eq!(
        all[0],
        LoadedImage::default(),
        "the program isn't there yet"
    );
    assert_eq!(all.len(), 1 + OURS.len());
    for (its, ours) in all[1..].iter().zip(&OURS) {
        assert_eq!((its.base.as_u64(), its.numbers), (ours.at, Numbers::OURS));
    }
}
#[test]
fn only_code_may_run() {
    let all = right(&hello());
    let image = Image::read(&all).expect("an image");
    let code: Vec<_> = OURS
        .iter()
        .flat_map(|its| sections(its.file, its.at))
        .collect();
    let mut runs = 0;
    for part in image.parts() {
        let at = part.pages.start.get();
        let says = code.iter().find(|(its, _)| *its == at).map(|its| its.1);
        let is_code = says.is_some_and(|says| says & MAY_RUN != 0);
        let may_run = part.rights.is_some_and(|its| its.execute);
        assert!(is_code || !may_run, "{at:#x} may run, and has no code");
        assert!(may_run || !is_code, "{at:#x} has code, and can't run");
        if let Some(says) = says {
            let writes = part.rights.is_some_and(|its| its.write);
            assert_eq!(writes, says & MAY_WRITE != 0, "who may write to {at:#x}");
        }
        runs += usize::from(may_run)
    }
    assert_eq!(runs, OURS.len(), "one for each file");
}
/// "The stack pointer is a multiple of 16 before each call", so it's 8 less after one, and 32 bytes above the return address are
/// the function's own.
#[test]
fn it_begins_as_if_it_were_called() {
    let all = right(&hello());
    let image = Image::read(&all).expect("an image");
    let start = image.start();
    let sp = start.sp.get();
    assert_eq!(sp % 16, 8, "the stack isn't as after a call");
    let its = image.parts().find(|part| part.pages.end() >= sp + 40);
    let its = its.expect("the stack");
    assert!(its.pages.start.get() < sp && its.pages.end() == sp + 40);
    assert_eq!(its.rights, Some(WRITE));
    let begins_in = |at: UserVa| {
        let mut parts = image.parts();
        let part =
            parts.find(|part| (part.pages.start..).contains(&at) && part.pages.end() > at.get());
        part.expect("a part").pages.start.get()
    };
    assert_eq!(begins_in(start.pc), OURS[0].at + 0x1000);
    assert_eq!(begins_in(start.exceptions), OURS[0].at + 0x1000);
    assert_ne!(start.exceptions, start.pc, "both are the same function");
    assert_eq!(start.entry, start.pc, "nobody has read the program yet");
    assert_eq!(begins_in(start.thread), THREAD_AT);
}
/// The thread's own block is the thread's, so the program can't give it back.
#[test]
fn the_first_threads_block_is_its_own() {
    let all = right(&hello());
    let image = Image::read(&all).expect("an image");
    let block = image
        .parts()
        .find(|part| part.pages.start.get() == THREAD_AT);
    assert_eq!(block.expect("the block").begins, Some(Region::Thread));
}
/// Node's own `node.exe` has 100,933,632 bytes in memory, and it isn't here to be asked. So this one says of itself how long it is.
#[test]
fn a_program_may_have_so_many_bytes() {
    // Its heads have a page of their own.
    const PAGE: usize = 0x1000;
    let starts = |len: usize| {
        let its = Small {
            len: len - PAGE,
            ..program(&[], &[ENTERS, LEAVES])
        };
        Program::new(&its.file()).map(drop)
    };
    assert_eq!(starts(100_933_632), Ok(()), "as long as Node's");
    const MOST: usize = 128 << 20;
    assert_eq!(starts(MOST), Ok(()), "as long as one may be");
    let why = starts(MOST + PAGE);
    assert_eq!(why, Err(BadProgram::Place), "one page too many");
}
/// A stack that no place has room for is refused before there is a machine.
#[test]
fn a_stack_may_be_so_long_and_no_longer() {
    let mut file = kept("hello_console.exe");
    // "Optional Header Windows-Specific Fields": `SizeOfStackReserve` lies 72 bytes behind the optional header's beginning.
    let heads = usize::from(file[0x3c]) + (usize::from(file[0x3d]) << 8);
    let reserve = heads + 24 + 72;
    assert_eq!(file[reserve..][..8], *bytes_of(&0x10_0000u64));
    let mut with = |bytes: u64| {
        file[reserve..][..8].copy_from_slice(bytes_of(&bytes));
        laid_out(&file, &[]).map(drop)
    };
    assert_eq!(with(LONGEST_STACK), Ok(()));
    for wants in [LONGEST_STACK + 1, u64::MAX] {
        assert_eq!(with(wants), Err(BadProgram::Place));
    }
}
/// `hello_console` needs our `kernel32`. With a file that only calls itself so, one can see what is missing there.
#[test]
fn a_missing_import_is_named() {
    let mut file = kept("hello_console.exe");
    let name = b"WriteFile\0";
    let at = file.windows(name.len()).position(|its| its == name);
    let at = at.expect("the import's name");
    file[at..at + 5].copy_from_slice(b"Erase");
    let done = laid_out(&file, &[]).map(drop);
    let why = done.expect_err("it has been laid out");
    let missing = BadProgram::Missing {
        library: "KERNEL32.dll".into(),
        function: "EraseFile".into(),
    };
    assert_eq!(
        why.to_string().to_lowercase(),
        missing.to_string().to_lowercase()
    );
}
/// `WSAStartup` is number 1 in our library and 115 on Windows, where 1 is `accept` (`library_numbers.json`). A library that isn't there is missing, as before.
#[test]
fn a_number_is_the_one_that_windows_has() {
    let file = kept("winsock_start.exe");
    let name = b"WSAStartup\0";
    let at = file.windows(name.len()).position(|its| its == name);
    // Two bytes come before a name.
    let at = at.expect("the import's name") - 2;
    let heads = PeHeaders::parse(&file).expect("a program");
    let part = heads.sections.iter().find(|part| {
        let first = part.pointer_to_raw_data as usize;
        (first..first + part.size_of_raw_data as usize).contains(&at)
    });
    let part = part.expect("its part");
    let place = part.virtual_address.0 as usize + at - part.pointer_to_raw_data as usize;
    let mut entry = [0; 8];
    let mut to = carrick_wire::Writer::new(&mut entry);
    to.put(&(place as u64)).expect("room");
    let entries: Vec<_> = (0..file.len())
        .step_by(8)
        .filter(|at| file[*at..].starts_with(&entry))
        .collect();
    assert_eq!(entries.len(), 2, "the list, and the place for the address");
    let library = || "ws2_32.dll".to_owned();
    for number in [1, 115, 125] {
        let mut file = file.clone();
        for at in &entries {
            let mut to = carrick_wire::Writer::new(&mut file[*at..]);
            to.put(&(1 << 63 | u64::from(number))).expect("room");
        }
        let done = laid_out(&file, &[]).map(drop);
        // Windows' own `WSAStartup`. Nobody knows what 125 is.
        if number == 115 {
            assert_eq!(done, Ok(()));
        } else {
            let why = done.expect_err("it has been laid out");
            let (its, says) = if number == 1 {
                let (library, function) = (library(), "accept".into());
                let its = BadProgram::Missing { library, function };
                (
                    its,
                    "it needs `accept` from ws2_32.dll, and we have no such function",
                )
            } else {
                let its = BadProgram::ByNumber {
                    library: library(),
                    number,
                };
                (
                    its,
                    "it needs function number 125 of ws2_32.dll, and nobody has told us which one that is",
                )
            };
            assert_eq!(why.to_string(), says);
            assert_eq!(why, its);
        }
        let name = b"ws2_32.dll";
        let at = file.windows(name.len()).position(|its| its == name);
        file[at.expect("the library's name")] = b'x';
        let missing = BadProgram::Missing {
            library: "xs2_32.dll".into(),
            function: format!("#{number}"),
        };
        assert_eq!(laid_out(&file, &[]).map(drop), Err(missing));
    }
}
#[test]
fn what_cant_be_said_is_refused() {
    let refuses = |told: Parameters| first(&hello(), &told).err();
    let line = |command_line: String| Parameters {
        command_line,
        ..Parameters::default()
    };
    assert_eq!(refuses(line("x".repeat(LONGEST_COMMAND_LINE))), None);
    for bad in ["x".repeat(LONGEST_COMMAND_LINE + 1), "a\0b".into()] {
        assert_eq!(refuses(line(bad)), Some(BadProgram::CommandLine));
    }
    for bad in ["x".repeat(LONGEST_PATH + 1), "a\0b".into(), String::new()] {
        let bad = Parameters {
            path: bad,
            ..Parameters::default()
        };
        assert_eq!(refuses(bad), Some(BadProgram::Path), "a path that can't be");
    }
    for (name, value) in [("", "x"), ("a=b", "x"), ("a\0", "x"), ("a", "\0")] {
        let bad = Parameters {
            environment: vec![(name.into(), value.into())],
            ..Parameters::default()
        };
        assert_eq!(refuses(bad), Some(BadProgram::Environment), "{name:?}");
    }
    assert!(matches!(laid_out(b"MZ", &[]), Err(BadProgram::File(_))));
}
/// Whoever starts a program says its words in any order. Windows' page about them: "All strings in the environment block must be sorted
/// alphabetically by name. The sort is case-insensitive, Unicode order, without regard to locale" (Changing Environment Variables).
#[test]
fn an_environment_is_in_the_order_of_windows() {
    let words = ["b", "Path", "A", "ä", "P"];
    let told = Parameters {
        environment: words.map(|name| (name.into(), "1".into())).into(),
        ..Parameters::default()
    };
    let launch = first(&hello(), &told).expect("it can start");
    let wants = "A=1\0b=1\0P=1\0Path=1\0ä=1\0\0".encode_utf16();
    let wants: Vec<u8> = wants.flat_map(|unit| bytes_of(&unit).to_vec()).collect();
    // Nobody sends the zeros at the end of a launch: the page has them.
    let last = wants.iter().rposition(|byte| *byte != 0).expect("a letter");
    assert!(
        launch.ends_with(&wants[..=last]),
        "its first list isn't in the order of Windows"
    );
}
/// Whoever makes a launch hears that it can't be, before there is a machine. One zero less, and it fits.
#[test]
fn a_long_launch_is_refused() {
    let with = |len| Parameters {
        environment: vec![("a".into(), "x".repeat(len))],
        ..Parameters::default()
    };
    let len = |of: Result<Vec<u8>, BadProgram>| of.expect("it can start").len();
    let short = 1 << 10;
    let rest = len(first(&hello(), &with(short))) - 2 * short;
    // Each letter has two bytes, and a list ends at a multiple of 8.
    let most = (MOST - rest) / 2;
    let longest = len(first(&hello(), &with(most)));
    assert!((MOST - 8..=MOST).contains(&longest), "{longest} bytes");
    let more = first(&hello(), &with(most + 8));
    assert_eq!(
        more.err(),
        Some(BadProgram::TooLong { most: MOST }),
        "it has a launch"
    );
}
/// Command and payload together may have 1 MiB. What is in the list depends on how many parts a program has and on what it's told, and
/// not on how long the parts are.
#[test]
fn the_list_is_small() {
    let len = right(&hello()).len();
    assert!(len < 4 << 10, "{len} bytes");
}

/// `hello_console.exe` with a description of data for each thread, in zeros that a section of the file has at its end. It says where the first bytes
/// begin and end, where the number goes, where the list of functions is, how many zeros follow, and how the data lies.
fn with_thread_data(says: impl FnOnce(u64) -> [u64; 5]) -> Vec<u8> {
    let mut file = hello();
    let heads = PeHeaders::parse(&file).expect("a program");
    let (off, at) = heads
        .sections
        .iter()
        .find_map(|its| {
            let start = its.pointer_to_raw_data as usize;
            let len = its.size_of_raw_data as usize;
            let at = file[start..start + len]
                .windows(64)
                .rposition(|w| w == [0; 64])?;
            Some((start + at, its.virtual_address.0 + at as u32))
        })
        .expect("zeros in a section");
    let entry = heads.dos.e_lfanew as usize + 4 + 20 + 112 + 9 * 8;
    let at_all = heads.optional.image_base + u64::from(at);
    let mut to = carrick_wire::Writer::new(&mut file[off..off + 64]);
    for word in says(at_all) {
        to.put(&word).expect("it has room");
    }
    // A number that somebody has forgotten there.
    to.put(&u64::MAX).expect("it has room");
    let mut to = carrick_wire::Writer::new(&mut file[entry..entry + 8]);
    to.put(&at).expect("it has room");
    to.put(&40u32).expect("it has room");
    file
}
/// Each file finds its data by its number, so our word counts there, and nothing else in the file changes.
#[test]
fn a_file_learns_its_number() {
    const OWN: u32 = 0x1234_5678;
    let its = Small {
        has_thread_data: true,
        ..program(&[], &[ENTERS, LEAVES])
    };
    let file = its.file();
    let none = &Libraries::default();
    let (plan, before) = reads(&file, None, Wanted::Program, none).expect("a program");
    let mut whole = before.clone();
    plan.numbers_its_data(OWN, &mut whole).expect("it has room");
    let at = plan.tls.as_ref().expect("its data").index_va.as_u64();
    let at = usize::try_from(at - plan.image_base.as_u64()).expect("a place");
    assert_eq!(whole[at..][..4], *bytes_of(&OWN), "another number");
    whole[at..][..4].copy_from_slice(&before[at..][..4]);
    assert!(whole == before, "something else has changed");
}
#[test]
fn thread_data_has_to_be_in_the_file() {
    let refuses =
        |says: fn(u64) -> [u64; 5]| laid_out(&with_thread_data(says), &[]).map(drop).err();
    let no = Some(BadProgram::ThreadLocal);
    assert_eq!(
        refuses(|at| [0, 0, at, 0, 0]),
        None,
        "only zeros, and none of them"
    );
    for (nth, says) in [
        |at| [1, 41, at, 0, 0],
        |at| [at, at + (1 << 30), at, 0, 0],
        |at| [at, u64::MAX, at, 0, 1],
        |at| [at, at, 1, 0, 0],
        |at| [at, at, at + (1 << 30), 0, 0],
        |at| [at, at, u64::MAX, 0, 0],
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(refuses(says), no, "its data is somewhere else ({nth})");
    }
    // There is no room for so much above the first stack.
    let long = refuses(|at| [at, at, at, 0, LONGEST_STACK]);
    assert_eq!(long, Some(BadProgram::Place));
    // Ours have none, and nobody would fill it.
    for Ours { file: ours, .. } in OURS {
        let heads = PeHeaders::parse(ours).expect("a library");
        assert!(heads.data_directory(9).is_none_or(|its| !its.is_present()));
    }
}

/// A file can call its parts whatever it likes, and each of them has room for a number all the same.
#[test]
fn a_part_can_be_called_headers() {
    let mut file = with_thread_data(|at| [at, at + 8, at, 0, 0]);
    let heads = PeHeaders::parse(&file).expect("a program");
    let sections = heads.dos.e_lfanew as usize + 4 + 20 + 112 + 16 * 8;
    for nth in 0..heads.sections.len() {
        file[sections + 40 * nth..][..8].copy_from_slice(b"headers\0")
    }
    let end = laid_out(&file, &[]).map(drop).err();
    assert_eq!(end, None, "a part was taken for the heads");
}

/// The last part of this file lies one page further on, so there is a page of nothing before it.
#[test]
fn thread_data_isnt_in_a_gap() {
    const PAGE: u32 = 4096;
    let heads = PeHeaders::parse(&hello()).expect("a program");
    let base = heads.optional.image_base;
    let last = heads.sections.last().expect("a part").virtual_address.0;
    let gap = base + u64::from(last);
    let laid_out_with = |says: &dyn Fn(u64) -> [u64; 5]| {
        let mut file = with_thread_data(says);
        let mut moves = |at: usize, was: u32| {
            let mut to = carrick_wire::Writer::new(&mut file[at..at + 4]);
            to.put(&(was + PAGE)).expect("it has room")
        };
        let optional = heads.dos.e_lfanew as usize + 4 + 20;
        let sections = optional + 112 + 16 * 8;
        moves(sections + 40 * (heads.sections.len() - 1) + 12, last);
        moves(optional + 56, heads.optional.size_of_image);
        // The list of its functions is in the last part.
        let functions = heads.data_directory(3).expect("its functions");
        moves(optional + 112 + 3 * 8, functions.virtual_address.0);
        laid_out(&file, &[]).map(drop).err()
    };
    let no = Some(BadProgram::ThreadLocal);
    assert_eq!(laid_out_with(&|at| [at, at + 8, at, 0, 0]), None);
    assert_eq!(laid_out_with(&|at| [base, base + 8, at, 0, 0]), None);
    for (from, to) in [(gap, gap + 8), (gap - 8, gap + 1), (gap + 4095, gap + 4097)] {
        let end = laid_out_with(&|at| [from, to, at, 0, 0]);
        assert_eq!(end, no, "nobody can read there: {from:#x}");
    }
    for number in [gap, gap - 3, gap + 4093, base, base + 0x200] {
        let end = laid_out_with(&|at| [at, at + 8, number, 0, 0]);
        assert_eq!(end, no, "no place for a number: {number:#x}");
    }
}

/// What the reader lets pass is still somebody's file: where it wants to lie, how long it is, and what overlaps.
#[test]
fn whatever_its_heads_say_there_is_an_answer() {
    let mut program = hello();
    let heads = PeHeaders::parse(&program).expect("a program");
    let len = usize::try_from(heads.optional.size_of_headers).expect("its heads");
    let mut refused = 0;
    for at in 0..len {
        let was = program[at];
        for bit in 0..8 {
            program[at] = was ^ (1 << bit);
            refused += usize::from(first(&program, &Parameters::default()).is_err());
        }
        program[at] = was;
    }
    assert!(refused > 0, "nothing that a head says matters");
    assert!(
        first(&program, &Parameters::default()).is_ok(),
        "the file isn't as it was"
    );
}
/// The blocks of the thread and of the process are in the file, so they have the same bytes in each launch, whatever it's told.
#[test]
fn a_launch_brings_only_what_the_program_is_told() {
    let program = Program::new(&hello()).expect("it can start");
    let secret = Parameters {
        path: r"C:\secret.exe".into(),
        command_line: "secret line".into(),
        environment: vec![("SECRET".into(), "value".into())],
        ..Parameters::default()
    };
    let one = program.layout.list(&secret, &[]).expect("it can start");
    let other = program.layout.list(&Parameters::default(), &[]);
    let other = other.expect("it can start");
    let [one, other] = [&one, &other].map(|its| Image::read(its).expect("an image"));
    assert_eq!(one.start(), other.start());
    let shared = |its: &Image<'_>| -> Vec<_> {
        let parts = its.parts();
        parts.filter(|its| its.lie == Lie::InTheFile).collect()
    };
    let same = shared(&one);
    assert_eq!(same, shared(&other), "a launch has a part of its own");
    for at in [THREAD_AT, PROCESS_AT] {
        let is_there = same.iter().any(|part| part.pages.start.get() == at);
        assert!(is_there, "each launch brings {at:#x}");
    }
    for its in [one, other] {
        let own: Vec<_> = its
            .parts()
            .filter(|its| its.lie == Lie::InTheLaunch)
            .collect();
        let places: Vec<_> = own.iter().map(|part| part.pages.start.get()).collect();
        assert_eq!(places, [PARAMETERS_AT]);
    }
}
/// It's for reading only. It names itself, and nothing that a launch has brought.
#[test]
fn a_program_has_the_list_of_its_own_parts() {
    let (layout, bytes) = laid_out(&hello(), &[]).expect("it can start");
    let (_, parts) = listed(&layout);
    let list = parts.iter().find(|part| part.pages.start.get() == BASE_AT);
    let list = list.expect("the list");
    assert_eq!(list.rights, Some(READ), "the program can change it");
    let there = bytes.get(list.bytes.from() as usize..).expect("its bytes");
    assert_eq!(there.get(..list.bytes.len() as usize), Some(&*layout.list));
    assert!(parts.iter().all(|part| part.lie == Lie::InTheFile));
}
/// Whoever starts a program with too many parts hears that, and not that something lies in a wrong place. What the program is told is one part more, and so is the
/// list itself.
#[test]
fn the_parts_of_all_files_have_a_limit() {
    let (layout, _) = laid_out(&hello(), &[]).expect("it can start");
    let (start, all) = listed(&layout);
    let first = all.first().expect("a part");
    let with = |count: usize| {
        let one = |nth: usize| Part {
            pages: VaRange {
                start: UserVa::new(STACK_AT + (nth * PAGE) as u64).expect("a place"),
                pages: Pages(1),
            },
            rights: Some(READ),
            begins: Some(Region::Own),
            bytes: Stretch::NOTHING,
            ..*first
        };
        let parts = Parts {
            all: (0..count).map(one).collect(),
            bytes: Vec::new(),
        };
        with_its_list(start, parts).map(drop)
    };
    let most = usize::try_from(Image::MOST_PARTS).expect("a count") - 2;
    assert_eq!(with(most), Ok(()));
    let too_much = Err(BadProgram::TooManyParts);
    assert_eq!(with(most + 1), too_much, "it's told something else");
}
