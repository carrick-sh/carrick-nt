//! Good files that have what none of our kept programs has, made out of one of those.
use carrick_pe_loader::headers::{
    align_up_u32, PeHeaders, IMAGE_DIRECTORY_ENTRY_BASERELOC, IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT,
    IMAGE_DIRECTORY_ENTRY_EXPORT, IMAGE_DIRECTORY_ENTRY_IMPORT, IMAGE_DIRECTORY_ENTRY_TLS,
    IMAGE_SCN_CNT_INITIALIZED_DATA, IMAGE_SCN_MEM_READ,
};

/// Adds a section with these bytes at the end of the program, and lets one of the heads' directories point to it. `data` gets the place
/// where the section will be.
fn with_directory(base: &[u8], entry: usize, data: impl FnOnce(u32) -> Vec<u8>) -> Vec<u8> {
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
    put(optional + 116 + entry * 8, &len.to_le_bytes());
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
/// The same program with two places that have to be changed if it lies somewhere else.
pub fn with_relocations(base: &[u8]) -> Vec<u8> {
    with_directory(base, IMAGE_DIRECTORY_ENTRY_BASERELOC, |_| {
        // The page, the length of all this, two words of 64 bits, and two that only fill it up.
        let head = [0x1000u32, 16].map(u32::to_le_bytes);
        let entries = [0xa000u16, 0xa008, 0, 0].map(u16::to_le_bytes);
        [head.concat(), entries.concat()].concat()
    })
}
/// The same program with thread-local data and two callbacks.
pub fn with_tls(base: &[u8]) -> Vec<u8> {
    let image = PeHeaders::parse(base).expect("a good program");
    let image = image.optional.image_base;
    with_directory(base, IMAGE_DIRECTORY_ENTRY_TLS, |at| {
        let at = image + u64::from(at);
        // From, to, the index, the callbacks, and then two halves that are 0. Behind that are the callbacks.
        [
            at + 64,
            at + 72,
            at + 72,
            at + 40,
            0,
            image + 0x1000,
            image + 0x1010,
            0,
            7,
            0,
        ]
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect()
    })
}
/// The same program with one function that is looked up only when it's called.
pub fn with_delayed(base: &[u8]) -> Vec<u8> {
    with_directory(base, IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT, |at| {
        // The library's name is at 96, the address at 64, the pointer to the function's name at 80, and that at 112.
        let descriptor = [1, at + 96, at + 128, at + 64, at + 80, 0, 0, 0];
        let mut data: Vec<_> = descriptor.iter().flat_map(|it| it.to_le_bytes()).collect();
        data.resize(136, 0);
        data[80..84].copy_from_slice(&(at + 112).to_le_bytes());
        data[96..107].copy_from_slice(b"library.dll");
        data[114..119].copy_from_slice(b"Later");
        data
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
    with_directory(base, IMAGE_DIRECTORY_ENTRY_EXPORT, |at| {
        let (places, pointers) = (at + 40, at + 40 + functions * 4);
        let numbers = pointers + functions * 4;
        let text = numbers + functions * 2;
        let head = [
            0, 0, 0, text, 1, functions, functions, places, pointers, numbers,
        ];
        let head = head.iter().copied();
        let places = (0..functions).map(|_| 0x1000);
        let pointers = (0..functions).map(|n| text + name(n));
        let mut data: Vec<_> = head
            .chain(places)
            .chain(pointers)
            .flat_map(u32::to_le_bytes)
            .collect();
        data.extend((0..functions).flat_map(|n| (n as u16).to_le_bytes()));
        data.extend(names);
        data.push(0);
        data
    })
}
/// The same program with other imports: one library, and a list of functions that goes on until the file ends.
pub fn without_an_end(base: &[u8]) -> Vec<u8> {
    with_directory(base, IMAGE_DIRECTORY_ENTRY_IMPORT, |at| {
        let descriptor = [at + 56, 0, 0, at + 40, at + 56, 0, 0, 0, 0, 0];
        let mut data: Vec<_> = descriptor.iter().flat_map(|it| it.to_le_bytes()).collect();
        data.extend(b"library.dll\0\0\0\0\0");
        // Number 7, by its number, again and again.
        while data.len() < 512 {
            data.extend((1u64 << 63 | 7).to_le_bytes())
        }
        data
    })
}
