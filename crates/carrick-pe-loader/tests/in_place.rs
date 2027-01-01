//! A file is read where it lies in memory, each section in its place, and is changed there. Our `ntdll` does so with a library that comes late. It has to become the same as if somebody had read it
//! from the file and written it into other memory.
#[expect(dead_code, reason = "others use the rest")]
mod common;
#[expect(dead_code, reason = "others use the rest")]
mod made;

use carrick_pe_loader::{
    can_move, count_exports, parse_named_libraries, program_heads, PeError, PeHeaders, PeLoader,
    RelocationError, Rva, StubExportProvider, VirtualAddress, MOST_HEADS,
};

const FAR: u64 = 0x7_1234_0000;
fn loader(file: &[u8]) -> PeLoader {
    let heads = PeHeaders::parse(file).expect("good heads");
    let to = VirtualAddress::new(heads.optional.image_base + FAR);
    PeLoader::new(StubExportProvider::with_synthetic_fallback(1 << 32)).with_base(to)
}
fn from_the_file(file: &[u8]) -> Result<Vec<u8>, PeError> {
    let plan = loader(file).load(file)?;
    let mut memory = vec![0; plan.total_virtual_size as usize];
    plan.apply_to_buffer(file, &mut memory)
        .map_err(PeError::Mapping)?;
    Ok(memory)
}
fn in_its_place(file: &[u8]) -> Result<Vec<u8>, PeError> {
    let heads = PeHeaders::parse(file)?;
    let mut memory = vec![0; heads.optional.size_of_image as usize];
    made::in_place(&loader(file), file, &mut memory)?;
    Ok(memory)
}
/// Where its first function's address goes.
fn first_address(file: &[u8]) -> Rva {
    let plan = loader(file).load(file).expect("a good file");
    plan.import_bindings.first().expect("it calls one").iat_rva
}

/// Our own programs, and some that have what those haven't. In the last two a place that has to be changed lies in the list of imports, which has been read by then, and where a function's address goes, which is written later.
#[test]
fn a_file_can_be_changed_where_it_lies() {
    let hello = common::kept("hello_console.exe");
    let Rva(at) = first_address(&hello);
    let (page, offset) = (at & !0xfff, (at & 0xfff) as u16);
    let heads = PeHeaders::parse(&hello).expect("good heads");
    let Rva(list) = heads
        .data_directory(1)
        .expect("its imports")
        .virtual_address;
    let files = [
        ("go", common::kept("go_prints_a_line.exe")),
        ("late_libraries", common::kept("late_libraries.exe")),
        ("ntdll", common::kept("ntdll.dll")),
        ("kernel32", common::kept("kernel32.dll")),
        ("relocations", made::with_relocations(&hello)),
        ("thread data", made::with_tls(&hello)),
        ("imports", made::with_a_library(&hello, 512)),
        (
            "exports",
            made::with_exports(&hello, 3, |n| n, b"some names"),
        ),
        (
            "a list of imports",
            made::with_place_at(&hello, (list & !0xfff, (list & 0xfff) as u16), 1),
        ),
        (
            "a function's address",
            made::with_place_at(&hello, (page, offset), 1),
        ),
    ];
    for (name, file) in files {
        let wanted = from_the_file(&file).unwrap_or_else(|why| panic!("{name}: {why}"));
        let same = in_its_place(&file).is_ok_and(|its| its == wanted);
        assert!(same, "{name}: it isn't the same in its place");
        // Before anything is changed, whoever counts finds the same too.
        let heads = PeHeaders::parse(&file).expect("good heads");
        let mut memory = vec![0; wanted.len()];
        for section in &heads.sections {
            let len = section.bytes_in_memory(0x1000) as usize;
            let (from, to) = (section.pointer_to_raw_data, section.virtual_address.0);
            memory[to as usize..][..len].copy_from_slice(&file[from as usize..][..len])
        }
        let there = heads.in_place();
        assert_eq!(
            parse_named_libraries(&there, &memory),
            parse_named_libraries(&heads, &file),
            "{name}"
        );
        assert_eq!(
            count_exports(&there, &memory),
            count_exports(&heads, &file),
            "{name}"
        );
    }
}
/// The table's own head, its entry, or only the last byte of an address. Right behind the table is good.
#[test]
fn a_table_cant_change_itself() {
    let hello = common::kept("hello_console.exe");
    let at = PeHeaders::parse(&hello).expect("good heads");
    // A new section begins there, and the table is 10 bytes long.
    let at = at.optional.size_of_image;
    for (offset, is_good) in [(0, false), (8, false), (9, false), (10, true)] {
        let file = made::with_place_at(&hello, (at, offset), 1);
        for found in [from_the_file(&file), in_its_place(&file)] {
            if is_good {
                found.expect("a place behind its own table");
                continue;
            }
            let why = found.expect_err("a place in its own table");
            let target_rva = Rva(at + u32::from(offset));
            let wanted = RelocationError::RelocationTargetOutOfBounds { target_rva };
            assert_eq!(why, PeError::Relocation(wanted), "a place in its own table");
        }
    }
    let before = made::with_place_at(&hello, (at - 0x1000, 0xff9), 1);
    from_the_file(&before).expect_err("its last byte is in its own table");
}
/// Whoever loads a file reads its first 64 KiB, and then he knows all of its heads.
#[test]
fn heads_have_a_limit() {
    let file = common::kept("hello_console.exe");
    let size = |file: &[u8], size: u32| {
        let mut file = file.to_vec();
        let heads = u32::from_le_bytes(file[0x3c..0x40].try_into().expect("four bytes"));
        // "SizeOfHeaders" is 84 bytes into them, and "SizeOfImage" 80.
        let at = heads as usize + 80;
        file[at..at + 4].copy_from_slice(&0x100_0000u32.to_le_bytes());
        file[at + 4..at + 8].copy_from_slice(&size.to_le_bytes());
        // All sections lie behind such heads.
        file[heads as usize + 6..heads as usize + 8].fill(0);
        PeHeaders::parse(&file)
    };
    let most = MOST_HEADS as u32;
    let refused = PeError::HeadsTooLong { size: most + 1 };
    assert_eq!(
        size(&file, most + 1).expect_err("heads that nobody has read"),
        refused
    );
    size(&file, most).expect("as long as they may be");
    // They begin behind what is read.
    let mut file = file;
    file.resize(3 * MOST_HEADS, 0);
    file[0x3c..0x40].copy_from_slice(&most.to_le_bytes());
    let why = PeHeaders::parse(&file).expect_err("heads that nobody reads");
    assert_eq!(why, PeError::InvalidPeOffset(MOST_HEADS));
}

/// What `CreateProcessW` says of a file comes from its heads alone.
#[test]
fn a_programs_heads_say_what_its_start_says() {
    let hello = common::kept("go_prints_a_line.exe");
    let heads = program_heads(&hello, hello.len()).expect("good heads");
    assert!(can_move(&heads), "it has a list of what changes");
    // "IMAGE_OPTIONAL_HEADER64": the place is its sixth field, 24 bytes behind its beginning. That is 24 bytes behind "PE".
    let pe = hello.windows(4).position(|its| its == b"PE\0\0");
    let at = pe.expect("it's a program") + 48;
    let mut odd = hello.clone();
    odd[at + 1] = 0x10;
    let why = program_heads(&odd, odd.len()).map(drop);
    assert!(
        matches!(why, Err(PeError::OddPlace(_))),
        "a place that is no multiple of 64 KiB: {why:?}"
    );
    let mut stays = hello;
    stays[at - 26] |= 1;
    let heads = program_heads(&stays, stays.len()).expect("good heads");
    assert!(!can_move(&heads), "it says that it stays");
}
