//! What a program is told as it starts, as it lies in its memory. The host writes that for the first program, and our `kernel32` for one that a
//! program starts.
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
    pub command_line: &'a [u16],
    /// Every variable with its zero, and one more zero behind the last, as `GetEnvironmentStringsW` gives them.
    pub environment: &'a [u16],
    /// What our libraries need. Where the environment lies, [`write`](Told::write) knows, so that doesn't count here.
    pub ours: OurParameters,
}
/// Where each thing lies, counted from the beginning.
///
/// Bare: counts of bytes.
struct Places {
    path: usize,
    command_line: usize,
    environment: usize,
    end: usize,
}
/// Where the next text begins, behind one with so many units and `more` behind them.
///
/// Bare: counts of bytes and units.
fn behind(from: usize, text: &[u16], more: usize) -> Option<usize> {
    let units = text.len().checked_add(more)?;
    let end = from.checked_add(units.checked_mul(size_of::<u16>())?)?;
    end.checked_next_multiple_of(STEP)
}
/// `None` if it's longer than such a text can say.
///
/// Bare: a text in UTF-16.
fn text(its: &[u16], at: GuestVa) -> Option<UnicodeString> {
    let zero = if wrong!(ATextHasNoZero) { 0 } else { 1 };
    let bytes = |units: usize| u16::try_from(units.checked_mul(size_of::<u16>())?).ok();
    let all = bytes(its.len().checked_add(zero)?)?;
    Some(UnicodeString::new(bytes(its.len())?, all, at))
}
impl Told<'_> {
    fn places(&self) -> Option<Places> {
        let path = size_of::<RtlUserProcessParameters>();
        let command_line = behind(path, self.path, 1)?;
        let environment = behind(command_line, self.command_line, 1)?;
        let end = behind(environment, self.environment, 0)?;
        Some(Places {
            path,
            command_line,
            environment,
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
        for (its, zero, end) in [
            (self.path, &[0][..], places.command_line),
            (self.command_line, &[0], places.environment),
            (self.environment, &[], places.end),
        ] {
            for unit in its.iter().chain(zero) {
                to.put(unit)?
            }
            while to.len() < end {
                to.put(&0u16)?
            }
        }
        Some(())
    }
    /// What comes before the texts, and says where they are.
    fn write_head(&self, at: GuestVa, places: &Places, to: &mut Writer<'_>) -> Option<()> {
        let there = |place: usize| at.checked_add(u64::try_from(place).ok()?);
        let mut head = RtlUserProcessParameters {
            reserved1: [0; 16],
            reserved2: [GuestVa::NULL; 10],
            image_path_name: text(self.path, there(places.path)?)?,
            command_line: text(self.command_line, there(places.command_line)?)?,
            ours: self.ours,
        };
        head.ours.environment = there(places.environment)?;
        to.put(&head)
    }
}
/// Nobody prints a program's words: a secret may be among them.
impl core::fmt::Debug for Told<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Told")
            .field("path_units", &self.path.len())
            .field("command_line_units", &self.command_line.len())
            .field("environment_units", &self.environment.len())
            .finish()
    }
}
