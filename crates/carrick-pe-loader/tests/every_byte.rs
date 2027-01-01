//! Whatever a file says, the reader has an answer: what is in it, or what is wrong with it. It never panics, and it never asks for much
//! more memory than the file is long.
#[expect(dead_code, reason = "others use the rest")]
mod common;
mod looks;
#[expect(dead_code, reason = "others use the rest")]
mod made;
// `looks` has a hook of this list.
#[cfg(carrick_planted)]
use carrick_pe_loader::mistakes;

use carrick_pe_loader::{
    parse_all_imports, parse_delay_import_directory, parse_export_directory, ExportDirectoryInfo,
    ExportError, ImportError, MappingPlan, PeError, PeHeaders, PeLoader, RawImport, SectionHeader,
    StubExportProvider, VirtualAddress,
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    panic,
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
/// One answer of the reader about a file.
#[derive(Debug, PartialEq)]
enum Said<'f> {
    Loads(Result<MappingPlan<'f>, PeError>),
    Heads(Result<PeHeaders, PeError>),
    Exports(Result<Option<ExportDirectoryInfo>, ExportError>),
    Imports(Result<Vec<RawImport>, ImportError>),
    /// The heads before anybody has checked them, and what the check says.
    Unchecked(Result<PeHeaders, PeError>, Option<Result<(), PeError>>),
}
/// All that the reader can be asked about a file, one after the other.
fn asks<'f>(file: &'f [u8], mut then: impl FnMut(Said<'f>)) {
    for loader in [loader(), elsewhere()] {
        then(Said::Loads(loader.load(file)))
    }
    let heads = PeHeaders::parse(file);
    if let Ok(heads) = &heads {
        then(Said::Exports(parse_export_directory(heads, file)));
        then(Said::Imports(parse_all_imports(heads, file)))
    }
    then(Said::Heads(heads));
    let heads = PeHeaders::parse_raw(file);
    let checked = heads.as_ref().ok().map(|heads| heads.validate(file.len()));
    then(Said::Unchecked(heads, checked))
}
/// Asks for all of it, and forgets each answer at once.
fn read(file: &[u8]) {
    asks(file, |said| {
        // Whoever makes room for a program looks first how much that is.
        match said {
            Said::Loads(Ok(plan)) if plan.total_virtual_size <= ROOM as u64 => ROOMS
                .with_borrow_mut(|(room, other)| {
                    let base = plan.image_base;
                    let len = plan.total_virtual_size as usize;
                    let wanted = plan.apply_to_buffer(file, &mut room[..len]);
                    drop(plan);
                    let found = made::in_place(&loader().with_base(base), file, &mut other[..len]);
                    assert_eq!(
                        found.is_ok(),
                        wanted.is_ok(),
                        "it has another answer in its place"
                    );
                    if wanted.is_ok() {
                        assert!(
                            other[..len] == room[..len],
                            "it isn't the same in its place"
                        )
                    }
                }),
            _ => {}
        }
    })
}
/// The same, but the program isn't copied into its place. A copy takes all bytes as they are, and so no answer depends on them. Only the table of
/// what has to be moved is read once more on the way.
fn read_without_a_copy(file: &[u8]) {
    asks(file, |said| {
        if let Said::Loads(Ok(plan)) = said {
            let _moved = plan.relocations.iter().count();
        }
    })
}
const ROOM: usize = 1 << 20;
thread_local! {
    static ROOMS: std::cell::RefCell<(Vec<u8>, Vec<u8>)> = std::cell::RefCell::new((vec![0; ROOM], vec![0; ROOM]));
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

/// Which bytes of a file are changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Changes {
    /// Each one, whether the reader looks at it or not. So these files show what is right without anybody who measures that.
    All,
    /// Those that the reader looks at, and what lies close between them. [`what_is_left_out_changes_no_answer`] holds for the others.
    LookedAt,
    /// Every 61st of those.
    ///
    /// Go's linker makes `shelf_tests.exe` of the same sections as `go_prints_a_line.exe`, which has all of them changed. It's only longer. All of
    /// its bytes would take three times as long as all other files together.
    AFew,
}
/// All programs and libraries that we keep, and some that have what these don't have: relocations, delayed imports, thread-local data.
fn files() -> Vec<(String, Vec<u8>, Changes)> {
    // Their names come from the list. Something else may lie in the folder.
    let list = common::programs().list().expect("the list");
    let names = list.names();
    let mut all: Vec<_> = names
        .map(|name| {
            let changes = match name {
                "hello_console.exe" => Changes::All,
                "shelf_tests.exe" => Changes::AFew,
                _ => Changes::LookedAt,
            };
            (name.to_owned(), common::kept(name), changes)
        })
        .collect();
    assert!(!all.is_empty(), "nobody has looked at anything");
    let hello = common::kept("hello_console.exe");
    let names = [(0, 0), (4, 1), (8, 0)];
    let named = made::with_named(&hello, 7, 2, &names, b"one\0two\0uno\0");
    for (name, file) in [
        ("with relocations", made::with_relocations(&hello)),
        ("with thread-local data", made::with_tls(&hello)),
        ("with delayed imports", made::with_delayed(&hello)),
        ("with two names", named),
    ] {
        all.push((name.into(), file, Changes::All))
    }
    all.sort();
    all
}

/// The bytes of a file that the reader looks at, and some between them. It never sees the others, or only copies them.
fn looked_at(file: &[u8]) -> Vec<usize> {
    looks::looked_at(file, read_without_a_copy)
}
fn which(name: &str, file: &[u8], changes: Changes) -> Vec<usize> {
    if changes == Changes::All {
        return (0..file.len()).collect();
    }
    let looked = looked_at(file);
    let (len, left_out) = (file.len(), file.len() - looked.len());
    println!(
        "{name}: the reader never looks at what {left_out} of {len} bytes say, so they stay as they are"
    );
    let step = if changes == Changes::AFew { 61 } else { 1 };
    looked.into_iter().step_by(step).collect()
}

/// Changes one byte after the other, to each of these values, and asks for an answer every time.
fn change_each(
    name: &str,
    file: &[u8],
    which: &[usize],
    values: impl Fn(u8) -> Vec<u8> + Sync,
) -> Vec<String> {
    let next = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let work = || {
        let mut file = file.to_vec();
        let mut found = Vec::new();
        loop {
            let Some(&at) = which.get(next.fetch_add(1, Relaxed)) else {
                return found;
            };
            let was = file[at];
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
    let heads = PeHeaders::parse(&its).expect("good heads");
    let delayed = parse_delay_import_directory(&heads, &its).expect("a good list");
    assert_eq!(delayed.len(), 1);
    let its = made::with_tls(&hello);
    let its = plan(&its).tls.expect("its data");
    assert_eq!(its.callbacks_count, 2);
}
/// Each bit alone, and the values at the ends. That finds a check that is missing: too large, too small, zero, or with another sign.
#[test]
fn each_byte_of_every_file_may_be_wrong() {
    let mut all = Vec::new();
    for (name, file, changes) in files() {
        assert_eq!(trouble(&file), None, "{name}");
        let which = which(&name, &file, changes);
        all.push((name, file, which));
    }
    // After each change, the reader looks at all of these again.
    let work = |which: &[usize]| which.len() * which.len();
    let long: Vec<_> = all
        .iter()
        .map(|(name, _, which)| (work(which), name))
        .collect();
    let sum: usize = long.iter().map(|(work, _)| work).sum();
    println!("{sum} of {MOST_WORK}");
    assert!(
        sum <= MOST_WORK,
        "this takes too long: {sum} of {MOST_WORK}. The time grows with the square of the bytes that the reader looks at, and each planted \
         mistake that this test notices needs it twice, within 300 seconds. So change fewer bytes of the largest file, and say which: {:?}",
        long.iter().max()
    );
    let mut found = Vec::new();
    for (name, file, which) in all {
        found.extend(change_each(&name, &file, &which, |was| {
            let mut all: Vec<_> = (0..8).map(|bit| was ^ (1 << bit)).collect();
            all.extend([0, 1, 0x7f, 0x80, 0xff]);
            all
        }));
    }
    no_trouble(&found);
}
/// The test above leaves out what the reader never looks at. Here all of that is changed at once, in every file, and each answer stays the same. So if
/// whoever measures it forgets a byte that matters, this fails.
#[test]
fn what_is_left_out_changes_no_answer() {
    fn all_said(file: &[u8]) -> Vec<Said<'_>> {
        let mut all = Vec::new();
        asks(file, |said| all.push(said));
        all
    }
    let mut left_out = 0;
    for (name, file, _) in files() {
        let mut other: Vec<u8> = file.iter().map(|byte| !byte).collect();
        for at in looked_at(&file) {
            other[at] = file[at]
        }
        left_out += file
            .iter()
            .zip(&other)
            .filter(|(is, was)| is != was)
            .count();
        let (as_it_is, changed) = (all_said(&file), all_said(&other));
        // Two whole answers are too long to read.
        let differs = as_it_is.iter().zip(&changed).position(|(a, b)| a != b);
        let same = as_it_is.len() == changed.len() && differs.is_none();
        assert!(
            same,
            "{name}: an answer depends on a byte that is left out, number {differs:?}"
        );
        assert_eq!(trouble(&other), None, "{name} with other bytes");
    }
    assert!(left_out > 0, "nothing was left out");
}
/// The most that [`each_byte_of_every_file_may_be_wrong`] may do: bytes that are changed times bytes that are read again, each time with all values. It's twice what the
/// files here needed as the first large one came. That took 80 seconds on 4 CPUs.
const MOST_WORK: usize = 60_000_000_000;

/// The reader never writes to a file. If it did, the test above would have to end, and not hang.
#[test]
fn a_write_to_the_file_ends_the_test() {
    let how = looks::ends_with(&[1; 100], |file| {
        // SAFETY: it isn't: nobody may write there. That is what the CPU says, too.
        unsafe { file.as_ptr().cast_mut().write_volatile(2) }
    });
    assert_eq!(how, libc::SIGSEGV, "a write to the file");
}
/// Otherwise the test above could pass because it leaves out what the reader needs.
#[test]
fn a_large_file_is_changed_where_it_is_read() {
    let file = common::kept("go_prints_a_line.exe");
    let which = which("Go's", &file, Changes::LookedAt);
    let heads = PeHeaders::parse(&file).expect("good heads");
    let imports = heads.data_directory(1).expect("it calls functions");
    let imports = imports.virtual_address.0;
    let its = |one: &&SectionHeader| one.virtual_address.0 <= imports;
    let section = heads.sections.iter().rfind(its).expect("a section");
    let imports = section.pointer_to_raw_data + imports - section.virtual_address.0;
    let imports = imports as usize;
    let new_heads = usize::from(file[0x3c]) + (usize::from(file[0x3d]) << 8);
    // "Section Table": 40 bytes each, behind heads of 24 and 240 bytes.
    let sections_end = new_heads + 24 + 240 + 40 * heads.sections.len();
    for at in [0, 0x3c, new_heads, sections_end - 1, imports, imports + 19] {
        assert!(which.contains(&at), "nobody changes byte {at:#x}");
    }
    // It's a program's code, and nobody reads that here.
    let code = &heads.sections[0];
    let code = code.pointer_to_raw_data as usize + code.size_of_raw_data as usize / 2;
    assert!(!which.contains(&code), "somebody looks at {code:#x}");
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
/// The list is only checked: does it end in the file? So its length costs no memory either.
#[test]
fn callbacks_need_no_memory() {
    let hello = common::kept("hello_console.exe");
    let asked = |count| {
        let file = made::with_callbacks(&hello, 40, &vec![0x1000; count], 48 + 8 * count);
        most_during(|| {
            let plan = elsewhere().load(&file).expect("a good program");
            assert_eq!(plan.tls.expect("its data").callbacks_count, count);
        })
    };
    assert_eq!(asked(2), asked(100_000), "a long list asks for more memory");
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
/// `late_ends.json`: the last four bytes of a page and the first four of the next are one address, and it moves with the program.
#[test]
fn an_address_may_lie_on_two_pages() {
    // Its code has more than two pages.
    let file = made::with_place_at(&common::kept("late_libraries.exe"), (0x1000, 0xffc), 1);
    let wanted = PeHeaders::parse(&file).expect("good heads");
    let wanted = wanted.optional.image_base;
    let word = |elsewhere: u64| {
        let place = VirtualAddress::new(wanted + elsewhere);
        let plan = loader().with_base(place).load(&file);
        let plan = plan.expect("a good program");
        let mut memory = vec![0; plan.total_virtual_size as usize];
        plan.apply_to_buffer(&file, &mut memory).expect("it fits");
        let its = memory[0x1ffc..].first_chunk().expect("eight bytes");
        u64::from_le_bytes(*its)
    };
    // All eight bytes count.
    let far = 0x7_1234_0000;
    assert_eq!(word(far), word(0).wrapping_add(far))
}
/// A thousand functions, and the name of each is the same text. A single one of them is short enough.
#[test]
fn a_name_counts_as_often_as_it_is_used() {
    const FUNCTIONS: u32 = 1000;
    let hello = common::kept("hello_console.exe");
    let file = made::with_exports(&hello, FUNCTIONS, |_| 0, &[b'a'; 1000]);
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
/// Two sections in one page would have to share its rights.
#[test]
fn a_section_begins_with_a_page() {
    let mut file = common::kept("hello_console.exe");
    let heads = PeHeaders::parse(&file).expect("a good program");
    // It's the last one, and the program gets a page more, so nothing else is wrong with it. "VirtualAddress" is 12 bytes into its entry, and "SizeOfImage" 80 into the heads.
    let its = heads.sections.iter().max_by_key(|its| its.virtual_address);
    let its = its.expect("a section");
    let text = its.name.as_bytes();
    let entry = file.windows(text.len()).position(|part| part == text);
    let entry = entry.expect("the table of sections");
    let was = its.virtual_address.0;
    file[entry + 12..entry + 16].copy_from_slice(&(was + 16).to_le_bytes());
    let begins = u32::from_le_bytes(file[0x3c..0x40].try_into().expect("four bytes"));
    let size = begins as usize + 80;
    let longer = heads.optional.size_of_image + heads.optional.section_alignment;
    file[size..size + 4].copy_from_slice(&longer.to_le_bytes());
    let why = PeHeaders::parse(&file).expect_err("a section begins 16 bytes behind a page");
    assert!(matches!(why, PeError::InvalidSectionBounds { .. }), "{why}");
}
#[test]
fn a_section_lies_in_the_file() {
    let file = common::kept("hello_console.exe");
    let cut = &file[..file.len() - 1];
    let why = PeHeaders::parse(cut).expect_err("a section goes past the end of the file");
    assert!(matches!(why, PeError::InvalidSectionBounds { .. }), "{why}");
}
