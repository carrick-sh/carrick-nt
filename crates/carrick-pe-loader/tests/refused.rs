//! What is wrong in a file's tables is an error with a name. Nobody loads the program as if nothing were wrong.
#[expect(dead_code, reason = "others use the rest")]
mod common;
#[expect(dead_code, reason = "others use the rest")]
mod made;

use carrick_nt_abi::Rva;
use carrick_pe_loader::headers::IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT;
use carrick_pe_loader::{
    parse_delay_import_directory, parse_export_directory, parse_import_directory,
    ExportDirectoryInfo, ExportError, ExportTarget, ImportError, MappingPlan, PeError, PeHeaders,
    PeLoader, RawImport, RelocationError, StubExportProvider, TlsDirectoryInfo, TlsError,
    VirtualAddress, MAX_IMPORTS,
};

fn hello() -> Vec<u8> {
    common::kept("hello_console.exe")
}
fn load(file: &[u8]) -> Result<MappingPlan<'_>, PeError> {
    PeLoader::new(StubExportProvider::with_synthetic_fallback(1 << 32)).load(file)
}
fn exports(file: &[u8]) -> Result<ExportDirectoryInfo, ExportError> {
    let heads = PeHeaders::parse(file).expect("good heads");
    parse_export_directory(&heads, file).map(|its| its.expect("exports"))
}

/// Microsoft says so on its page about `IMAGE_FILE_HEADER`: "the Windows loader limits the number of sections to 96".
#[test]
fn a_program_has_at_most_96_sections() {
    let file = made::with_sections(&hello(), 96);
    let most = load(&file).expect("Windows loads that many");
    // The heads have a region of their own.
    assert_eq!(most.regions.len(), 97);
    let why = load(&made::with_sections(&hello(), 97)).expect_err("a program has 97 sections");
    assert!(
        matches!(why, PeError::TooManySections { count: 97, .. }),
        "{why}"
    );
}

#[test]
fn a_function_may_have_two_names() {
    let names = [(0, 0), (4, 1), (8, 0)];
    let file = made::with_named(&hello(), 7, 2, &names, b"one\0two\0uno\0");
    let its = exports(&file).expect("a good list");
    for (name, number, at) in [("one", 7, 0x1000), ("uno", 7, 0x1000), ("two", 8, 0x1001)] {
        let found = its.find_by_name(name);
        let found = found.unwrap_or_else(|| panic!("nobody finds the function by the name {name}"));
        assert_eq!(
            (found.ordinal, &found.target),
            (number, &ExportTarget::Rva(Rva(at)))
        );
        assert_eq!(its.find_by_ordinal(number), Some(found));
    }
    assert_eq!(its.exports.len(), 2);
}
/// `GetProcAddress` says that a name must be written as the library has it, large letters and small ones.
#[test]
fn a_name_has_its_large_and_small_letters() {
    let file = made::with_named(&hello(), 1, 2, &[(0, 0), (4, 1)], b"One\0one\0");
    let its = exports(&file).expect("a good list");
    let number = |name| its.find_by_name(name).map(|it| it.ordinal);
    assert_eq!(
        ["One", "one", "ONE"].map(number),
        [Some(1), Some(2), None],
        "one name was taken for another"
    );
}
#[test]
fn a_name_belongs_to_a_function() {
    let file = made::with_named(&hello(), 1, 2, &[(0, 0), (4, 2)], b"one\0two\0");
    let why = exports(&file).expect_err("a name for no function was read");
    assert!(
        matches!(why, ExportError::NameWithoutFunction { index: 2 }),
        "{why}"
    );
}
#[test]
fn a_function_has_a_number_of_16_bits() {
    let last = made::with_named(&hello(), 0xfffe, 2, &[], b"");
    let last = exports(&last).expect("the last two numbers");
    assert!(last.find_by_ordinal(0xffff).is_some());
    let file = made::with_named(&hello(), 0xffff, 2, &[], b"");
    let why = exports(&file).expect_err("a number has 17 bits");
    assert!(
        matches!(why, ExportError::NumberTooLarge { base: 0xffff }),
        "{why}"
    );
}
/// The table of names, or that of their numbers, lies partly behind the file's end.
#[test]
fn the_list_of_names_lies_in_the_file() {
    let good = made::with_named(&hello(), 1, 1, &[(0, 0)], b"one\0");
    let heads = PeHeaders::parse(&good).expect("good heads");
    let its = heads.data_directory(0).expect("exports").virtual_address;
    let at = made::offset(&heads, its);
    // The section has 512 bytes in the file, and only 2 of them are left.
    let end = Rva(its.0 + 510);
    for (word, table) in [(32, "Name Pointer Table"), (36, "Ordinal Table")] {
        let mut file = good.clone();
        file[at + word..at + word + 4].copy_from_slice(&end.0.to_le_bytes());
        // Two names, so that the second number is missing too.
        file[at + 24] = 2;
        match exports(&file).expect_err("a table was cut off") {
            ExportError::UnmappedRva { rva, context } => {
                assert!(rva == end && context.starts_with(table), "{rva} {context}")
            }
            why => panic!("{why}"),
        }
    }
}

/// Nobody can ask for a longer name than an import has, or for more functions than there are numbers.
#[test]
fn a_list_of_exports_has_limits() {
    let named = |len: usize| {
        let mut names = vec![b'a'; len];
        names.push(0);
        exports(&made::with_named(&hello(), 1, 1, &[(0, 0)], &names))
    };
    let its = named(1024).expect("the longest name");
    assert!(its.find_by_name(&"a".repeat(1024)).is_some());
    for len in [1025, 100_000] {
        let why = named(len).expect_err("a name with 1,025 bytes");
        assert!(
            matches!(why, ExportError::NameTooLong { limit: 1024, .. }),
            "{why}"
        );
    }
    let many = |count: usize| {
        exports(&made::with_named(
            &hello(),
            1,
            1,
            &vec![(0, 0); count],
            b"\0",
        ))
    };
    assert!(many(1 << 16).is_ok());
    let why = many((1 << 16) + 1).expect_err("more names than numbers");
    assert!(
        matches!(why, ExportError::TooMany { limit: 65_536 }),
        "{why}"
    );
    let many = |count| exports(&made::with_named(&hello(), 0, count, &[], b""));
    assert!(many(1 << 16).is_ok());
    let why = many((1 << 16) + 1).expect_err("more functions than numbers");
    assert!(
        matches!(why, ExportError::TooMany { limit: 65_536 }),
        "the number of functions has no limit: {why}"
    );
}
/// What the census of a file's imports reads. No loader does.
fn delayed(file: &[u8]) -> Result<Vec<RawImport>, ImportError> {
    let heads = PeHeaders::parse(file).expect("good heads");
    parse_delay_import_directory(&heads, file)
}
/// Windows loads such a file whatever is in the list (`late_delayed.json`).
#[test]
fn nobody_reads_delayed_imports() {
    let nowhere = made::with_delayed_but(&hello(), |entry| entry[1] = u32::MAX);
    let in_part = made::with_delayed_but(&hello(), |entry| entry[3] = 0);
    let endless = made::with_delayed_without_an_end(&hello());
    let mut elsewhere = made::with_delayed(&hello());
    let heads = PeHeaders::parse(&elsewhere).expect("good heads");
    // The first directory is 112 bytes behind the optional header's beginning, and each has 8 bytes.
    let its = heads.dos.e_lfanew as usize + 24 + 112 + 8 * IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT;
    elsewhere[its..its + 4].copy_from_slice(&0x0100_0000u32.to_le_bytes());
    for file in [nowhere, in_part, endless, elsewhere] {
        assert!(delayed(&file).is_err(), "nothing is wrong with the list");
        let why = load(&file).err();
        assert!(
            why.is_none(),
            "a delayed import has stopped the file: {why:?}"
        );
    }
}
#[test]
fn a_delayed_import_is_whole() {
    let file = made::with_delayed(&hello());
    let good = delayed(&file).expect("a good file");
    assert_eq!(good.len(), 1);
    // The place of what is missing in the entry.
    for (word, what) in [(3, "place for the addresses"), (4, "list"), (1, "library")] {
        let file = made::with_delayed_but(&hello(), |entry| entry[word] = 0);
        let why = delayed(&file)
            .err()
            .unwrap_or_else(|| panic!("a delayed import without a {what} was read"));
        assert!(matches!(why, ImportError::DelayedInPart { .. }), "{why}");
    }
}
#[test]
fn the_delayed_imports_have_an_end() {
    let why = delayed(&made::with_delayed_without_an_end(&hello()))
        .expect_err("delayed imports without an end were read");
    assert!(
        matches!(why, ImportError::DescriptorOutOfBounds { .. }),
        "{why}"
    );
}

#[test]
fn the_callbacks_have_a_place_and_an_end() {
    let file = made::with_tls(&hello());
    let good = load(&file).expect("a good file");
    assert_eq!(good.tls.expect("its data").callbacks_count, 2);
    let file = made::with_callbacks(&hello(), 0x10_0000, &[], 40);
    let why = load(&file).expect_err("callbacks that lie nowhere were read");
    assert!(
        matches!(why, PeError::Tls(TlsError::UnmappedCallbackAddress(_))),
        "{why}"
    );
    // 5 words are the directory, and the rest of the page is the list.
    let file = made::with_callbacks(&hello(), 40, &[0x1000; 507], made::PAGE);
    let why = load(&file).expect_err("callbacks without an end were read");
    assert!(matches!(why, PeError::Tls(TlsError::NoEnd { .. })), "{why}");
}

/// All of its addresses are for the place where the file wants to be, and it lies somewhere else.
#[test]
fn the_data_of_a_thread_moves_with_its_file() {
    let file = made::with_tls(&hello());
    let was = load(&file).expect("a good file");
    let by = 0x7000_0000;
    let to = VirtualAddress::new(was.image_base.as_u64() + by);
    let loader = PeLoader::new(StubExportProvider::with_synthetic_fallback(1 << 32));
    let its = loader.with_base(to).load(&file);
    let its = its.expect("it can lie there").tls.expect("its data");
    let was = was.tls.expect("its data");
    let all = |its: &TlsDirectoryInfo| {
        let data = its.raw_data_range;
        let all = [data.start, data.end, its.index_va, its.callbacks_va];
        all.map(VirtualAddress::as_u64)
    };
    let moved = all(&was).map(|at| at + by);
    assert_eq!(all(&its), moved, "it's looked for where the file isn't");
    // Whoever has no function has none there either.
    let file = made::with_directory(&hello(), 9, Some(40), |_| vec![0; 40]);
    let its = PeLoader::new(StubExportProvider::with_synthetic_fallback(1 << 32));
    let its = its.with_base(to).load(&file).expect("a good file").tls;
    assert_eq!(its.expect("its data").callbacks_va, VirtualAddress::new(0));
}

/// Two halves of the address space can be further apart than a signed number says, in both directions. Each address in the file moves all the same.
#[test]
fn a_program_moves_from_one_half_to_the_other() {
    const LOW: u64 = 0x1_4000_0000;
    const HIGH: u64 = 0xffff_8000_0000_0000;
    const FAR: u64 = 1 << 63;
    let first = |file: &[u8], wanted: u64, to: u64| {
        // "ImageBase" is 24 bytes into the optional header, and that one 24 into the new heads.
        let mut file = file.to_vec();
        let heads = usize::from(file[0x3c]) + (usize::from(file[0x3d]) << 8);
        file[heads + 48..heads + 56].copy_from_slice(&wanted.to_le_bytes());
        let loader = PeLoader::new(StubExportProvider::with_synthetic_fallback(1 << 32));
        let plan = loader.with_base(VirtualAddress::new(to)).load(&file);
        let plan = plan.expect("a good program");
        let mut memory = vec![0; plan.total_virtual_size as usize];
        let fits = plan.apply_to_buffer(&file, &mut memory);
        fits.expect("it fits");
        u64::from_le_bytes(memory[0x1000..0x1008].try_into().expect("eight bytes"))
    };
    let file = made::with_one_place(&hello(), 1);
    let was = first(&file, LOW, LOW);
    for (wanted, to) in [(LOW, HIGH), (HIGH, LOW), (LOW, FAR), (FAR, LOW)] {
        let moved = std::panic::catch_unwind(|| first(&file, wanted, to));
        let moved =
            moved.unwrap_or_else(|_| panic!("a move from {wanted:#x} to {to:#x} has no answer"));
        assert_eq!(moved, was.wrapping_add(to).wrapping_sub(wanted));
    }
}

/// A section's bytes end, and in memory zeros follow. In the file the next section does, and that isn't a part of the list.
#[test]
fn a_list_ends_with_its_section() {
    // Both lists fill their section's 512 bytes in the file, and the zero behind them is only in memory.
    let callbacks = made::with_callbacks(&hello(), 40, &[0x1000; 59], 512);
    let imports = made::with_a_library(&hello(), 512);
    for last in [true, false] {
        let more = |file: &[u8]| {
            if last {
                file.to_vec()
            } else {
                made::with_relocations(file)
            }
        };
        let said = |why| panic!("a legal file was refused, last section {last}: {why}");
        let file = more(&callbacks);
        let its = load(&file).unwrap_or_else(said);
        let found = its.tls.expect("its data").callbacks_count;
        assert_eq!(found, 59, "a list has gone on in the next section");
        let file = more(&imports);
        let its = load(&file).unwrap_or_else(said);
        assert_eq!(its.import_bindings.len(), 57, "the same for imports");
    }
}
/// The list lies where the file has nothing. In memory zeros are there, so it's empty.
#[test]
fn an_empty_list_may_lie_behind_the_files_bytes() {
    let file = made::with_callbacks(&hello(), 1024, &[], 40);
    let its = load(&file).unwrap_or_else(|why| panic!("a legal file was refused: {why}"));
    assert_eq!(its.tls.expect("its data").callbacks_count, 0);
}
/// The size in the directory isn't what ends the table: an empty entry does. Nobody has asked real Windows about that.
#[test]
fn a_directory_may_say_more_than_the_file_has() {
    let file = made::with_a_library_and_size(&hello(), 512, 0x800);
    let its = load(&file).unwrap_or_else(|why| panic!("it was refused: {why}"));
    assert_eq!(its.import_bindings.len(), 57);
}
/// Many libraries may share one empty list, so each of them has to count.
#[test]
fn libraries_count_towards_the_limit_on_imports() {
    let most = made::with_empty_libraries(&hello(), MAX_IMPORTS);
    let its = load(&most).expect("as many as there may be");
    assert_eq!(its.import_bindings.len(), 0);
    let more = made::with_empty_libraries(&hello(), MAX_IMPORTS + 1);
    let why = load(&more).expect_err("one library too many");
    let limit = MAX_IMPORTS;
    assert_eq!(why, PeError::Import(ImportError::TooManyImports { limit }));
}
/// `image_rules.json`, "two libraries, and the directory's size is 0". A program is read by our `ntdll` too, so what it does there says nothing of this reader in the host.
#[test]
fn a_list_of_imports_needs_no_size() {
    let imports = |file: &[u8]| {
        let heads = PeHeaders::parse(file).expect("good heads");
        parse_import_directory(&heads, file).expect("a good list")
    };
    let all = imports(&hello());
    assert!(!all.is_empty(), "the program imports something");
    // The second directory: its place, and then its size.
    let file = made::with_number(&hello(), 112 + 8 + 4, 0);
    assert_eq!(imports(&file), all, "the directory's size is 0");
}
/// `image_rules.json`, "a section says that it has no size, and has bytes in the file". The same holds here.
#[test]
fn a_section_without_a_size_has_its_bytes() {
    let file = made::with_relocations(&hello());
    let heads = PeHeaders::parse(&file).expect("good heads");
    let nth = heads.sections.len() - 1;
    // Each head has 40 bytes, and the size comes after 8 for the name.
    let at = usize::from(heads.coff.size_of_optional_header) + 40 * nth + 8;
    let file = made::with_number(&file, at, 0);
    let its = &PeHeaders::parse(&file).expect("good heads").sections[nth];
    assert_eq!(
        (its.name.as_str(), its.virtual_size),
        (".more", 512),
        "a section says that it has no size"
    );
    let plan = load(&file).expect("a good program");
    let region = plan.regions.iter().find(|one| one.name == ".more");
    let bytes = region.and_then(|one| one.file_range);
    assert!(bytes.is_some(), "its bytes are loaded");
}
/// `image_rules.json`, "a relocation in the heads": Windows doesn't load such a library, because it can't lie where it wants to. The program
/// does lie there, so nobody looks.
#[test]
fn a_place_in_the_heads_is_refused() {
    let file = made::with_place(&hello(), 0, 1);
    let heads = PeHeaders::parse(&file).expect("good heads");
    let loads = |far: u64| {
        let place = VirtualAddress::new(heads.optional.image_base + far);
        let loader = PeLoader::new(StubExportProvider::with_synthetic_fallback(1 << 32));
        loader.with_base(place).load(&file)
    };
    loads(0).unwrap_or_else(|why| panic!("it was refused: {why}"));
    let why = loads(0x10000).expect_err("a place in the heads was moved");
    let target_rva = Rva(0);
    assert_eq!(
        why,
        PeError::Relocation(RelocationError::RelocationTargetOutOfBounds { target_rva })
    );
}
