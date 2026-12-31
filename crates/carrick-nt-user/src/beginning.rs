//! What a program is told as it starts, as it lies in its memory. The host writes that for the first program, and our `kernel32` for one that a
//! program starts.
use crate::Line;
use carrick_nt_abi::{GuestVa, OurParameters, RtlUserProcessParameters, UnicodeString};
use carrick_wire::{Writer, wrong};

/// Each text begins at a multiple of it, whatever is before.
const STEP: usize = 8;

/// Bare: texts in UTF-16.
#[derive(Clone, Copy)]
pub struct Told<'a> {
    /// Where the program thinks that its file is. Without a zero.
    pub path: &'a [u16],
    /// All of it, the program's own name too. Without a zero.
    pub command_line: Line<'a>,
    /// The folder in which it begins: what is behind `C:\`, without a backslash at its end.
    pub folder: &'a [u16],
    /// Every variable with its zero, and one more zero behind the last, as `GetEnvironmentStringsW` gives them.
    pub environment: &'a [u16],
    /// For its C library.
    pub block: Block<'a>,
    /// What our libraries need. Where the environment, the folder and the block lie, [`write`](Told::write) knows, so that doesn't count here.
    pub ours: OurParameters,
}
/// What a program gives the C library of one that it starts: `lpReserved2` and `cbReserved2`. libuv has its open files in it (`src/win/process-stdio.c`, MIT licence), and nobody here
/// looks inside.
#[derive(Clone, Copy)]
pub struct Block<'a>(&'a [u8]);
impl<'a> Block<'a> {
    /// There is none.
    pub const NONE: Block<'static> = Block(&[]);
    /// `None` if it's longer than `cbReserved2` can say.
    ///
    /// Bare: whatever bytes the program has there.
    pub fn of(bytes: &'a [u8]) -> Option<Block<'a>> {
        u16::try_from(bytes.len()).is_ok().then_some(Block(bytes))
    }
}
/// Where each thing lies, counted from the beginning.
///
/// Bare: counts of bytes.
struct Places {
    path: usize,
    command_line: usize,
    folder: usize,
    environment: usize,
    block: usize,
    end: usize,
}
/// Where the next text begins, behind one of `units` and `more` behind them.
///
/// Bare: counts of bytes and units.
fn behind(from: usize, units: usize, more: usize) -> Option<usize> {
    let units = units.checked_add(more)?;
    let end = from.checked_add(units.checked_mul(size_of::<u16>())?)?;
    end.checked_next_multiple_of(STEP)
}
/// `None` if it's longer than such a text can say.
///
/// Bare: a count of units, without the zero.
fn text(units: usize, at: GuestVa) -> Option<UnicodeString> {
    let zero = if wrong!(ATextHasNoZero) { 0 } else { 1 };
    let bytes = |units: usize| u16::try_from(units.checked_mul(size_of::<u16>())?).ok();
    let all = bytes(units.checked_add(zero)?)?;
    Some(UnicodeString::new(bytes(units)?, all, at))
}
impl Told<'_> {
    fn places(&self) -> Option<Places> {
        let path = size_of::<RtlUserProcessParameters>();
        let command_line = behind(path, self.path.len(), 1)?;
        let folder = behind(command_line, self.command_line.count(), 1)?;
        let environment = behind(folder, self.folder.len(), 1)?;
        let block = behind(environment, self.environment.len(), 0)?;
        let end = block.checked_add(self.block.0.len())?;
        let end = end.checked_next_multiple_of(STEP)?;
        Some(Places {
            path,
            command_line,
            folder,
            environment,
            block,
            end,
        })
    }
    /// How much room it needs. `None` if there is no such number.
    ///
    /// Bare: a count of bytes.
    pub fn room(&self) -> Option<usize> {
        self.places().map(|its| its.end)
    }
    /// Writes all of it for a program that has it at `at`. `None` if there is no room for it, or if a text is longer than 32,766 units.
    ///
    /// Bare: room for so many bytes as [`room`](Told::room) says.
    pub fn write(&self, at: GuestVa, into: &mut [u8]) -> Option<()> {
        let places = self.places()?;
        let mut to = Writer::new(into);
        self.write_head(at, &places, &mut to)?;
        puts(&mut to, Line::said(self.path).units(), places.command_line)?;
        puts(&mut to, self.command_line.units(), places.folder)?;
        puts(&mut to, Line::said(self.folder).units(), places.environment)?;
        puts(&mut to, Line::said(self.environment).units(), places.block)?;
        to.bytes(self.block.0)?;
        fills(&mut to, places.end)
    }
    /// What comes before the texts, and says where they are.
    fn write_head(&self, at: GuestVa, places: &Places, to: &mut Writer<'_>) -> Option<()> {
        let there = |place: usize| at.checked_add(u64::try_from(place).ok()?);
        let mut head = RtlUserProcessParameters {
            reserved1: [0; 16],
            reserved2: [GuestVa::NULL; 10],
            image_path_name: text(self.path.len(), there(places.path)?)?,
            command_line: text(self.command_line.count(), there(places.command_line)?)?,
            ours: self.ours,
        };
        head.ours.environment = there(places.environment)?;
        // A program that was given one itself has it in its own `ours`, and that isn't for its child.
        if !self.block.0.is_empty() || !wrong!(ABlockIsHandedOn) {
            let start = &mut head.ours.start;
            start.block_len = u16::try_from(self.block.0.len()).ok()?;
            start.block = if self.block.0.is_empty() {
                GuestVa::NULL
            } else {
                there(places.block)?
            }
        }
        head.ours.folder = text(self.folder.len(), there(places.folder)?)?;
        to.put(&head)
    }
}
/// A text, and zeros up to `end`.
///
/// Bare: UTF-16, and a place.
fn puts(to: &mut Writer<'_>, text: impl Iterator<Item = u16>, end: usize) -> Option<()> {
    for unit in text {
        to.put(&unit)?
    }
    fills(to, end)
}
/// Zeros up to `end`.
///
/// Bare: a place.
fn fills(to: &mut Writer<'_>, end: usize) -> Option<()> {
    while to.len() < end {
        to.put(&0u8)?
    }
    Some(())
}
/// Nobody prints a program's words: a secret may be among them.
impl core::fmt::Debug for Told<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Told")
            .field("path_units", &self.path.len())
            .field("command_line_units", &self.command_line.count())
            .field("environment_units", &self.environment.len())
            .field("block_bytes", &self.block.0.len())
            .finish()
    }
}
