//! Small programs and libraries that a test makes itself, byte by byte as "PE Format" says. Each has one section, with a few instructions, and can want
//! functions of others and offer some.
#![allow(dead_code, reason = "each file with tests uses some of it")]
use carrick_wire::bytes_of;

/// A few instructions. The first 32 bytes above the stack pointer belong to whoever is called.
#[derive(Clone, Copy)]
pub enum Does {
    /// These bytes.
    Raw(&'static [u8]),
    /// Calls the function behind this address of the list. Behind those of each library there is a 0, which counts too.
    Calls(usize),
    /// `mov rax`: that function's address.
    Takes(usize),
    /// `lea r15`: where the list of addresses begins. So one text of an assembler can call all of them.
    Table,
    /// `lea rcx` and `lea rdx`: one of the file's own texts.
    First(&'static str),
    Second(&'static str),
    /// `eax` is one more than at the last time. The first time it's 1.
    Counts,
    /// `rax`: where the thread has its own data for this file. It changes `rdx`.
    OwnData,
}
/// `sub rsp, 0x28`, and the way back.
pub const ENTERS: Does = Does::Raw(&[0x48, 0x83, 0xec, 0x28]);
pub const LEAVES: Does = Does::Raw(&[0x48, 0x83, 0xc4, 0x28, 0xc3]);
/// `add eax, 10`.
pub const ADDS_10: Does = Does::Raw(&[0x83, 0xc0, 10]);
/// `mov ecx, eax`.
pub const ANSWER_IS_FIRST: Does = Does::Raw(&[0x89, 0xc1]);
/// `mov rcx, rax`.
pub const PLACE_IS_FIRST: Does = Does::Raw(&[0x48, 0x89, 0xc1]);
/// `mov edx, 7`.
pub const SEVEN_IS_SECOND: Does = Does::Raw(&[0xba, 7, 0, 0, 0]);
/// `call rax`.
pub const CALLS_ANSWER: Does = Does::Raw(&[0xff, 0xd0]);

#[derive(Clone, Copy)]
pub enum Wants {
    Name(&'static str),
    Number(u16),
}
/// What a library says of its one function.
#[derive(Clone, Copy)]
pub enum Offers {
    Nothing,
    /// It's the instructions, and its number is 7.
    Name(&'static str),
    /// The function with this name is somebody else's, as in `other.name`.
    Elsewhere(&'static str, &'static str),
}
/// A file. The fields that are numbers are as "PE Format" has them.
#[derive(Clone)]
pub struct Small<'a> {
    pub characteristics: u16,
    pub subsystem: u16,
    pub section: u32,
    pub has_entry: bool,
    pub has_thread_data: bool,
    /// What the file says of its thread data in "Characteristics": bits 20 to 23 are its alignment.
    pub thread_data_is: u32,
    /// Whether it has a function that is looked up only when it's called.
    pub has_delayed: bool,
    /// Whether its list of relocations has a place in the heads.
    pub says_what_moves: bool,
    /// So many bytes in memory at least.
    pub len: usize,
    pub wants: Vec<(&'a str, Vec<Wants>)>,
    pub offers: Offers,
    /// Its function has so many names more. Each is the same text.
    pub more_names: usize,
    pub does: &'a [Does],
}
/// "It can run", "it knows large addresses", "a library".
pub const PROGRAM: u16 = 0x22;
pub const LIBRARY: u16 = 0x2022;
/// It has code, and it can be run, read and written.
const SECTION: u32 = 0xe000_0020;
pub const SAYS: Wants = Wants::Name("says");
pub fn library<'a>(wants: &[(&'a str, &[Wants])], does: &'a [Does]) -> Small<'a> {
    Small {
        characteristics: LIBRARY,
        // Most libraries say so, and it matters to nobody.
        subsystem: 2,
        section: SECTION,
        has_entry: false,
        has_thread_data: false,
        thread_data_is: 0,
        has_delayed: false,
        says_what_moves: true,
        len: 0,
        wants: wants
            .iter()
            .map(|(library, all)| (*library, all.to_vec()))
            .collect(),
        offers: Offers::Name("says"),
        more_names: 0,
        does,
    }
}
pub fn program<'a>(wants: &[(&'a str, &[Wants])], does: &'a [Does]) -> Small<'a> {
    Small {
        characteristics: PROGRAM,
        subsystem: 3,
        has_entry: true,
        offers: Offers::Nothing,
        ..library(wants, does)
    }
}
/// Where the file wants to lie. Bare: an address, as its heads have it.
pub const BASE: u64 = 0x1_4000_0000;
const HEADS: usize = 0x400;
const AT: usize = 0x1000;
/// The section while it grows. Its places are counted from its beginning.
struct Section(Vec<u8>);
impl Section {
    fn here(&mut self) -> usize {
        self.0.resize(self.0.len().next_multiple_of(16), 0);
        self.0.len()
    }
    fn adds(&mut self, bytes: &[u8]) -> usize {
        let at = self.here();
        self.0.extend_from_slice(bytes);
        at
    }
    fn words(&mut self, all: &[u32]) -> usize {
        let bytes: Vec<u8> = all.iter().flat_map(|its| bytes_of(its).to_vec()).collect();
        self.adds(&bytes)
    }
    fn text(&mut self, text: &str) -> usize {
        self.adds(&[text.as_bytes(), &[0]].concat())
    }
    /// "The Delay-Load Directory Table" with one entry and an empty one behind it: `later` of `later.dll`.
    fn delayed(&mut self) -> usize {
        let library = self.text("later.dll");
        let function = self.text("\0\0later");
        let handle = self.adds(&[0; 8]);
        let names = self.adds(bytes_of(&[u64::from(rva(function)), 0]));
        let addresses = self.adds(&[0; 16]);
        let mut entry = [0; 16];
        entry[0] = 1;
        entry[1..5].copy_from_slice(&[library, handle, addresses, names].map(rva));
        self.words(&entry)
    }
    fn puts(&mut self, at: usize, bytes: &[u8]) {
        self.0[at..at + bytes.len()].copy_from_slice(bytes)
    }
}
fn rva(at: usize) -> u32 {
    (AT + at) as u32
}
/// Where [`Does::Counts`] has its count, in a file that wants so many functions of one library. It's a word that anybody can write to.
pub fn count_of(functions: usize) -> u32 {
    rva((8 * (functions + 1)).next_multiple_of(16))
}
impl Small<'_> {
    pub fn file(&self) -> Vec<u8> {
        let mut its = Section(Vec::new());
        let addresses: usize = self.wants.iter().map(|(_, all)| all.len() + 1).sum();
        its.adds(&vec![0; 8 * addresses]);
        // How often it has counted, and an address in the file itself. If it lies elsewhere, somebody has to change that one.
        let count = its.adds(&[0; 4]);
        let words = its.adds(bytes_of(&[BASE + u64::from(rva(count)), 0, 0]));
        let code = self.code(&mut its, words);
        let imports = self.imports(&mut its);
        let exports = self.exports(&mut its, code);
        let places = its.words(&[rva(words) & !0xfff, 12]);
        let place = 0xa000 | (rva(words) & 0xfff) as u16;
        its.0.extend_from_slice(bytes_of(&[place, 0]));
        let data = [words + 8, words + 16, words + 16, words + 8, 0].map(|at| {
            let its = if at == 0 {
                0
            } else {
                BASE + u64::from(rva(at))
            };
            bytes_of(&its).to_vec()
        });
        let mut data = data;
        // No zeros follow its bytes, and that number has 32 bits. "Characteristics" are the other 32.
        data[4] = bytes_of(&[0, self.thread_data_is]).to_vec();
        let data = its.adds(&data.concat());
        let delayed = its.delayed();
        let len = its.here().next_multiple_of(0x200);
        its.0.resize(len, 0);

        let in_memory = len.max(self.len).next_multiple_of(0x1000);
        let mut file = Section(vec![0; HEADS]);
        file.puts(0, b"MZ");
        file.puts(0x3c, bytes_of(&0x40u32));
        file.puts(0x40, b"PE\0\0");
        file.puts(0x44, bytes_of(&[0x8664u16, 1]));
        file.puts(0x54, bytes_of(&[0xf0u16, self.characteristics]));
        let entry = if self.has_entry { rva(code) } else { 0 };
        let mut optional = [0u32; 60];
        optional[..6].copy_from_slice(&[0x20b, len as u32, 0, 0, entry, AT as u32]);
        optional[6..14].copy_from_slice(&[BASE as u32, 1, 0x1000, 0x200, 6, 0, 6, 0]);
        optional[14] = (AT + in_memory) as u32;
        optional[15] = HEADS as u32;
        // "It can be moved", "with 64 bits", "data isn't run".
        optional[17] = u32::from(self.subsystem) | 0x160 << 16;
        // The stack and the heap: how long, and how much of it at once.
        for (nth, its) in [0x10_0000, 0, 0x1000, 0, 0x10_0000, 0, 0x1000, 0]
            .into_iter()
            .enumerate()
        {
            optional[18 + nth] = its
        }
        optional[27] = 16;
        let mut directory = |nth: usize, at: usize, len: usize| {
            optional[28 + 2 * nth..30 + 2 * nth].copy_from_slice(&[rva(at), len as u32])
        };
        if let Some(exports) = exports {
            directory(0, exports, its.0.len() - exports)
        }
        directory(1, imports, 20 * (self.wants.len() + 1));
        if self.says_what_moves {
            directory(5, places, 12)
        }
        if self.has_thread_data {
            directory(9, data, 40)
        }
        if self.has_delayed {
            directory(13, delayed, 64)
        }
        file.puts(0x58, bytes_of(&optional));
        file.puts(0x148, b".all");
        let section = [in_memory, AT, len, HEADS, 0, 0, 0].map(|its| its as u32);
        file.puts(0x150, bytes_of(&section));
        file.puts(0x16c, bytes_of(&self.section));
        file.0.extend_from_slice(&its.0);
        file.0
    }
    fn code(&self, its: &mut Section, words: usize) -> usize {
        let texts = self.does.iter().map(|does| match does {
            Does::First(text) | Does::Second(text) => its.text(text),
            Does::Raw(_)
            | Does::Calls(_)
            | Does::Takes(_)
            | Does::Table
            | Does::Counts
            | Does::OwnData => 0,
        });
        let texts: Vec<_> = texts.collect();
        let code = its.here();
        for (does, text) in self.does.iter().zip(texts) {
            // How far a place is from behind an instruction that ends with the distance.
            let far = |its: &Section, opcode: &[u8], at: usize| {
                let behind = its.0.len() + opcode.len() + 4;
                [opcode, bytes_of(&(at as u32).wrapping_sub(behind as u32))].concat()
            };
            let bytes = match does {
                Does::Raw(bytes) => bytes.to_vec(),
                Does::Calls(nth) => far(its, &[0xff, 0x15], 8 * nth),
                Does::Takes(nth) => far(its, &[0x48, 0x8b, 0x05], 8 * nth),
                Does::Table => far(its, &[0x4c, 0x8d, 0x3d], 0),
                Does::First(_) => far(its, &[0x48, 0x8d, 0x0d], text),
                Does::Second(_) => far(its, &[0x48, 0x8d, 0x15], text),
                Does::Counts => {
                    // `mov rdx, [words]`, `mov eax, 1`, `lock xadd [rdx], eax`, `inc eax`.
                    let place = far(its, &[0x48, 0x8b, 0x15], words);
                    let adds = [0xb8, 1, 0, 0, 0, 0xf0, 0x0f, 0xc1, 0x02, 0xff, 0xc0];
                    [&place[..], &adds].concat()
                }
                Does::OwnData => {
                    // `mov eax, [words + 16]` is its number, `mov rdx, gs:[0x58]` is the list, and `mov rax, [rdx + 8 * rax]`.
                    let number = far(its, &[0x8b, 0x05], words + 16);
                    let finds = [
                        0x65, 0x48, 0x8b, 0x14, 0x25, 0x58, 0, 0, 0, 0x48, 0x8b, 0x04, 0xc2,
                    ];
                    [&number[..], &finds].concat()
                }
            };
            its.0.extend_from_slice(&bytes)
        }
        code
    }
    fn imports(&self, its: &mut Section) -> usize {
        let mut table = Vec::new();
        let mut nth = 0;
        for (library, all) in &self.wants {
            let entries: Vec<u64> = all
                .iter()
                .map(|wants| match wants {
                    Wants::Name(name) => u64::from(rva(its.text(&format!("\0\0{name}")))),
                    Wants::Number(number) => 1 << 63 | u64::from(*number),
                })
                .chain([0])
                .collect();
            let name = its.text(library);
            for (at, entry) in entries.iter().enumerate() {
                its.puts(8 * (nth + at), bytes_of(entry))
            }
            let entries: Vec<u8> = entries
                .iter()
                .flat_map(|its| bytes_of(its).to_vec())
                .collect();
            let list = its.adds(&entries);
            table.extend([rva(list), 0, 0, rva(name), rva(8 * nth)]);
            nth += all.len() + 1
        }
        table.extend([0; 5]);
        its.words(&table)
    }
    fn exports(&self, its: &mut Section, code: usize) -> Option<usize> {
        let (name, elsewhere) = match self.offers {
            Offers::Nothing => return None,
            Offers::Name(name) => (name, None),
            Offers::Elsewhere(name, to) => (name, Some(to)),
        };
        let at = its.words(&[0; 11]);
        let own = its.text("the name inside says nothing");
        let name = its.text(name);
        let to = elsewhere.map_or(code, |to| its.text(to));
        let names = 1 + self.more_names;
        let pointers = its.words(&vec![rva(name); names]);
        let numbers = its.adds(&vec![0; 2 * names]);
        let words = [
            0,
            0,
            0,
            rva(own),
            7,
            1,
            names as u32,
            rva(at + 40),
            rva(pointers),
            rva(numbers),
            rva(to),
        ];
        its.puts(at, bytes_of(&words));
        Some(at)
    }
}
