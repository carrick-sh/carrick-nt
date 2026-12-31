//! How a program starts another one: what `CreateProcessW` and the three functions for its list of attributes decide without the kernel.
//!
//! What Windows says is in `start_rules.json` and `child_rules.json`. Whatever no program on our way asks for is refused, and never left out in
//! silence: a program that wants a limit for its child must not think that it has one.
use carrick_nt_abi::{GuestVa, NtHandle, StartsLike, Win32Error};
use carrick_wire::{record, wrong};

/// A command line has at most so many units, without its zero.
pub const LONGEST_LINE: usize = 32_766;
/// An environment may have so many units, with all zeros. What a program is told has to fit into one launch.
pub const LONGEST_ENVIRONMENT: usize = 512 << 10;
const EQUALS: u16 = b'=' as u16;
const QUOTE: u16 = b'"' as u16;

/// The command line of a new program.
///
/// Bare: UTF-16, without a zero.
#[derive(Clone, Copy)]
pub struct Line<'a> {
    text: &'a [u16],
    /// Nobody has said a line. Then it's the file's name in quotes, as it was said.
    is_a_name: bool,
}
impl<'a> Line<'a> {
    /// `line` is empty if nobody has said one.
    ///
    /// Bare: as above.
    pub fn of(line: &'a [u16], name: &'a [u16]) -> Result<Line<'a>, Win32Error> {
        let is_a_name = line.is_empty();
        let text = if is_a_name { name } else { line };
        let its = Line { text, is_a_name };
        if its.count() > LONGEST_LINE && !wrong!(ALineIsAsLongAsItIs) {
            return Err(Win32Error::FILENAME_EXCED_RANGE);
        }
        Ok(its)
    }
    /// One that somebody has said, whatever it is.
    ///
    /// Bare: as above.
    pub fn said(text: &'a [u16]) -> Line<'a> {
        let is_a_name = false;
        Line { text, is_a_name }
    }
    /// Bare: a count of units.
    pub fn count(&self) -> usize {
        let quotes = if self.is_a_name { 2 } else { 0 };
        self.text.len().saturating_add(quotes)
    }
    /// Bare: UTF-16, without a zero.
    pub fn units(self) -> impl Iterator<Item = u16> + use<'a> {
        let quote = self.is_a_name.then_some(QUOTE);
        quote
            .into_iter()
            .chain(self.text.iter().copied())
            .chain(quote)
    }
}

/// How many units an environment has that somebody gives a new program, with every zero. 0 if there is no word in it.
///
/// The words stay in the order in which they are given, and a name may be there twice. Each needs a name and a `=`. A name may begin with one, as in
/// `=C:=C:\folder`.
///
/// It never asks for a unit behind the last zero, because there may be no memory.
///
/// Bare: UTF-16, as a program has it in its memory.
pub fn environment_len(all: impl IntoIterator<Item = u16>) -> Result<usize, Win32Error> {
    /// Where in a word it is.
    #[derive(PartialEq)]
    enum At {
        Begin,
        Name,
        Value,
    }
    let mut at = At::Begin;
    for (nth, unit) in all.into_iter().enumerate() {
        if nth >= LONGEST_ENVIRONMENT {
            return Err(Win32Error::NOT_ENOUGH_MEMORY);
        }
        at = match (at, unit) {
            (At::Begin, 0) if nth == 0 => return Ok(0),
            (At::Begin, 0) => return Ok(nth.saturating_add(1)),
            (At::Name, 0) if !wrong!(AWordNeedsNoValue) => {
                return Err(Win32Error::INVALID_PARAMETER);
            }
            (_, 0) => At::Begin,
            (At::Name, EQUALS) => At::Value,
            (At::Value, _) => At::Value,
            (At::Begin | At::Name, _) => At::Name,
        }
    }
    // The memory is at its end, and the list isn't.
    Err(Win32Error::INVALID_PARAMETER)
}

record! {
    /// `SECURITY_ATTRIBUTES`. Nobody reads the descriptor here: whatever is in a container belongs to one user.
    ///
    /// Bare: `len` is a count of bytes, and `inherits` a yes or a no.
    pub struct SecurityAttributes {
        /// `nLength`.
        pub len: u32,
        /// Nothing.
        pub empty: u32,
        /// `lpSecurityDescriptor`.
        pub descriptor: GuestVa,
        /// `bInheritHandle`.
        pub inherits: u32,
        /// Nothing.
        pub also_empty: u32,
    }
    /// `STARTUPINFOEXW`, from Microsoft's page on it and on `STARTUPINFOW`.
    ///
    /// Bare: `cb` is a count of bytes, `looks` and `show` are for windows, and `reserved_len` belongs to `reserved_2`.
    #[derive(Default)]
    pub struct StartupInfo {
        /// How long it is.
        pub cb: u32,
        /// Nothing.
        pub nothing: u32,
        /// "Must be NULL."
        pub reserved: GuestVa,
        /// The desktop. There are none here.
        pub desktop: GuestVa,
        /// What a console window is called.
        pub title: GuestVa,
        /// Where a window begins and how large it is, how many letters a console has, and its colours.
        pub looks: [u32; 7],
        /// Which fields count.
        pub flags: u32,
        /// How a window is shown.
        pub show: u16,
        /// How many bytes there are at `reserved_2`.
        pub reserved_len: u16,
        /// Nothing here either.
        pub nothing_too: u32,
        /// A C library tells another one here which files are open.
        pub reserved_2: GuestVa,
        /// Where the new program reads.
        pub input: NtHandle,
        /// Where it writes.
        pub output: NtHandle,
        /// Where it says what went wrong.
        pub error: NtHandle,
        /// Only there if the caller says `EXTENDED_STARTUPINFO_PRESENT`.
        pub attributes: GuestVa,
    }
}
impl StartupInfo {
    /// `STARTUPINFOW` ends before the list.
    ///
    /// Bare: a count of bytes.
    pub const WITHOUT_LIST: usize = size_of::<StartupInfo>() - size_of::<GuestVa>();
    /// `STARTF_USESTDHANDLES`.
    const USES_HANDLES: u32 = 0x100;
    /// What the new program finds of this. Where the [block](crate::Block) lies there, only [`Told`](crate::Told) knows.
    pub fn starts_like(&self) -> StartsLike {
        StartsLike {
            window: self.looks,
            flags: if wrong!(AStrangeFlagIsLost) {
                self.flags & (Self::USES_HANDLES | 1)
            } else {
                self.flags
            },
            show: self.show,
            ..StartsLike::default()
        }
    }
}
/// The flags of `CreateProcessW` that some program on our way uses.
///
/// Bare: as the program has said them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartFlags(u32);
impl StartFlags {
    const UNICODE_ENVIRONMENT: u32 = 0x400;
    const EXTENDED: u32 = 0x8_0000;
    /// `CREATE_SUSPENDED`.
    const SUSPENDED: u32 = 4;
    /// `DETACHED_PROCESS`, `CREATE_NEW_PROCESS_GROUP` and `CREATE_NO_WINDOW`. They are about a console, and there is none here. So they change nothing, and libuv says
    /// all of them (`uv_spawn` in `deps/uv/src/win/process.c` in Node v26.15.1).
    const ABOUT_A_CONSOLE: u32 = 0x8 | 0x200 | 0x800_0000;
    /// An error if there is another one.
    ///
    /// Bare: as above.
    pub fn of(flags: u32) -> Result<StartFlags, Win32Error> {
        let known =
            Self::UNICODE_ENVIRONMENT | Self::EXTENDED | Self::SUSPENDED | Self::ABOUT_A_CONSOLE;
        let rest = flags & !known;
        if rest != 0 && !wrong!(AFlagIsLeftOut) {
            return Err(Win32Error::INVALID_FUNCTION);
        }
        Ok(StartFlags(flags))
    }
    /// Whether there is a list of attributes behind the first part of [`StartupInfo`].
    pub fn has_attributes(self) -> bool {
        self.0 & Self::EXTENDED != 0
    }
    /// Whether its first thread waits until somebody lets it go.
    pub fn comes_suspended(self) -> bool {
        self.0 & Self::SUSPENDED != 0
    }
    /// Without this flag it's in the letters of the code page, and nobody on our way has one.
    pub fn environment_is_wide(self) -> bool {
        self.0 & Self::UNICODE_ENVIRONMENT != 0
    }
}
/// Whether handles go along to a new program (`bInheritHandles`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inherits {
    /// None does, whatever its mark says.
    Nothing,
    /// Those that are marked, or some of them if there is a list.
    Marked,
}
/// The three standard handles of a new program: the numbers that it's told. Whether the things themselves go along is another question.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Standard {
    /// Where it reads.
    pub input: NtHandle,
    /// Where it writes.
    pub output: NtHandle,
    /// Where it says what went wrong.
    pub error: NtHandle,
}
impl StartupInfo {
    /// What the new program is told. `own` are the caller's, for one that says nothing about them.
    ///
    /// If no handle goes along, the numbers mean nothing there, and it's told that it has none (`child_rules.json`: "nothing goes along").
    ///
    /// `None` if the caller names none and no list or mark can take its own there. On Windows the new program then has handles of its own for the same
    /// three things, under other numbers (`child_lists.json`: "nobody names them"). No program on our way starts another one like that.
    pub fn standard(
        &self,
        flags: StartFlags,
        goes_along: Inherits,
        own: Standard,
    ) -> Result<Option<Standard>, Win32Error> {
        let cb = if flags.has_attributes() {
            size_of::<StartupInfo>()
        } else {
            Self::WITHOUT_LIST
        };
        if usize::try_from(self.cb) != Ok(cb) {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        // Every flag goes along as it was given, also one that nobody knows (`start_info.json`). Only the one for the handles means something here.
        if !self.reserved.is_null() {
            return Err(Win32Error::INVALID_FUNCTION);
        }
        let nothing = goes_along == Inherits::Nothing;
        if self.flags & Self::USES_HANDLES == 0 {
            let has_list = flags.has_attributes() && !self.attributes.is_null();
            let needs_copies = nothing || has_list;
            return Ok((!needs_copies || wrong!(NobodyMissesItsHandles)).then_some(own));
        }
        Ok(Some(if nothing && !wrong!(ANumberIsToldForNothing) {
            Standard::default()
        } else {
            Standard {
                input: self.input,
                output: self.output,
                error: self.error,
            }
        }))
    }
}

record! {
    /// What a list of attributes begins with. Microsoft calls the list "opaque", so what is in it is our own. Only its length is as on Windows.
    ///
    /// Bare: counts of attributes.
    #[derive(Default)]
    pub struct AttributesHead {
        most: u32,
        there: u32,
        nothing: [u64; 2],
    }
}
record! {
    /// One of them. Its value stays where the program has it: "This value must persist until the attribute list is destroyed".
    ///
    /// Bare: a number of Microsoft's, and a count of bytes.
    #[derive(Default)]
    pub struct Attribute {
        which: u64,
        len: u64,
        at: GuestVa,
    }
}
impl Attribute {
    /// `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`.
    const HANDLES: u64 = 0x2_0002;
}
/// Handles that a program has in its own memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandlesAt {
    /// The first one.
    pub at: GuestVa,
    /// Bare: a count of handles.
    pub count: u64,
}
impl AttributesHead {
    /// How long a list for so many attributes is. `None` if there is no such number.
    ///
    /// Bare: a count of attributes and one of bytes.
    pub fn len(most: u32) -> Option<usize> {
        let all = usize::try_from(most)
            .ok()?
            .checked_mul(size_of::<Attribute>())?;
        all.checked_add(size_of::<AttributesHead>())
    }
    /// One without any attribute, and with room for so many.
    ///
    /// Bare: a count of attributes.
    pub fn new(most: u32) -> AttributesHead {
        AttributesHead {
            most,
            ..AttributesHead::default()
        }
    }
    /// How many attributes there is room for.
    ///
    /// Bare: a count of attributes.
    pub fn room(&self) -> usize {
        usize::try_from(self.most).unwrap_or(0)
    }
    /// `UpdateProcThreadAttribute`: where in the list the new one goes, and what goes there. The head knows of it from then on.
    ///
    /// Bare: a number of Microsoft's, a count of bytes, and a place in the list.
    pub fn takes(
        &mut self,
        list: &[Attribute],
        which: u64,
        at: GuestVa,
        len: u64,
    ) -> Result<(usize, Attribute), Win32Error> {
        if which != Attribute::HANDLES {
            return Err(Win32Error::NOT_SUPPORTED);
        }
        if len == 0 || !len.is_multiple_of(size_of::<NtHandle>() as u64) {
            return Err(Win32Error::BAD_LENGTH);
        }
        if self.all(list).any(|its| its.which == which) && !wrong!(AnAttributeTwiceCounts) {
            return Err(Win32Error::GEN_FAILURE);
        }
        if self.there >= self.most {
            return Err(Win32Error::GEN_FAILURE);
        }
        let place = usize::try_from(self.there).map_err(|_| Win32Error::GEN_FAILURE)?;
        self.there = self.there.saturating_add(1);
        Ok((place, Attribute { which, len, at }))
    }
    fn all<'l>(&self, list: &'l [Attribute]) -> impl Iterator<Item = &'l Attribute> + use<'l> {
        let there = usize::try_from(self.there.min(self.most)).unwrap_or(0);
        list.iter().take(there)
    }
    /// The handles that go along. `None` if the list doesn't say, and then all that are marked do.
    pub fn handles(&self, list: &[Attribute]) -> Option<HandlesAt> {
        let its = self.all(list).find(|its| its.which == Attribute::HANDLES)?;
        Some(HandlesAt {
            at: its.at,
            count: its.len.checked_div(size_of::<NtHandle>() as u64)?,
        })
    }
}
