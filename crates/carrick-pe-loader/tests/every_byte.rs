//! Whatever a file says, the reader has an answer: what is in it, or what is wrong with it. It never panics, and it never asks for much
//! more memory than the file is long.
#[expect(dead_code, reason = "others use the rest")]
mod common;
#[expect(dead_code, reason = "others use the rest")]
mod made;

use carrick_pe_loader::{
    parse_all_imports, parse_export_directory, ExportError, ImportError, MappingPlan, PeError,
    PeHeaders, PeLoader, StubExportProvider, VirtualAddress,
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    fs, panic,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    thread,
};

/// Counts what each thread has, and the most that it had.
struct Counts;
thread_local! {
    static HAS: Cell<usize> = const { Cell::new(0) };
    static MOST: Cell<usize> = const { Cell::new(0) };
}
impl Counts {
    fn change(before: usize, after: usize) {
        // Another thread may let go of what this one has got, and a thread that ends has no cells any more.
        let _gone = HAS.try_with(|has| {
            let now = has.get().saturating_sub(before).saturating_add(after);
            has.set(now);
            let _gone = MOST.try_with(|most| most.set(most.get().max(now)));
        });
    }
}
// SAFETY: it hands everything on to the system's.
unsafe impl GlobalAlloc for Counts {
    unsafe fn alloc(&self, what: Layout) -> *mut u8 {
        Counts::change(0, what.size());
        System.alloc(what)
    }
    unsafe fn dealloc(&self, at: *mut u8, what: Layout) {
        Counts::change(what.size(), 0);
        System.dealloc(at, what)
    }
    unsafe fn realloc(&self, at: *mut u8, what: Layout, len: usize) -> *mut u8 {
        Counts::change(what.size(), len);
        System.realloc(at, what, len)
    }
}
#[global_allocator]
static ALLOCATOR: Counts = Counts;

/// The most that somebody had in this thread while `run` ran, on top of what there was before.
fn most_during(run: impl FnOnce()) -> usize {
    let before = HAS.get();
    MOST.set(before);
    run();
    MOST.get() - before
}

/// It finds every function. With one that finds none, a file's imports would be the last thing that anybody looks at.
fn loader() -> PeLoader {
    PeLoader::new(StubExportProvider::with_synthetic_fallback(1 << 32))
}
/// A library lies somewhere else than it wants to, and only then somebody looks at its relocations.
fn elsewhere() -> PeLoader {
    loader().with_base(VirtualAddress::new(0x7ffd_0000_0000))
}
/// All that the reader can be asked about a file.
fn read(file: &[u8]) {
    for loader in [loader(), elsewhere()] {
        let _answer = loader.load(file).map(|plan| {
            // Whoever makes room for a program looks first how much that is.
            if plan.total_virtual_size <= ROOM as u64 {
                ROOMS.with_borrow_mut(|room| {
                    let _answer = plan.apply_to_buffer(file, room);
                })
            }
        });
    }
    if let Ok(heads) = PeHeaders::parse(file) {
        let _answer = parse_export_directory(&heads, file);
        let _answer = parse_all_imports(&heads, file);
    }
    if let Ok(heads) = PeHeaders::parse_raw(file) {
        let _answer = heads.validate(file.len());
    }
}
const ROOM: usize = 1 << 20;
thread_local! {
    static ROOMS: std::cell::RefCell<Vec<u8>> = std::cell::RefCell::new(vec![0; ROOM]);
}

/// A list of what is in the file may be longer than the file, because each entry has a type and a name of its own here. But only by a
/// factor that nobody can choose.
fn allowed(file: usize) -> usize {
    (64 << 10) + 64 * file
}

/// What is wrong with the answer to this file, if anything is.
fn trouble(file: &[u8]) -> Option<String> {
    let mut panicked = false;
    // The room is ours, and not the reader's.
    ROOMS.with(|_| ());
    let most = most_during(|| panicked = panic::catch_unwind(|| read(file)).is_err());
    if panicked {
        Some("the reader panics".into())
    } else if most > allowed(file.len()) {
        Some(format!("the reader asks for {most} bytes"))
    } else {
        None
    }
}

/// All programs and libraries that we keep, and some that have what these don't have: relocations, delayed imports, thread-local data.
fn files() -> Vec<(String, Vec<u8>)> {
    let kept = fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../programs"));
    let mut all: Vec<_> = kept
        .expect("the kept programs")
        .map(|one| one.expect("a file").path())
        .map(|path| (path.display().to_string(), fs::read(&path).expect("it")))
        .collect();
    let hello = common::kept("hello_console.exe");
    all.push(("with relocations".into(), made::with_relocations(&hello)));
    all.push(("with thread-local data".into(), made::with_tls(&hello)));
    all.push(("with delayed imports".into(), made::with_delayed(&hello)));
    let names = [(0, 0), (4, 1), (8, 0)];
    let named = made::with_named(&hello, 7, 2, &names, b"one\0two\0uno\0");
    all.push(("with two names".into(), named));
    all.sort();
    all
}

/// Changes one byte after the other, to each of these values, and asks for an answer every time.
fn change_each(name: &str, file: &[u8], values: impl Fn(u8) -> Vec<u8> + Sync) -> Vec<String> {
    let next = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let work = || {
        let mut file = file.to_vec();
        let mut found = Vec::new();
        loop {
            let at = next.fetch_add(1, Relaxed);
            let Some(&was) = file.get(at) else {
                return found;
            };
            for value in values(was) {
                file[at] = value;
                if let Some(why) = trouble(&file) {
                    found.push(format!("{name}, byte {at:#x} as {value:#x}: {why}"))
                }
            }
            file[at] = was;
        }
    };
    thread::scope(|scope| {
        let all: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        all.into_iter()
            .flat_map(|one| one.join().expect("it ends"))
            .collect()
    })
}

fn no_trouble(found: &[String]) {
    let first: Vec<_> = found.iter().step_by(found.len() / 20 + 1).collect();
    assert!(
        found.is_empty(),
        "{} changed files have no answer: {first:#?}",
        found.len()
    );
}

/// Otherwise the test below could pass because nobody looks into these parts of a file.
#[test]
fn the_files_have_all_that_can_be_read() {
    let hello = common::kept("hello_console.exe");
    fn plan(file: &[u8]) -> MappingPlan<'_> {
        elsewhere().load(file).expect("it's a good file")
    }
    let its = made::with_relocations(&hello);
    assert_eq!(plan(&its).relocations.iter().count(), 2);
    let its = made::with_delayed(&hello);
    assert_eq!(plan(&its).delay_imports.len(), 1);
    let its = made::with_tls(&hello);
    let its = plan(&its).tls.expect("its data");
    assert_eq!(its.callbacks.len(), 2);
}
/// Each bit alone, and the values at the ends. That finds a check that is missing: too large, too small, zero, or with another sign.
#[test]
fn each_byte_of_every_file_may_be_wrong() {
    let mut found = Vec::new();
    for (name, file) in files() {
        assert_eq!(trouble(&file), None, "{name}");
        found.extend(change_each(&name, &file, |was| {
            let mut all: Vec<_> = (0..8).map(|bit| was ^ (1 << bit)).collect();
            all.extend([0, 1, 0x7f, 0x80, 0xff]);
            all
        }));
    }
    no_trouble(&found);
}

/// The table is read where it lies, once to check it and once to use it. So its length costs no memory.
#[test]
fn relocations_need_no_memory() {
    let hello = common::kept("hello_console.exe");
    let asked = |times| {
        let file = made::with_one_place(&hello, times);
        most_during(|| {
            let plan = elsewhere().load(&file).expect("a good program");
            assert_eq!(plan.relocations.iter().count(), times);
        })
    };
    assert_eq!(
        asked(2),
        asked(100_000),
        "a long table asks for more memory"
    );
}
/// The specification says that the distance is added to what is at the place, and so it's added as often as the table says.
#[test]
fn each_relocation_adds_the_distance() {
    let hello = common::kept("hello_console.exe");
    let word = |times, elsewhere: u64| {
        let file = made::with_one_place(&hello, times);
        let wanted = PeHeaders::parse(&file)
            .expect("good heads")
            .optional
            .image_base;
        let place = VirtualAddress::new(wanted + elsewhere);
        let plan = loader()
            .with_base(place)
            .load(&file)
            .expect("a good program");
        let mut memory = vec![0; plan.total_virtual_size as usize];
        plan.apply_to_buffer(&file, &mut memory).expect("it fits");
        let its = memory[0x1000..].first_chunk().expect("eight bytes");
        u64::from_le_bytes(*its)
    };
    let was = word(1, 0);
    assert_eq!(word(1, 0x10000), was.wrapping_add(0x10000));
    assert_eq!(word(3, 0x10000), was.wrapping_add(0x30000));
}
/// A thousand functions, and the name of each is the same text, which is nearly as long as the file.
#[test]
fn a_name_counts_as_often_as_it_is_used() {
    const FUNCTIONS: u32 = 1000;
    let hello = common::kept("hello_console.exe");
    let file = made::with_exports(&hello, FUNCTIONS, |_| 0, &[b'a'; 60_000]);
    assert_eq!(trouble(&file), None);
    let heads = PeHeaders::parse(&file).expect("good heads");
    let why = parse_export_directory(&heads, &file).expect_err("a long name was copied each time");
    assert!(matches!(why, ExportError::NamesTooLong { .. }), "{why}");
    // As many functions, each with its own name.
    let names: Vec<_> = (0..FUNCTIONS)
        .flat_map(|n| format!("name{n:04}\0").into_bytes())
        .collect();
    let file = made::with_exports(&hello, FUNCTIONS, |n| n * 9, &names);
    let heads = PeHeaders::parse(&file).expect("good heads");
    let its = parse_export_directory(&heads, &file).expect("each has its own name");
    let its = its.expect("exports");
    assert_eq!(its.exports.len(), 1000);
    assert!(its.find_by_name("name0999").is_some());
}
/// The last list of imports goes on until the file ends. Without a zero nobody knows whether something is missing.
#[test]
fn an_import_list_has_an_end() {
    let file = made::without_an_end(&common::kept("hello_console.exe"));
    let why = loader()
        .load(&file)
        .expect_err("a list without an end was read");
    assert!(
        matches!(why, PeError::Import(ImportError::NoEnd { .. })),
        "{why}"
    );
}
#[test]
fn a_section_lies_in_the_file() {
    let file = common::kept("hello_console.exe");
    let cut = &file[..file.len() - 1];
    let why = PeHeaders::parse(cut).expect_err("a section goes past the end of the file");
    assert!(matches!(why, PeError::InvalidSectionBounds { .. }), "{why}");
}
