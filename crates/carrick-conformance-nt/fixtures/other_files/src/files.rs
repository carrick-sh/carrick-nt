//! The small program files and libraries that `other_files` makes, starts and loads. A test on Linux runs the same ones in our own kernel.
//!
//! Each is written byte by byte, as "PE Format" on Microsoft Learn says: one section with code, one with names, one with a word that can be written, and one with a place that changes
//! if the file is moved. They differ in what is in [`Made`].

/// Where a file wants to lie, if nothing else is said.
pub const PLACE: u64 = 0x2_0000_0000;
/// What [`Does::Looks`] ends with: where it wanted to lie, or somewhere else.
pub const AT_ITS_PLACE: u32 = 0x60;
pub const MOVED: u32 = 0x61;
/// What [`Does::Counts`] ends with if nobody has counted before it. Each one before it makes it one more.
pub const COUNTED: u32 = 0x50;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Does {
    /// A program: it ends with this number.
    Ends(u32),
    /// A program: it asks `says` of `found.dll` and ends with the answer.
    Asks,
    /// A program: it asks for a function that `found.dll` hasn't got.
    AsksForNothing,
    /// A program: it ends with [`AT_ITS_PLACE`] or [`MOVED`].
    Looks,
    /// A program: it adds one to the word in its file, and ends with what was there before and [`COUNTED`].
    Counts,
    /// A library whose function `says` gives this number.
    Says(u32),
    /// A library whose function `says` counts as the program does.
    SaysCount,
}
#[derive(Clone, Copy)]
pub struct Made {
    pub does: Does,
    pub place: u64,
    /// It has a list of what changes if it's moved.
    pub can_move: bool,
    /// "DLL can be relocated at load time."
    pub may_be_moved: bool,
    pub cpu: u16,
    pub subsystem: u16,
    /// The version of the subsystem that it wants, major and minor.
    pub version: (u16, u16),
    /// Its word is one for all processes.
    pub is_shared: bool,
}
pub const X86_64: u16 = 0x8664;
pub const CONSOLE: u16 = 3;
impl Made {
    pub const fn new(does: Does) -> Made {
        Made {
            does,
            place: PLACE,
            can_move: true,
            may_be_moved: true,
            cpu: X86_64,
            subsystem: CONSOLE,
            version: (6, 0),
            is_shared: false,
        }
    }
    const fn is_library(&self) -> bool {
        matches!(self.does, Does::Says(_) | Does::SaysCount)
    }
}

const HEADS: usize = 0x400;
const TEXT: u32 = 0x1000;
const NAMES: u32 = 0x2000;
const WORD: u32 = 0x3000;
const MOVES: u32 = 0x4000;
const WHOLE: u32 = 0x5000;
const PART: usize = 0x200;
pub const LONG: usize = HEADS + 4 * PART;

/// Inside of the section with names.
const LIBRARIES: u32 = NAMES;
const KERNEL_NAMES: u32 = NAMES + 0x40;
const KERNEL: u32 = NAMES + 0x50;
const FOUND_NAMES: u32 = NAMES + 0x60;
const FOUND: u32 = NAMES + 0x70;
const KERNEL_TEXT: u32 = NAMES + 0x80;
const FOUND_TEXT: u32 = NAMES + 0x90;
const EXIT_TEXT: u32 = NAMES + 0xa0;
const SAYS_TEXT: u32 = NAMES + 0xc0;
const EXPORTS: u32 = NAMES + 0x100;
const EXPORTS_LEN: u32 = 0x60;

/// Writes one thing behind the other.
struct Pen<'a> {
    bytes: &'a mut [u8; LONG],
    at: usize,
}
impl Pen<'_> {
    fn put(&mut self, its: &[u8]) {
        for &byte in its {
            self.bytes[self.at] = byte;
            self.at += 1
        }
    }
    fn short(&mut self, its: u16) {
        self.put(&its.to_le_bytes())
    }
    fn word(&mut self, its: u32) {
        self.put(&its.to_le_bytes())
    }
    fn long(&mut self, its: u64) {
        self.put(&its.to_le_bytes())
    }
    /// To a place in memory, as the sections say where it is in the file.
    fn goes(&mut self, to: u32) {
        let nth = (to / 0x1000) as usize;
        self.at = HEADS + (nth - 1) * PART + (to % 0x1000) as usize
    }
    /// How far a place is from behind this number: instructions find it in that way wherever the file lies.
    fn far(&mut self, to: u32) {
        let behind = TEXT + (self.at - HEADS) as u32 + 4;
        self.word(to.wrapping_sub(behind))
    }
    /// The number is in `ecx`.
    fn ends(&mut self) {
        // call [ExitProcess]; int3
        self.put(&[0xff, 0x15]);
        self.far(KERNEL);
        self.put(&[0xcc])
    }
}
/// Room for one file.
pub type Room = [u8; LONG];

pub fn make(made: &Made, into: &mut Room) {
    for byte in into.iter_mut() {
        *byte = 0
    }
    let mut pen = Pen { bytes: into, at: 0 };
    heads(made, &mut pen);
    code(made, &mut pen);
    names(made, &mut pen);
    // A word that changes with the place. Nobody reads it, but the file has something to move.
    pen.goes(WORD + 8);
    pen.long(made.place + u64::from(WORD));
    // "Base Relocation Block": its page, its length, and one place of 64 bits in it.
    pen.goes(MOVES);
    pen.word(WORD);
    pen.word(12);
    pen.short(10 << 12 | 8);
}
fn heads(made: &Made, pen: &mut Pen<'_>) {
    pen.put(b"MZ");
    pen.at = 60;
    pen.word(0x40);
    pen.put(b"PE\0\0");
    pen.short(made.cpu);
    pen.short(4);
    pen.at += 12;
    pen.short(0xf0);
    // An image that can run and may lie high up, maybe one that can't be moved, maybe a library.
    let mut is = 0x22;
    if !made.can_move {
        is |= 1
    }
    if made.is_library() {
        is |= 0x2000
    }
    pen.short(is);
    pen.short(0x20b);
    pen.short(0);
    let entry = if made.is_library() { 0 } else { TEXT };
    for word in [PART as u32, 3 * PART as u32, 0, entry, TEXT] {
        pen.word(word)
    }
    pen.long(made.place);
    pen.word(0x1000);
    pen.word(PART as u32);
    for short in [6, 0, 0, 0, made.version.0, made.version.1] {
        pen.short(short)
    }
    for word in [0, WHOLE, HEADS as u32, 0] {
        pen.word(word)
    }
    pen.short(made.subsystem);
    // Its data are no code, and it may be moved, also far up.
    pen.short(if made.may_be_moved { 0x160 } else { 0x100 });
    for long in [0x10_0000u64, 0x1000, 0x10_0000, 0x1000] {
        pen.long(long)
    }
    pen.word(0);
    pen.word(16);
    for nth in 0..16 {
        let (at, len) = match nth {
            0 if made.is_library() => (EXPORTS, EXPORTS_LEN),
            1 => (LIBRARIES, 60),
            5 if made.can_move => (MOVES, 12),
            _ => (0, 0),
        };
        pen.word(at);
        pen.word(len)
    }
    let word = if made.is_shared {
        0xd000_0040
    } else {
        0xc000_0040
    };
    for (nth, (name, may)) in [
        (b".text\0\0\0", 0x6000_0020u32),
        (b".names\0\0", 0xc000_0040),
        (b".word\0\0\0", word),
        (b".reloc\0\0", 0x4200_0040),
    ]
    .into_iter()
    .enumerate()
    {
        pen.put(name);
        let at = TEXT + 0x1000 * nth as u32;
        let in_file = HEADS + PART * nth;
        for word in [PART as u32, at, PART as u32, in_file as u32, 0, 0, 0, may] {
            pen.word(word)
        }
    }
}
fn code(made: &Made, pen: &mut Pen<'_>) {
    pen.goes(TEXT);
    if !made.is_library() {
        // sub rsp, 40
        pen.put(&[0x48, 0x83, 0xec, 0x28])
    }
    match made.does {
        Does::Ends(number) => {
            // mov ecx, number
            pen.put(&[0xb9]);
            pen.word(number);
            pen.ends()
        }
        Does::Asks | Does::AsksForNothing => {
            // call [says]; mov ecx, eax
            pen.put(&[0xff, 0x15]);
            pen.far(FOUND);
            pen.put(&[0x89, 0xc1]);
            pen.ends()
        }
        Does::Looks => {
            // lea rax, [where the image begins]
            pen.put(&[0x48, 0x8d, 0x05]);
            pen.far(0);
            // mov rcx, where it wants to be
            pen.put(&[0x48, 0xb9]);
            pen.long(made.place);
            // xor edx, edx; cmp rax, rcx; setne dl; lea ecx, [rdx + 0x60]
            pen.put(&[0x31, 0xd2, 0x48, 0x39, 0xc8, 0x0f, 0x95, 0xc2, 0x8d, 0x4a]);
            pen.put(&[AT_ITS_PLACE as u8]);
            pen.ends()
        }
        Does::Counts => {
            // mov ecx, 1; lock xadd [word], ecx; add ecx, 0x50
            pen.put(&[0xb9, 1, 0, 0, 0, 0xf0, 0x0f, 0xc1, 0x0d]);
            pen.far(WORD);
            pen.put(&[0x83, 0xc1, COUNTED as u8]);
            pen.ends()
        }
        Does::Says(number) => {
            // mov eax, number; ret
            pen.put(&[0xb8]);
            pen.word(number);
            pen.put(&[0xc3])
        }
        Does::SaysCount => {
            // mov eax, 1; lock xadd [word], eax; add eax, 0x50; ret
            pen.put(&[0xb8, 1, 0, 0, 0, 0xf0, 0x0f, 0xc1, 0x05]);
            pen.far(WORD);
            pen.put(&[0x83, 0xc0, COUNTED as u8, 0xc3])
        }
    }
}
fn names(made: &Made, pen: &mut Pen<'_>) {
    // "Import Directory Table": the list of names, two words of no use here, the library's name, and where the addresses go. A row of zeros is the end.
    pen.goes(LIBRARIES);
    for word in [KERNEL_NAMES, 0, 0, KERNEL_TEXT, KERNEL] {
        pen.word(word)
    }
    if matches!(made.does, Does::Asks | Does::AsksForNothing) {
        for word in [FOUND_NAMES, 0, 0, FOUND_TEXT, FOUND] {
            pen.word(word)
        }
    }
    for (at, name) in [
        (KERNEL_NAMES, EXIT_TEXT),
        (KERNEL, EXIT_TEXT),
        (FOUND_NAMES, SAYS_TEXT),
        (FOUND, SAYS_TEXT),
    ] {
        pen.goes(at);
        pen.long(u64::from(name))
    }
    pen.goes(KERNEL_TEXT);
    pen.put(b"kernel32.dll");
    pen.goes(FOUND_TEXT);
    pen.put(b"found.dll");
    // Before the name of a function there are two bytes that say where to look first.
    pen.goes(EXIT_TEXT + 2);
    pen.put(b"ExitProcess");
    pen.goes(SAYS_TEXT + 2);
    pen.put(if made.does == Does::AsksForNothing {
        b"nobody"
    } else {
        b"says\0\0"
    });
    if !made.is_library() {
        return;
    }
    // "Export Directory Table", with one function that has the number 1, and behind it its three lists.
    pen.goes(EXPORTS);
    for word in [
        0,
        0,
        0,
        FOUND_TEXT,
        1,
        1,
        1,
        EXPORTS + 40,
        EXPORTS + 44,
        EXPORTS + 48,
    ] {
        pen.word(word)
    }
    pen.word(TEXT);
    pen.word(SAYS_TEXT + 2);
    pen.short(0)
}

/// A program of 32 bits. It asks for no library, and the number that it returns is that of its only thread.
pub const NARROW_ENDS: u32 = 0x33;
pub fn make_narrow(into: &mut Room) {
    for byte in into.iter_mut() {
        *byte = 0
    }
    let mut pen = Pen { bytes: into, at: 0 };
    pen.put(b"MZ");
    pen.at = 60;
    pen.word(0x40);
    pen.put(b"PE\0\0");
    pen.short(0x14c);
    pen.short(1);
    pen.at += 12;
    pen.short(0xe0);
    // It can run, can't be moved, and is for 32 bits.
    pen.short(0x103);
    pen.short(0x10b);
    pen.short(0);
    for word in [PART as u32, 0, 0, TEXT, TEXT, NAMES, 0x40_0000, 0x1000] {
        pen.word(word)
    }
    pen.word(PART as u32);
    for short in [6, 0, 0, 0, 6, 0] {
        pen.short(short)
    }
    for word in [0, 0x2000, HEADS as u32, 0] {
        pen.word(word)
    }
    pen.short(CONSOLE);
    pen.short(0x100);
    for word in [0x10_0000, 0x1000, 0x10_0000, 0x1000, 0, 16] {
        pen.word(word)
    }
    pen.at += 16 * 8;
    pen.put(b".text\0\0\0");
    for word in [
        PART as u32,
        TEXT,
        PART as u32,
        HEADS as u32,
        0,
        0,
        0,
        0x6000_0020,
    ] {
        pen.word(word)
    }
    // mov eax, number; ret
    pen.goes(TEXT);
    pen.put(&[0xb8]);
    pen.word(NARROW_ENDS);
    pen.put(&[0xc3])
}
