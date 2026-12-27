//! The small program files that `image_rules` asks Windows about. A test on Linux
//! reads the same ones with our own loader.
//!
//! All are the same file with one change. Without a change it has code, a table of
//! relocations with one place in it, three functions of another library, and a
//! section with a word in it. From "PE Format", Microsoft's public page.

use core::arch::global_asm;

/// A place in memory, counted from the start of the image.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rva(pub u32);
impl Rva {
    const fn more(self, bytes: u32) -> Rva {
        Rva(self.0 + bytes)
    }
}

/// Where the file wants to lie. It never does.
pub const PREFERRED: u64 = 0x2_0000_0000;
/// The code comes first in its section, and behind it what the code wants to know.
const CODE: Rva = Rva(0x1000);
const CODE_ROOM: usize = 0x100;
const TOLD: Rva = Rva(0x1100);
const RELOCATIONS: Rva = Rva(0x2000);
const DATA: Rva = Rva(0x3000);
/// It lies right behind the data, whose page is full.
const NEXT: Rva = Rva(0x4000);
/// This word is in the last section.
const WORD_AT: Rva = Rva(0x4080);
pub const WORD: u64 = 0x5ac4_0000_1234_5678;

const HEADS: usize = 0x400;
/// The longest file.
const ROOM: usize = 0x1a00;

/// A section: its name, its place, its size in memory and in the file, and what may
/// be done with it.
struct Section {
    name: &'static [u8; 8],
    at: Rva,
    size: u32,
    in_file: usize,
    len: u32,
    may: u32,
}
const SECTIONS: [Section; 4] = [
    Section {
        name: b".text\0\0\0",
        at: CODE,
        size: 0x200,
        in_file: 0x400,
        len: 0x200,
        may: 0x6000_0020,
    },
    Section {
        name: b".reloc\0\0",
        at: RELOCATIONS,
        size: 0x1000,
        in_file: 0x600,
        len: 0x200,
        may: 0x4000_0040,
    },
    Section {
        name: b".data\0\0\0",
        at: DATA,
        size: 0x1000,
        in_file: 0x800,
        len: 0x1000,
        may: 0xc000_0040,
    },
    Section {
        name: b".next\0\0\0",
        at: NEXT,
        size: 0x200,
        in_file: 0x1800,
        len: 0x200,
        may: 0xc000_0040,
    },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// It ends with what it has seen. See [`Seen::from_exit_code`].
    Program,
    /// It has no code of its own to run.
    Library,
}

/// What is different in the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Question {
    Nothing,
    PlaceTwiceInABlock,
    PlaceTwiceInTwoBlocks,
    PlaceInTheHeads,
    RelocationsEndInMemory,
    AnEmptyBlock,
    NamesFillThePage,
    NamesGoOn,
    NamesEndTheImage,
    AddressesFillThePage,
    AddressesGoOn,
    AddressesEndTheImage,
    LibrariesFillThePage,
    LibrariesGoOn,
    LibrariesEndTheImage,
    TwoLibraries,
    SizeIsZero,
    SizeOfOneLibrary,
    SizeIsTooLarge,
    SectionOfNoSize,
}
use Question::*;
pub const ALL: [(Question, &str); 20] = [
    (Nothing, "nothing special"),
    (
        PlaceTwiceInABlock,
        "a place is twice in a block of relocations",
    ),
    (
        PlaceTwiceInTwoBlocks,
        "a place is in two blocks of relocations",
    ),
    (PlaceInTheHeads, "a relocation in the heads"),
    (
        RelocationsEndInMemory,
        "the relocations end in zeros that only memory has",
    ),
    (AnEmptyBlock, "an empty block behind the relocations"),
    (
        NamesFillThePage,
        "a list of names fills the page, and a 0 is in the next section",
    ),
    (NamesGoOn, "a list of names goes on in the next section"),
    (
        NamesEndTheImage,
        "a list of names fills the image's last page",
    ),
    (
        AddressesFillThePage,
        "a list of addresses fills the page, and a 0 is in the next section",
    ),
    (
        AddressesGoOn,
        "a list of addresses goes on in the next section",
    ),
    (
        AddressesEndTheImage,
        "a list of addresses fills the image's last page",
    ),
    (
        LibrariesFillThePage,
        "the import directory fills the page, and an empty entry is in the next section",
    ),
    (
        LibrariesGoOn,
        "the import directory goes on in the next section",
    ),
    (
        LibrariesEndTheImage,
        "the import directory fills the image's last page",
    ),
    (TwoLibraries, "two libraries"),
    (SizeIsZero, "two libraries, and the directory's size is 0"),
    (
        SizeOfOneLibrary,
        "two libraries, and the directory's size is that of one",
    ),
    (
        SizeIsTooLarge,
        "two libraries, and the directory's size is much too large",
    ),
    (
        SectionOfNoSize,
        "a section says that it has no size, and has bytes in the file",
    ),
];

// The code of each file. It is copied there, and never runs here. It lies at the
// start of its section, and what it wants to know is 0x100 further on: the place to
// look at, how many functions there are, where the word is, and where the addresses
// of the functions are. It ends with 0x70000, and with how often the place was moved,
// 0x10 for each function, and 0x1000 for the word.
global_asm!(
    ".globl looks_at_itself",
    "looks_at_itself:",
    "sub rsp, 40",
    "lea rbx, [rip + looks_at_itself]",
    "lea rsi, [rbx + 0x100]",
    "sub rbx, 0x1000",
    // How far the image is from where it wants to be.
    "movabs rcx, {preferred}",
    "mov r8, rbx",
    "sub r8, rcx",
    "mov edi, 0x70004",
    "jz 3f",
    // The place says where it is: moved not at all, once, or twice.
    "mov eax, [rsi]",
    "mov rdx, [rbx + rax]",
    "add rax, rcx",
    "mov edi, 0x70000",
    "2:",
    "cmp rdx, rax",
    "je 3f",
    "add rax, r8",
    "inc edi",
    "cmp edi, 0x70003",
    "jb 2b",
    "3:",
    // The functions with an address.
    "mov ecx, [rsi + 4]",
    "lea r9, [rsi + 12]",
    "4:",
    "mov eax, [r9]",
    "mov rax, [rbx + rax]",
    "shr rax, 32",
    "jz 5f",
    "add edi, 0x10",
    "5:",
    "add r9, 4",
    "dec ecx",
    "jnz 4b",
    // The word.
    "mov eax, [rsi + 8]",
    "test eax, eax",
    "jz 6f",
    "movabs rcx, {word}",
    "cmp [rbx + rax], rcx",
    "jne 6f",
    "or edi, 0x1000",
    "6:",
    // The first function is the one that ends a program.
    "mov ecx, edi",
    "mov eax, [rsi + 12]",
    "call [rbx + rax]",
    "ud2",
    ".globl looks_at_itself_end",
    "looks_at_itself_end:",
    preferred = const PREFERRED,
    word = const WORD,
);
unsafe extern "system" {
    fn looks_at_itself();
    fn looks_at_itself_end();
}
/// The code of each file.
fn code() -> &'static [u8] {
    let from = looks_at_itself as *const () as *const u8;
    let to = looks_at_itself_end as *const () as *const u8;
    // SAFETY: both labels are in the text above, one behind the other.
    unsafe { core::slice::from_raw_parts(from, to.offset_from(from) as usize) }
}

/// How often a place was moved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moved {
    Times(u32),
    /// The word is something else altogether.
    Lost,
    /// The image lies where it wants to, so nobody can tell.
    NoNeed,
}
impl Moved {
    pub fn of(word: u64, at: Rva, base: u64) -> Moved {
        let far = base.wrapping_sub(PREFERRED);
        if far == 0 {
            return Moved::NoNeed;
        }
        let start = PREFERRED + u64::from(at.0);
        for times in 0..3 {
            if word == start.wrapping_add(far.wrapping_mul(u64::from(times))) {
                return Moved::Times(times);
            }
        }
        Moved::Lost
    }
}

/// What a program, or whoever looks into a library, sees of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seen {
    pub moved: Moved,
    /// How many functions have an address now.
    pub functions: u32,
    /// The last section has its word.
    pub word: bool,
}
impl Seen {
    /// What the code of the files would end with, if it saw this.
    #[allow(dead_code)] // The test on Linux has no use for it.
    pub fn exit_code(self) -> u32 {
        let moved = match self.moved {
            Moved::Times(times) => times,
            Moved::Lost => 3,
            Moved::NoNeed => 4,
        };
        0x7_0000 | moved | self.functions << 4 | u32::from(self.word) << 12
    }
    /// The code of the files ends with such a number. Any other one is Windows' own.
    pub fn from_exit_code(code: u32) -> Option<Seen> {
        if code & 0xffff_e000 != 0x7_0000 {
            return None;
        }
        let moved = match code & 0xf {
            times @ 0..=2 => Moved::Times(times),
            3 => Moved::Lost,
            _ => Moved::NoNeed,
        };
        Some(Seen {
            moved,
            functions: code >> 4 & 0xf,
            word: code & 0x1000 != 0,
        })
    }
}
/// The address of a function is never so small, and what the file has there is.
pub const LEAST_ADDRESS: u64 = 1 << 32;

pub const MOST_SLOTS: usize = 4;
pub struct Image {
    bytes: [u8; ROOM],
    len: usize,
    /// The place that has to be moved.
    pub cell: Rva,
    /// Where the addresses of the functions go.
    pub slots: [Rva; MOST_SLOTS],
    pub functions: usize,
    /// `None` if there is no last section.
    pub word: Option<Rva>,
}

const CELL: Rva = Rva(0x3400);
const CELL_IN_THE_HEADS: Rva = Rva(0x300);
const NAMES: Rva = Rva(0x3100);
const ADDRESSES: Rva = Rva(0x3180);
const LIBRARIES: Rva = Rva(0x3040);
const LIBRARY_NAMES: [(Rva, &[u8]); 2] = [
    (Rva(0x3300), b"kernel32.dll\0"),
    (Rva(0x3320), b"ntdll.dll\0"),
];
/// The first one is what the code ends with. Our own library has all of them, too.
const FUNCTIONS: [(Rva, &[u8]); MOST_SLOTS] = [
    (Rva(0x3200), b"\0\0ExitProcess\0"),
    (Rva(0x3220), b"\0\0GetCommandLineW\0"),
    (Rva(0x3240), b"\0\0GetStdHandle\0"),
    (Rva(0x3260), b"\0\0WriteFile\0"),
];
/// The only function of the second library, and its two lists.
const OTHER_FUNCTION: (Rva, &[u8]) = (Rva(0x3280), b"\0\0NtWriteFile\0");
const OTHER_NAMES: Rva = Rva(0x32a0);
const OTHER_ADDRESSES: Rva = Rva(0x32b0);

/// One entry of the import directory.
const LIBRARY_LEN: u32 = 20;
/// One name in a list, or one address.
const SLOT_LEN: u32 = 8;

const WHOLE_IMAGE: u32 = 0x5000;

impl Image {
    pub const EMPTY: Image = Image {
        bytes: [0; ROOM],
        len: 0,
        cell: CELL,
        slots: [ADDRESSES; MOST_SLOTS],
        functions: 0,
        word: None,
    };

    /// Whatever was in it is gone. It has a place of its own, because it's too large
    /// for the stack of a program without a runtime.
    pub fn make(&mut self, question: Question, kind: Kind) {
        let image = self;
        let slot = |list: Rva, index: usize| list.more(SLOT_LEN * index as u32);
        image.bytes.fill(0);
        image.len = ROOM;
        image.cell = CELL;
        image.word = Some(WORD_AT);
        let ends_here = matches!(
            question,
            NamesEndTheImage | AddressesEndTheImage | LibrariesEndTheImage
        );
        if ends_here {
            image.len = SECTIONS[3].in_file;
            image.word = None;
        }

        // The functions of the first library.
        let count = match question {
            NamesGoOn | AddressesGoOn => 4,
            _ => 3,
        };
        // Three entries fill the page, and the fourth is in the next section.
        let at_the_end = Rva(NEXT.0 - 3 * SLOT_LEN);
        let names = match question {
            NamesFillThePage | NamesGoOn | NamesEndTheImage => at_the_end,
            _ => NAMES,
        };
        let addresses = match question {
            AddressesFillThePage | AddressesGoOn | AddressesEndTheImage => at_the_end,
            _ => ADDRESSES,
        };
        for (index, (at, name)) in FUNCTIONS.iter().enumerate().take(count) {
            image.put(*at, name);
            image.put_long(slot(names, index), u64::from(at.0));
            image.put_long(slot(addresses, index), u64::from(at.0));
            image.slots[index] = slot(addresses, index);
        }
        image.functions = count;

        // The libraries.
        let two = matches!(
            question,
            LibrariesGoOn | TwoLibraries | SizeIsZero | SizeOfOneLibrary | SizeIsTooLarge
        );
        let libraries = match question {
            LibrariesFillThePage | LibrariesGoOn | LibrariesEndTheImage => {
                Rva(NEXT.0 - LIBRARY_LEN)
            }
            _ => LIBRARIES,
        };
        image.put_library(libraries, LIBRARY_NAMES[0], names, addresses);
        if two {
            let (at, name) = OTHER_FUNCTION;
            image.put(at, name);
            image.put_long(OTHER_NAMES, u64::from(at.0));
            image.put_long(OTHER_ADDRESSES, u64::from(at.0));
            let second = libraries.more(LIBRARY_LEN);
            image.put_library(second, LIBRARY_NAMES[1], OTHER_NAMES, OTHER_ADDRESSES);
            image.slots[count] = OTHER_ADDRESSES;
            image.functions = count + 1;
        }
        let size = match question {
            SizeIsZero => 0,
            SizeOfOneLibrary => LIBRARY_LEN,
            SizeIsTooLarge => 0xf00,
            // With the empty entry at its end, as far as the image goes.
            LibrariesEndTheImage => LIBRARY_LEN,
            _ if two => 3 * LIBRARY_LEN,
            _ => 2 * LIBRARY_LEN,
        };

        // The place that has to be moved.
        if question == PlaceInTheHeads {
            image.cell = CELL_IN_THE_HEADS;
        }
        let cell = image.cell;
        image.put_long(cell, PREFERRED + u64::from(cell.0));
        let relocations = image.put_relocations(question, cell);

        if image.word.is_some() {
            image.put_long(WORD_AT, WORD);
        }
        // What the code wants to know lies behind it.
        assert!(code().len() <= CODE_ROOM);
        image.put(CODE, code());
        image.put_told();
        image.put_heads(question, kind, (libraries, size), relocations, ends_here);
    }

    pub fn file(&self) -> &[u8] {
        &self.bytes[..self.len]
    }

    /// The heads lie in the file as in memory.
    fn put(&mut self, at: Rva, bytes: &[u8]) {
        let section = SECTIONS.iter().rfind(|one| one.at.0 <= at.0);
        let place = match section {
            Some(section) => section.in_file + (at.0 - section.at.0) as usize,
            None => at.0 as usize,
        };
        self.bytes[place..place + bytes.len()].copy_from_slice(bytes);
    }
    fn put_word(&mut self, at: Rva, word: u32) {
        self.put(at, &word.to_le_bytes());
    }
    fn put_long(&mut self, at: Rva, long: u64) {
        self.put(at, &long.to_le_bytes());
    }

    fn put_library(&mut self, at: Rva, name: (Rva, &[u8]), names: Rva, addresses: Rva) {
        let (name_at, name) = name;
        self.put(name_at, name);
        for (index, word) in [names.0, 0, 0, name_at.0, addresses.0]
            .into_iter()
            .enumerate()
        {
            self.put_word(at.more(4 * index as u32), word);
        }
    }

    /// The size of the table.
    fn put_relocations(&mut self, question: Question, cell: Rva) -> u32 {
        // "IMAGE_REL_BASED_DIR64" is 10. An entry of zeros is there to fill a block.
        let entry = (10 << 12 | (cell.0 & 0xfff) as u16).to_le_bytes();
        let page = cell.0 & !0xfff;
        let mut block = |at: Rva, len: u32, entries: usize| {
            self.put_word(at, page);
            self.put_word(at.more(4), len);
            for index in 0..entries {
                self.put(at.more(8 + 2 * index as u32), &entry);
            }
        };
        let first = RELOCATIONS;
        match question {
            PlaceTwiceInABlock => {
                block(first, 12, 2);
                12
            }
            PlaceTwiceInTwoBlocks => {
                block(first, 12, 1);
                block(first.more(12), 12, 1);
                24
            }
            RelocationsEndInMemory => {
                // The file has the first 0x200 bytes of it.
                block(first, 0x240, 1);
                0x240
            }
            AnEmptyBlock => {
                block(first, 12, 1);
                24
            }
            _ => {
                block(first, 12, 1);
                12
            }
        }
    }

    /// What the code wants to know: the place to look at, how many functions there
    /// are, where their addresses go, and where the word is, or 0.
    fn put_told(&mut self) {
        self.put_word(TOLD, self.cell.0);
        self.put_word(TOLD.more(4), self.functions as u32);
        self.put_word(TOLD.more(8), self.word.map_or(0, |at| at.0));
        for (index, slot) in self.slots.into_iter().enumerate() {
            self.put_word(TOLD.more(12 + 4 * index as u32), slot.0);
        }
    }

    fn put_heads(
        &mut self,
        question: Question,
        kind: Kind,
        imports: (Rva, u32),
        relocations: u32,
        ends_here: bool,
    ) {
        let (imports_at, imports_size) = imports;
        let sections = &SECTIONS[..if ends_here { 3 } else { 4 }];
        let whole = if ends_here { NEXT.0 } else { WHOLE_IMAGE };
        // An executable file that knows large addresses, and maybe a library.
        let (is, entry) = match kind {
            Kind::Program => (0x0022, CODE.0),
            Kind::Library => (0x2022, 0),
        };
        let mut heads = Heads {
            into: &mut self.bytes[..HEADS],
            at: 0,
        };
        // The heads of a program for DOS: its mark, and where the others begin.
        heads.short(0x5a4d);
        heads.zeros(0x3a);
        heads.word(0x40);
        heads.bytes(b"PE\0\0");
        // The CPU, the sections, no time, no symbols, the next heads' length.
        heads.short(0x8664);
        heads.short(sections.len() as u16);
        heads.zeros(12);
        heads.short(0xf0);
        heads.short(is);
        // The optional heads for 64 bits.
        heads.short(0x20b);
        heads.zeros(2);
        // Code, data, no data without bytes, the entry, and where code begins.
        for word in [0x200, 0x1400, 0, entry, CODE.0] {
            heads.word(word);
        }
        heads.long(PREFERRED);
        heads.word(0x1000);
        heads.word(0x200);
        // For Windows 6.0 and later, twice, and no version of its own.
        for short in [6, 0, 0, 0, 6, 0] {
            heads.short(short);
        }
        heads.word(0);
        heads.word(whole);
        heads.word(HEADS as u32);
        heads.word(0);
        // For a console. It may lie anywhere, and its data are no code.
        heads.short(3);
        heads.short(0x0160);
        for long in [0x10_0000, 0x1000, 0x10_0000, 0x1000] {
            heads.long(long);
        }
        heads.word(0);
        heads.word(16);
        for index in 0..16 {
            let (at, size) = match index {
                1 => (imports_at.0, imports_size),
                5 => (RELOCATIONS.0, relocations),
                _ => (0, 0),
            };
            heads.word(at);
            heads.word(size);
        }
        for section in sections {
            let no_size = question == SectionOfNoSize && section.at == NEXT;
            heads.bytes(section.name);
            heads.word(if no_size { 0 } else { section.size });
            heads.word(section.at.0);
            heads.word(section.len);
            heads.word(section.in_file as u32);
            heads.zeros(12);
            heads.word(section.may);
        }
    }
}

/// Writes one field behind the other.
struct Heads<'a> {
    into: &'a mut [u8],
    at: usize,
}
impl Heads<'_> {
    fn bytes(&mut self, bytes: &[u8]) {
        self.into[self.at..self.at + bytes.len()].copy_from_slice(bytes);
        self.at += bytes.len();
    }
    fn zeros(&mut self, count: usize) {
        self.at += count;
    }
    fn short(&mut self, short: u16) {
        self.bytes(&short.to_le_bytes());
    }
    fn word(&mut self, word: u32) {
        self.bytes(&word.to_le_bytes());
    }
    fn long(&mut self, long: u64) {
        self.bytes(&long.to_le_bytes());
    }
}
