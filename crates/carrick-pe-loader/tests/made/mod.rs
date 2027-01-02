//! Good files that have what none of our kept programs has, made out of one of those.
use carrick_pe_loader::headers::{
    align_up_u32, PeHeaders, IMAGE_DIRECTORY_ENTRY_BASERELOC, IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT,
    IMAGE_DIRECTORY_ENTRY_EXPORT, IMAGE_DIRECTORY_ENTRY_IMPORT, IMAGE_DIRECTORY_ENTRY_TLS,
    IMAGE_SCN_CNT_INITIALIZED_DATA, IMAGE_SCN_MEM_READ,
};
use carrick_pe_loader::{ExportProvider, MappingPlan, PeError, PeLoader, Rva};

/// Where the file has the byte that is at this place in memory.
pub fn offset(heads: &PeHeaders, at: Rva) -> usize {
    let its = heads.sections.iter().find_map(|sec| {
        let into = at.after(sec.virtual_address)?;
        (into < sec.size_of_raw_data).then_some(sec.pointer_to_raw_data + into)
    });
    its.expect("a byte of a section") as usize
}
/// Puts the file's bytes into their places, and only then reads and changes them, as our `ntdll` does for a library that comes late. `memory` is as long as the file says that it is there.
pub fn in_place<P: ExportProvider>(
    loader: &PeLoader<P>,
    file: &[u8],
    memory: &mut [u8],
) -> Result<MappingPlan<'static>, PeError> {
    let heads = PeHeaders::parse(file)?;
    memory.fill(0);
    let of_heads = file.len().min(heads.optional.size_of_headers as usize);
    memory[..of_heads].copy_from_slice(&file[..of_heads]);
    for section in &heads.sections {
        let len = section.bytes_in_memory(heads.optional.section_alignment) as usize;
        let (from, to) = (section.pointer_to_raw_data, section.virtual_address.0);
        // One without bytes may say that they are anywhere.
        let from = file.get(from as usize..).unwrap_or_default();
        memory[to as usize..][..len].copy_from_slice(&from[..len])
    }
    let plan = loader.plans(&heads.in_place(), memory)?.lets_go();
    plan.changes(memory).map_err(PeError::Mapping)
}
/// How long a section is in memory at least. What the file doesn't have of it is zeros.
pub const PAGE: usize = 0x1000;

/// Adds a section with these bytes at the end of the program, and lets one of the heads' directories point to it. `data` gets the place
/// where the section will be. The directory is as long as `table` says, or as all the bytes.
pub fn with_directory(
    base: &[u8],
    entry: usize,
    table: Option<u32>,
    data: impl FnOnce(u32) -> Vec<u8>,
) -> Vec<u8> {
    let heads = PeHeaders::parse(base).expect("a good program");
    let alignment = heads.optional.section_alignment;
    let at = heads.optional.size_of_image;
    let mut data = data(at);
    let len = data.len() as u32;
    data.resize(align_up_u32(len, heads.optional.file_alignment) as usize, 0);

    let mut bytes = base.to_vec();
    let coff = heads.dos.e_lfanew as usize + 4;
    let optional = coff + 20;
    let sections = optional + usize::from(heads.coff.size_of_optional_header);
    let count = heads.coff.number_of_sections;
    let mut put = |at: usize, value: &[u8]| bytes[at..at + value.len()].copy_from_slice(value);
    put(coff + 2, &(count + 1).to_le_bytes());
    let end = at + align_up_u32(len, alignment);
    put(optional + 56, &end.to_le_bytes());
    put(optional + 112 + entry * 8, &at.to_le_bytes());
    put(
        optional + 116 + entry * 8,
        &table.unwrap_or(len).to_le_bytes(),
    );
    let head = sections + usize::from(count) * 40;
    put(head, b".more\0\0\0");
    put(head + 8, &len.to_le_bytes());
    put(head + 12, &at.to_le_bytes());
    put(head + 16, &(data.len() as u32).to_le_bytes());
    put(head + 20, &(base.len() as u32).to_le_bytes());
    let kind = IMAGE_SCN_CNT_INITIALIZED_DATA | IMAGE_SCN_MEM_READ;
    put(head + 36, &kind.to_le_bytes());
    bytes.extend(data);
    bytes
}
/// The same file with this number so far behind the beginning of its optional head. The heads of the sections begin where that one ends.
pub fn with_number(base: &[u8], at: usize, number: u32) -> Vec<u8> {
    let heads = PeHeaders::parse(base).expect("a good program");
    let at = heads.dos.e_lfanew as usize + 24 + at;
    let mut bytes = base.to_vec();
    bytes[at..at + 4].copy_from_slice(&number.to_le_bytes());
    bytes
}
/// The same program with two places that have to be changed if it lies somewhere else.
pub fn with_relocations(base: &[u8]) -> Vec<u8> {
    with_directory(base, IMAGE_DIRECTORY_ENTRY_BASERELOC, None, |_| {
        // The page, the length of all this, two words of 64 bits, and two that only fill it up.
        let head = [0x1000u32, 16].map(u32::to_le_bytes);
        let entries = [0xa000u16, 0xa008, 0, 0].map(u16::to_le_bytes);
        [head.concat(), entries.concat()].concat()
    })
}
/// The same program with a table that says `times` that one address has to be changed: the first one in the program's code.
pub fn with_one_place(base: &[u8], times: usize) -> Vec<u8> {
    with_place(base, 0x1000, times)
}
/// The same, and the address is at the beginning of this page.
pub fn with_place(base: &[u8], page: u32, times: usize) -> Vec<u8> {
    with_place_at(base, (page, 0), times)
}
/// The same, and the address is so far behind the beginning of this page.
pub fn with_place_at(base: &[u8], (page, offset): (u32, u16), times: usize) -> Vec<u8> {
    with_directory(base, IMAGE_DIRECTORY_ENTRY_BASERELOC, None, |_| {
        let head = [page, 8 + 2 * times as u32].map(u32::to_le_bytes);
        [head.concat(), (0xa000 | offset).to_le_bytes().repeat(times)].concat()
    })
}
/// The same program with thread-local data and two callbacks.
pub fn with_tls(base: &[u8]) -> Vec<u8> {
    with_callbacks(base, 40, &[0x1000, 0x1010], 80)
}
/// The same program with thread-local data. The list of callbacks begins `list` bytes behind the directory's own beginning, and has these
/// places in the program. Then zeros follow, until so many bytes are there.
pub fn with_callbacks(base: &[u8], list: u32, places: &[u64], len: usize) -> Vec<u8> {
    let heads = PeHeaders::parse(base).expect("a good program");
    let image = heads.optional.image_base;
    with_directory(base, IMAGE_DIRECTORY_ENTRY_TLS, Some(40), |at| {
        let at = image + u64::from(at);
        // From, to, the index, the callbacks, and then two halves that are 0. The data is only the directory's own.
        let head = [at, at + 8, at + 32, at + u64::from(list), 0];
        let list = places.iter().map(|place| image + place);
        let words = head.into_iter().chain(list);
        let mut data: Vec<_> = words.flat_map(u64::to_le_bytes).collect();
        data.resize(len.max(data.len()), 0);
        data
    })
}
/// The same program with one function that is looked up only when it's called.
pub fn with_delayed(base: &[u8]) -> Vec<u8> {
    with_delayed_but(base, |_| ())
}
/// The same, after `change` had the entry: what it means, the library's name, its handle, the addresses, the names, and three more.
pub fn with_delayed_but(base: &[u8], change: impl FnOnce(&mut [u32; 8])) -> Vec<u8> {
    with_directory(base, IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT, Some(64), |at| {
        // An empty entry follows, and then these: the address at 64, the pointer to the function's name at 80, the library's name at 96, and
        // the function's at 112.
        let mut entry = [1, at + 96, at + 128, at + 64, at + 80, 0, 0, 0];
        change(&mut entry);
        let mut data: Vec<_> = entry.iter().flat_map(|it| it.to_le_bytes()).collect();
        data.resize(136, 0);
        data[80..84].copy_from_slice(&(at + 112).to_le_bytes());
        data[96..107].copy_from_slice(b"library.dll");
        data[114..119].copy_from_slice(b"Later");
        data
    })
}
/// The same program with a list of delayed imports that goes on until the file ends. Each entry is what the program imports anyway.
pub fn with_delayed_without_an_end(base: &[u8]) -> Vec<u8> {
    let heads = PeHeaders::parse(base).expect("a good program");
    let its = heads.optional.data_directories[IMAGE_DIRECTORY_ENTRY_IMPORT].virtual_address;
    let at = offset(&heads, its);
    let word = |n: usize| {
        base[at + 4 * n..]
            .first_chunk()
            .map(|it| u32::from_le_bytes(*it))
    };
    let [names, library, addresses] = [0, 3, 4].map(|n| word(n).expect("a descriptor"));
    with_directory(base, IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT, None, |_| {
        let entry = [1, library, addresses, addresses, names, 0, 0, 0];
        let entry: Vec<_> = entry.into_iter().flat_map(u32::to_le_bytes).collect();
        entry.repeat(PAGE / entry.len())
    })
}
/// The same program with so many exported functions. `names` is a text, and the name of a function begins at the place in it that `name`
/// says.
pub fn with_exports(
    base: &[u8],
    functions: u32,
    name: impl Fn(u32) -> u32,
    names: &[u8],
) -> Vec<u8> {
    let list: Vec<_> = (0..functions).map(|n| (name(n), n as u16)).collect();
    with_named(base, 1, functions, &list, names)
}
/// The same program with so many exported functions, and `first` is the number of the first. Each entry of `list` is a name: where it
/// begins in `names`, and which function it's for, counted from 0.
pub fn with_named(
    base: &[u8],
    first: u32,
    functions: u32,
    list: &[(u32, u16)],
    names: &[u8],
) -> Vec<u8> {
    with_directory(base, IMAGE_DIRECTORY_ENTRY_EXPORT, None, |at| {
        let count = list.len() as u32;
        let (places, pointers) = (at + 40, at + 40 + functions * 4);
        let numbers = pointers + count * 4;
        let text = numbers + count * 2;
        let own = text + names.len() as u32 + 1;
        let head = [
            0, 0, 0, own, first, functions, count, places, pointers, numbers,
        ];
        let places = (0..functions).map(|n| 0x1000 + n % 0x100);
        let pointers = list.iter().map(|(name, _)| text + name);
        let words = head.into_iter().chain(places).chain(pointers);
        let mut data: Vec<_> = words.flat_map(u32::to_le_bytes).collect();
        data.extend(list.iter().flat_map(|(_, function)| function.to_le_bytes()));
        data.extend(names);
        data.extend(b"\0made.dll\0");
        data
    })
}
/// The same program with so many sections in all. The new ones have a page each, and nothing in the file.
pub fn with_sections(base: &[u8], count: u16) -> Vec<u8> {
    let heads = PeHeaders::parse(base).expect("a good program");
    let (page, before) = (
        heads.optional.section_alignment,
        heads.coff.number_of_sections,
    );
    let coff = heads.dos.e_lfanew as usize + 4;
    let optional = coff + 20;
    let sections = optional + usize::from(heads.coff.size_of_optional_header);
    let old = heads.optional.size_of_headers as usize;
    // Room for a hundred heads of sections. All that follows moves by that.
    let more = align_up_u32(100 * 40, heads.optional.file_alignment);
    let mut bytes = base[..old].to_vec();
    bytes.resize(old + more as usize, 0);
    bytes.extend(&base[old..]);
    let mut put = |at: usize, value: u32| bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    for (n, section) in heads.sections.iter().enumerate() {
        if section.size_of_raw_data > 0 {
            put(sections + n * 40 + 20, section.pointer_to_raw_data + more)
        }
    }
    for n in before..count {
        let head = sections + usize::from(n) * 40;
        put(head, u32::from_le_bytes(*b".all"));
        put(head + 8, 1);
        put(
            head + 12,
            heads.optional.size_of_image + u32::from(n - before) * page,
        );
        put(
            head + 36,
            IMAGE_SCN_CNT_INITIALIZED_DATA | IMAGE_SCN_MEM_READ,
        );
    }
    let new = u32::from(count - before) * page;
    put(optional + 56, heads.optional.size_of_image + new);
    bytes[coff + 2..coff + 4].copy_from_slice(&count.to_le_bytes());
    bytes
}
/// The same program with other imports: one library, and a list of functions that goes on to the end of a page, with no zero behind it.
pub fn without_an_end(base: &[u8]) -> Vec<u8> {
    with_a_library(base, PAGE)
}
/// The same program with other imports: one library, and a list of functions that fills up all of the so many bytes that its section has
/// in the file.
pub fn with_a_library(base: &[u8], len: usize) -> Vec<u8> {
    with_a_library_and_size(base, len, 40)
}
/// The same, and the directory says that its table has so many bytes.
pub fn with_a_library_and_size(base: &[u8], len: usize, size: u32) -> Vec<u8> {
    with_directory(base, IMAGE_DIRECTORY_ENTRY_IMPORT, Some(size), |at| {
        let descriptor = [at + 56, 0, 0, at + 40, at + 56, 0, 0, 0, 0, 0];
        let mut data: Vec<_> = descriptor.iter().flat_map(|it| it.to_le_bytes()).collect();
        data.extend(b"library.dll\0\0\0\0\0");
        // Number 7, by its number, again and again.
        while data.len() < len {
            data.extend((1u64 << 63 | 7).to_le_bytes())
        }
        data
    })
}
/// The same program with so many libraries, and nothing is wanted from any of them.
pub fn with_empty_libraries(base: &[u8], libraries: usize) -> Vec<u8> {
    with_directory(base, IMAGE_DIRECTORY_ENTRY_IMPORT, None, |at| {
        // An empty entry follows the last one. Then come an empty list for all of them, and their name.
        let list = at + 20 * (libraries as u32 + 1);
        let entry = [list, 0, 0, list + 8, list].map(u32::to_le_bytes);
        let mut data = entry.concat().repeat(libraries);
        data.resize(data.len() + 28, 0);
        data.extend(b"library.dll\0");
        data
    })
}
