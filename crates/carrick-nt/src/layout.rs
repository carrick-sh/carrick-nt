//! Lays a program out in memory: its own file, our libraries, a stack, and the three blocks that they look for.
mod stretches;
use stretches::stretches;

use crate::{
    Folder, Limit,
    folder::Folders,
    launch::{Laid, Parts, Shared, fits, list},
    libraries::{MISSING_AT, MORE_AT, OURS},
};
use carrick::LaunchSpec;
use carrick_arch::{PAGE, Pages, Rights, UserVa, VaRange};
use carrick_nt_abi::{
    AboveStacks, BaseList, DataNumber, GuestVa, HearingFile, LastWord, LastWords, LoadedImage,
    MachineName, MissingFunctions, NtHandle, Numbers, OurParameters, Peb, Rva, StartsLike,
    StartupInfo, Teb, ThreadSlots, UnicodeString,
};
use carrick_nt_payload::{Image, Lie, MayLack, Part, Region, Start, Stretch, told_at};
use carrick_nt_user::{AboveStack, Block, Line, REGION as HEAP_LEN, Told, large_name};
use carrick_pe_loader::{
    ExportProvider, ImportError, ImportSymbolRef, Left, MappingError, MappingPlan, PageProtection,
    PeError, PeHeaders, PeLoader, VirtualAddress, Wanted,
    gaps::{Gaps, IfMissing, Libraries, MissingFunction, OrMissing, last_words, letters},
    needs::{Installed, Needs},
};
use carrick_wire::{bytes_of, wrong};
use std::{
    collections::{BTreeMap, BTreeSet, btree_map::Entry},
    error::Error,
    fmt, io, iter,
};

/// Where a program's first thread begins, in our `ntdll`. It calls the entry point, and ends itself if that returns. The process ends with its
/// last thread.
const BEGINS: &str = "carrick_process_start";

/// Where a thread goes on after an instruction of its program has failed.
const HEARS: &str = "carrick_exception";

/// Each is a multiple of 64 KiB, as every place on Windows is (`VirtualAlloc`, "allocation granularity"), and has 256 MiB for itself. A
/// program lies where its file says, far below these. Nothing here is random: that would only make a failure harder to repeat.
///
/// The heap's region has 64 GiB below all of them.
const HEAP_AT: u64 = 0x7fe0_0000_0000;
const PARAMETERS_AT: u64 = 0x7ffc_0000_0000;
/// The list of all images. Its pages can only be read. The program can change that for itself, as for any page of its own. Behind these blocks come our libraries ([`OURS`]) and all others.
const IMAGES_AT: u64 = 0x7ffc_0400_0000;
/// The list of all parts that each launch has. A program that starts itself once more gives it to the kernel, with what the new one is told
/// ([`Told`]).
const LIST_AT: u64 = 0x7ffc_0800_0000;
/// The list for a program from another file ([`BaseList`]). It names itself, so such a program can start others too.
const BASE_AT: u64 = 0x7ffc_0c00_0000;
const PROCESS_AT: u64 = 0x7ffc_1000_0000;
const THREAD_AT: u64 = 0x7ffc_2000_0000;
const STACK_AT: u64 = 0x7ffc_3000_0000;
/// Nobody may touch the first pages of the stack's place, so a program that needs more than its stack ends there. They are 64 KiB.
const GUARD: Pages = Pages(16);
/// The longest first stack: there has to be room for it before the next thing.
const LONGEST_STACK: u64 = 128 << 20;
/// A program from another file reads it on a stack of its own, before anybody knows how long the program's has to be. It goes when that one is there.
const READS_AT: u64 = 0x7ffc_4000_0000;
const READS_ON: u64 = 1 << 20;
/// Each stack is a multiple of 64 KiB ("Thread Stack Size").
const STEP: u64 = 64 << 10;
/// A function finds a return address, and above that 32 bytes that are its own to use ("x64 calling convention"). The first one has
/// nowhere to return to, so the address is 0.
const AS_AFTER_A_CALL: u64 = 8 + 32;
/// Where the stack's pages begin.
const LOWEST: u64 = STACK_AT + GUARD.bytes();
/// `CreateProcessW`: "The maximum length of this string is 32,767 characters, including the Unicode terminating null character."
const LONGEST_COMMAND_LINE: usize = 32_766;
/// "Maximum Path Length Limitation": "a maximum total path length of 32,767 characters". One of them is a zero.
const LONGEST_PATH: usize = 32_766;

/// A console program that is laid out and lies ready. **Make it once, and launch it as often as you like.**
///
/// Its bytes and those of our libraries are in a file without a name, which takes room where `TMPDIR` says. A machine that has run it keeps that
/// file mapped until it stops, once for all launches, and has room for 16 GiB of such files. Each [`new`](Program::new) makes another one. It's
/// gone with this, the last launch from here and the last machine that has run one.
#[derive(Clone, Debug)]
pub struct Program {
    layout: Layout,
    file: Shared,
    /// Where its file lies, if it's one of its files.
    path: Option<String>,
    /// Where it can begin.
    folders: Folders,
    missing: Vec<MissingFunction>,
}
impl Program {
    /// Its file isn't on its drive, so it can't start itself once more.
    ///
    /// Bare: somebody's program, all of its file, and nobody has looked at it yet.
    pub fn new(file: &[u8]) -> Result<Program, BadProgram> {
        Program::with_files(file, &Folder::default())
    }
    /// The same for a program that finds these files on its drive `C:`. It can read them, and nobody can change them. [`Folder::in_memory`] has room for new ones. A library among them isn't one of the
    /// program's: [`from_files`](Program::from_files) is for that.
    ///
    /// They are in the same file as the program. So a program with other files counts as another program for the room that a machine has.
    ///
    /// Bare: as for [`new`](Program::new).
    pub fn with_files(file: &[u8], files: &Folder) -> Result<Program, BadProgram> {
        let alone = Needs {
            all: Vec::new(),
            left: Left::ALL,
        };
        Program::of(file, &alone, files, None, Gaps::default())
    }
    /// The program whose file lies at this path among these files, such as `C:\app\hello.exe`. **It can name libraries that aren't ours.**
    ///
    /// A library that a file names in its list of imports is looked for in this order:
    ///
    /// 1. Ours. No file can take their place.
    /// 2. The folder of the program.
    /// 3. `C:\Windows\System32`.
    ///
    /// All of them are found and laid out here, and lie there from the program's first step to its end. If one is missing or damaged, the error names it, and says
    /// which file wanted it.
    ///
    /// The program can load others of its files while it runs (`LoadLibraryExW`), and what those need comes along. Nobody looks at those files here.
    ///
    /// [`Parameters::path`] has to say the same path at each launch.
    pub fn from_files(path: &str, files: &Folder) -> Result<Program, BadProgram> {
        let if_missing = if wrong!(TheSwitchIsOnByItself) {
            IfMissing::EndsWhenCalled
        } else {
            IfMissing::default()
        };
        Program::from_files_if_missing(path, files, if_missing)
    }
    /// The same, and you say what happens if its files name functions or libraries that nobody has. That holds for each program that it starts too, and no program can say it for another one.
    ///
    /// A number of a function in one of **our** libraries stops the start in any case. Ours have other numbers than Windows' own, so nobody would know which function it is.
    pub fn from_files_if_missing(
        path: &str,
        files: &Folder,
        if_missing: IfMissing,
    ) -> Result<Program, BadProgram> {
        let its = Installed::of(path, files)?;
        let mut gaps = Gaps::new(if_missing, VirtualAddress::new(MISSING_AT));
        let needs = its.needs(&mut gaps, MORE_AT)?;
        Program::of(its.file, &needs, files, Some(path.into()), gaps)
    }
    /// Those functions that its files name and nobody has, each once. It's empty unless the program may start without them ([`IfMissing::EndsWhenCalled`]).
    pub fn missing(&self) -> &[MissingFunction] {
        &self.missing
    }
    /// Bare: a program's file.
    fn of(
        file: &[u8],
        more: &Needs<'_>,
        files: &Folder,
        path: Option<String>,
        gaps: Gaps,
    ) -> Result<Program, BadProgram> {
        // Each program that this one starts may lack as much as this one, and nobody else can say that.
        let mut may_lack = MayLack(u32::try_from(gaps.most()).map_err(|_| BadProgram::Place)?);
        if wrong!(OnlyTheFirstMayLackSomething) {
            may_lack = MayLack::default()
        }
        let (layout, bytes, missing) = laid_out(file, more, gaps)?;
        // Whether there's a place for all of it doesn't depend on what it's told.
        layout.list(&Parameters::default(), &[])?;
        let file = Shared::of(&bytes, may_lack, files)?;
        Ok(Program {
            layout,
            file,
            path,
            folders: files.into(),
            missing,
        })
    }
    /// One more launch. What the program is told goes with it, and not into the file. Nobody hears what the program says, unless you say so.
    pub fn launch(&self, told: &Parameters) -> Result<LaunchSpec, BadProgram> {
        // It would look for its own file where it isn't.
        let is_there = |path: &String| large(path).eq(large(&told.path));
        if !self.path.as_ref().is_none_or(is_there) && !wrong!(ItLiesAnywhere) {
            return Err(BadProgram::Elsewhere);
        }
        let folder = self.folders.begins_in(&told.folder);
        let folder = folder.ok_or_else(|| BadProgram::NoFolder {
            path: told.folder.clone(),
        })?;
        Ok(self.file.launch(self.layout.list(told, &folder)?))
    }
}
/// Bare: units of UTF-16.
fn large(text: &str) -> impl Iterator<Item = u16> {
    large_name(text.encode_utf16())
}
/// What a program is told as it starts.
///
/// All of it has to go into one launch, and that may have 1 MiB. [`Program::launch`] refuses a longer one with [`BadProgram::TooLong`].
#[derive(Clone)]
pub struct Parameters {
    /// Where the program thinks that its file is, as Windows writes a path. Nobody looks there.
    pub path: String,
    /// All of it, the program's own name too.
    pub command_line: String,
    /// The folder in which the program begins, as Windows writes a path. It has to be one of the folders that the program was given, or the drive's own, `C:\`. What isn't
    /// a whole path begins there.
    pub folder: String,
    /// Names and values, in any order. The program finds them sorted by their names.
    pub environment: Vec<(String, String)>,
    /// What the program hears that asks for the name of its machine, and each one that it starts. It's `carrick` if nobody says another one, and never the host's.
    pub name: MachineName,
}
impl Default for Parameters {
    /// It's called `C:\program.exe`, begins in `C:\`, and has an empty command line and no environment.
    fn default() -> Parameters {
        Parameters {
            path: r"C:\program.exe".into(),
            command_line: String::new(),
            folder: r"C:\".into(),
            environment: Vec::new(),
            name: MachineName::default(),
        }
    }
}
/// The names in the environment, and how long the command line is.
impl fmt::Debug for Parameters {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<_> = self.environment.iter().map(|(name, _)| name).collect();
        f.debug_struct("Parameters")
            .field("path", &self.path)
            .field("command_line_bytes", &self.command_line.len())
            .field("folder", &self.folder)
            .field("environment_names", &names)
            .field("name", &self.name)
            .finish()
    }
}
/// Why a program can't start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadProgram {
    /// It's no program for this machine, or its file is damaged.
    File(PeError),
    /// It wants a function that our library doesn't have, or all of a library that we don't have.
    Missing {
        /// The file, as the program calls it.
        library: String,
        /// Its name, or `#` and its number.
        function: String,
    },
    /// It needs this library, and Windows takes that only from its own folder, `C:\Windows\System32`. There is none.
    NotInTheSystem {
        /// The name of its file.
        library: String,
    },
    /// One of its libraries sends a function on to this one of another library, and no list of imports names that library. Nobody has looked whether there is a file.
    SentOnToNobody {
        /// The other library.
        library: String,
        /// Its name there, or `#` and its number.
        function: String,
    },
    /// Its libraries send a function on and on, and this is where somebody has stopped.
    SentOnWithoutEnd {
        /// The library that would be next.
        library: String,
    },
    /// It wants a function of one of our libraries by its number. Ours have other numbers than Windows' own, so it would get a wrong one.
    ByNumber {
        /// The file, as the program calls it.
        library: String,
        /// The number that the function has on Windows.
        number: u16,
    },
    /// It wants to lie where something else is, or where no program can be.
    Place,
    /// The command line is longer than Windows allows, or it has a zero in it.
    CommandLine,
    /// The same for its own path, or there is none.
    Path,
    /// A name or a value has a zero in it, or a name is empty or has a `=` in it.
    Environment,
    /// All that it's told is longer than a launch may be, together with the list of its parts.
    TooLong {
        /// In bytes.
        most: usize,
    },
    /// The data that each of its threads should have (`.tls`) isn't in its file.
    ThreadLocal,
    /// There is no such file among those that it was given.
    NoFile {
        /// Where it was looked for.
        path: String,
    },
    /// It should begin in this folder, and there is none, or it's a file.
    NoFolder {
        /// As the launch has it.
        path: String,
    },
    /// Its file lies somewhere else than it is told.
    Elsewhere,
    /// A library has no list of the places in it that change if it lies elsewhere, or says that it has none.
    Fixed,
    /// A library names the program's own file in its list of imports.
    NamesTheProgram,
    /// A library has a part that all processes should share. Each would have its own.
    SharedData,
    /// All files of the program together have too much of something.
    TooMuch(Limit),
    /// Its files have more parts in memory than a list for the kernel may have, with ours and those of the program itself.
    TooManyParts,
    /// Something is wrong with a library, and not with the program itself.
    Library {
        /// The file, as whoever wants it calls it.
        name: String,
        /// What is wrong with it.
        why: Box<BadProgram>,
    },
    /// The program is copied to a file without a name, where `TMPDIR` says, and that went wrong.
    NoRoom(io::ErrorKind),
    /// The program and its files have more than 16 GiB together.
    TooLarge,
}
impl BadProgram {
    pub(crate) fn of_library(self, name: &str) -> BadProgram {
        BadProgram::Library {
            name: name.into(),
            why: self.into(),
        }
    }
}
impl From<io::Error> for BadProgram {
    fn from(why: io::Error) -> Self {
        BadProgram::NoRoom(why.kind())
    }
}
impl From<PeError> for BadProgram {
    fn from(why: PeError) -> Self {
        let missing = |library, function| BadProgram::Missing { library, function };
        if let PeError::Import(ImportError::SymbolNotFound { dll, symbol }) = why {
            missing(dll, symbol)
        } else if let PeError::Import(ImportError::OrdinalNotFound { dll, ordinal }) = why {
            missing(dll, format!("#{ordinal}"))
        } else if let PeError::Import(ImportError::OnlyByName { dll, ordinal }) = why {
            BadProgram::ByNumber {
                library: dll,
                number: ordinal,
            }
        } else if let PeError::Import(ImportError::SentOnToNobody { dll, symbol }) = why {
            BadProgram::SentOnToNobody {
                library: dll,
                function: symbol,
            }
        } else if let PeError::Import(ImportError::SentOnWithoutEnd { dll }) = why {
            BadProgram::SentOnWithoutEnd { library: dll }
        } else {
            BadProgram::File(why)
        }
    }
}
impl From<Limit> for BadProgram {
    fn from(of: Limit) -> Self {
        BadProgram::TooMuch(of)
    }
}
impl From<MappingError> for BadProgram {
    fn from(why: MappingError) -> Self {
        BadProgram::File(why.into())
    }
}
impl fmt::Display for BadProgram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BadProgram::File(why) => write!(f, "it's no program that can run here: {why}"),
            BadProgram::Missing { library, function } => {
                write!(
                    f,
                    "it needs `{function}` from {library}, and we have no such function"
                )
            }
            BadProgram::ByNumber { library, number } => {
                write!(
                    f,
                    "it needs function number {number} of {library}, and nobody has told us which one that is"
                )
            }
            BadProgram::NotInTheSystem { library } => {
                write!(
                    f,
                    r"it needs {library}, which has to lie in C:\Windows\System32. One beside the program doesn't count"
                )
            }
            BadProgram::SentOnToNobody { library, function } => {
                write!(
                    f,
                    "a function that it needs is sent on to `{function}` of {library}, and no list of imports names that library"
                )
            }
            BadProgram::SentOnWithoutEnd { library } => {
                write!(
                    f,
                    "a function that it needs is sent on from library to library without an end, and {library} would be next"
                )
            }
            BadProgram::Fixed => f.write_str(
                "it can only lie at its own place, and nobody gives it that: its file says so, or has no list of what changes elsewhere",
            ),
            BadProgram::NamesTheProgram => {
                f.write_str("it wants functions of the program itself, and nobody looks there yet")
            }
            BadProgram::Place => f.write_str("it wants to lie where it can't"),
            BadProgram::CommandLine => f.write_str("its command line is too long, or has a zero"),
            BadProgram::Path => f.write_str("its own path is empty or too long, or has a zero"),
            BadProgram::Environment => f.write_str("its environment has a name that can't be"),
            BadProgram::TooLong { most } => {
                write!(
                    f,
                    "a launch may have {most} bytes, and its environment and command line don't fit"
                )
            }
            BadProgram::ThreadLocal => {
                f.write_str("its thread-local data (.tls) is not in its file")
            }
            BadProgram::NoFile { path } => write!(f, "there is no file {path}"),
            BadProgram::NoFolder { path } => {
                write!(f, "it should begin in {path:?}, and there is no such folder")
            }
            BadProgram::Elsewhere => {
                f.write_str("it's told another path than the one where its file is")
            }
            BadProgram::SharedData => {
                f.write_str("it has a part that all processes should share, and nobody can yet")
            }
            BadProgram::TooMuch(what) => {
                write!(f, "a program and its libraries may have {what} together")
            }
            BadProgram::TooManyParts => {
                let most = Image::MOST_PARTS;
                write!(f, "a program and its libraries may have {most} parts in memory together")
            }
            BadProgram::Library { name, why } => write!(f, "{name} can't be used: {why}"),
            BadProgram::NoRoom(why) => write!(f, "there is no file for its bytes: {why}"),
            BadProgram::TooLarge => {
                let most = carrick_wire::image::MOST >> 30;
                write!(f, "a program and its files may have {most} GiB together")
            }
        }
    }
}
impl Error for BadProgram {}

/// A part of the program, as it lies in memory.
struct Piece {
    at: u64,
    pages: Pages,
    rights: Option<Rights>,
    /// As in [`Laid`].
    begins: Option<Region>,
    bytes: Vec<u8>,
}
const READ: Rights = Rights {
    write: false,
    execute: false,
};
const WRITE: Rights = Rights {
    write: true,
    execute: false,
};
fn pages_for(len: usize) -> Pages {
    Pages(len.div_ceil(PAGE))
}

/// What all launches of a program have, but for the bytes.
#[derive(Clone, Debug)]
struct Layout {
    /// All parts that each launch has, as the program has them in its memory too, at [`LIST_AT`].
    ///
    /// Bare: a list that [`Image`] knows.
    list: Vec<u8>,
    /// What our libraries need, but for the environment's place.
    ours: OurParameters,
}
/// The blocks of the first thread and of the process. They are the same for each launch: the thread writes its number there itself. What a page of
/// Microsoft's calls reserved is zero.
fn blocks(stack: (u64, u64)) -> [Piece; 2] {
    let [lowest, end] = [stack.0, stack.1].map(GuestVa::new);
    let thread = Teb {
        stack_base: end,
        stack_limit: lowest,
        itself: GuestVa::new(THREAD_AT),
        process_environment_block: GuestVa::new(PROCESS_AT),
        ..Teb::default()
    };
    let process = Peb {
        process_parameters: GuestVa::new(PARAMETERS_AT),
        ..Peb::default()
    };
    let piece = |at, pages, whose, bytes: &[u8]| Piece {
        at,
        pages,
        rights: Some(WRITE),
        begins: Some(whose),
        bytes: bytes.to_vec(),
    };
    // The slots for thread-local data begin with zeros.
    let slots = pages_for(ThreadSlots::BLOCK_LEN);
    [
        piece(PROCESS_AT, Pages(1), Region::Own, bytes_of(&process)),
        piece(THREAD_AT, slots, Region::Thread, bytes_of(&thread)),
    ]
}
/// The list of all parts, and their bytes with it behind them. It's a part itself, and names itself too.
///
/// Bare: where it lies, that list, and what goes into the file.
fn with_its_list(
    start: Start,
    mut parts: Parts,
    its_at: u64,
) -> Result<(Vec<u8>, Parts), BadProgram> {
    // The list itself is one more, and what the program is told is another.
    let count = parts.all.len().saturating_add(2);
    if count as u64 > Image::MOST_PARTS && !wrong!(NobodyCountsTheParts) {
        return Err(BadProgram::TooManyParts);
    }
    let none = Part {
        pages: VaRange {
            start: UserVa::new(its_at).ok_or(BadProgram::Place)?,
            pages: Pages(1),
        },
        rights: Some(READ),
        begins: Some(Region::Own),
        bytes: Stretch::NOTHING,
        lie: Lie::InTheFile,
    };
    let at = parts
        .all
        .partition_point(|part| part.pages.start < none.pages.start);
    parts.all.insert(at, none);
    let len = Image::len(&parts.all, &[]).ok_or(BadProgram::Place)?;
    if let Some(list) = parts.all.get_mut(at) {
        list.pages.pages = pages_for(len);
        let from = parts.bytes.len() as u64;
        list.bytes = Stretch::new(from, len as u64).ok_or(BadProgram::Place)?;
    }
    let list = list(start, &parts.all, &Parts::default())?;
    parts.bytes.extend_from_slice(&list);
    Ok((list, parts))
}
/// The list for a program from another file, made of what this one has: our libraries, as they lie in `parts`, and the heap. Its own are the two blocks, a short stack to read the file on, and the list of images. It gives back `parts` with
/// that list as one of them, so each program has it.
///
/// `ours` are our libraries, and `start` is how this program's first thread begins. So many functions may be missing in the other one.
fn with_a_base(
    start: Start,
    mut parts: Parts,
    ours: Vec<(LoadedImage, String)>,
    is_ours: impl Fn(u64) -> bool,
    most_missing: usize,
) -> Result<(BaseList, Parts), BadProgram> {
    let mut images = vec![(LoadedImage::default(), String::new())];
    images.extend(ours);
    let images_count = images.len() as u64;
    let (mut list, hears, _) = list_of(images, &[HearingFile::default()], &[])?;
    list.rights = Some(WRITE);
    let images_len = list.pages.bytes();
    let end = READS_AT.saturating_add(READS_ON);
    let whole = usize::try_from(READS_ON).map_err(|_| BadProgram::Place)?;
    let mut own = vec![Piece {
        at: READS_AT,
        pages: pages_for(whole),
        rights: Some(WRITE),
        begins: Some(Region::Own),
        bytes: Vec::new(),
    }];
    own.extend(blocks((READS_AT, end)));
    own.push(list);
    if most_missing != 0 {
        own.push(pages_of(most_missing))
    }
    own.sort_by_key(|piece| piece.at);
    let own = parts_of(&own, Lie::InTheFile)?;
    // Behind the bytes of all others.
    let before = parts.bytes.len() as u64;
    parts.bytes.extend_from_slice(&own.bytes);
    let mut all = Vec::new();
    for part in own.all {
        let from = part.bytes.from().checked_add(before);
        let bytes = from.and_then(|from| Stretch::new(from, part.bytes.len()));
        let bytes = bytes.ok_or(BadProgram::Place)?;
        all.push(Part { bytes, ..part })
    }
    let same = parts.all.iter().copied();
    all.extend(same.filter(|part| is_ours(part.pages.start.get())));
    all.sort_by_key(|part| part.pages.start);
    let start = Start {
        sp: UserVa::new(end.saturating_sub(AS_AFTER_A_CALL)).ok_or(BadProgram::Place)?,
        // It has none yet.
        entry: start.pc,
        ..start
    };
    let bytes = core::mem::take(&mut parts.bytes);
    let (list, its) = with_its_list(start, Parts { all, bytes }, BASE_AT)?;
    parts.bytes = its.bytes;
    let itself = its
        .all
        .into_iter()
        .find(|part| part.pages.start.get() == BASE_AT);
    parts.all.extend(itself);
    parts.all.sort_by_key(|part| part.pages.start);
    let base = BaseList {
        list: GuestVa::new(BASE_AT),
        list_len: list.len() as u64,
        images: GuestVa::new(IMAGES_AT),
        images_count,
        hears,
        images_len,
        stack: GuestVa::new(STACK_AT),
        longest_stack: LONGEST_STACK,
    };
    Ok((base, parts))
}
/// What our libraries know of each image, and behind that list the one of those that hear of something, the one of last words, and all texts. The other two are
/// where those two lists begin.
fn list_of(
    images: Vec<(LoadedImage, String)>,
    hears: &[HearingFile],
    missing: &[MissingFunction],
) -> Result<(Piece, GuestVa, GuestVa), BadProgram> {
    let mut texts = Vec::new();
    let mut bytes = Vec::new();
    let behind = |at: u64, len: Option<usize>| {
        let at = len.and_then(|len| at.checked_add(len as u64));
        at.ok_or(BadProgram::Place)
    };
    let hears_at = images.len().checked_mul(size_of::<LoadedImage>());
    let hears_at = behind(IMAGES_AT, hears_at)?;
    let words_at = behind(hears_at, Some(size_of_val(hears)))?;
    let words_len = missing.len().checked_mul(size_of::<LastWords>());
    let texts_at = behind(words_at, words_len)?;
    for (mut image, path) in images {
        let units: Vec<u16> = path.encode_utf16().collect();
        let len = u16::try_from(size_of_val(&units[..])).map_err(|_| BadProgram::Path)?;
        if len != 0 {
            let at = texts_at.checked_add(texts.len() as u64);
            let at = GuestVa::new(at.ok_or(BadProgram::Place)?);
            image.path = UnicodeString::new(len, len, at)
        }
        bytes.extend_from_slice(bytes_of(&image));
        texts.extend(units.iter().flat_map(|unit| bytes_of(unit).to_vec()))
    }
    bytes.extend(hears.iter().flat_map(|its| bytes_of(its).to_vec()));
    let mut says = |text: String| {
        let at = GuestVa::new(behind(texts_at, Some(texts.len()))?);
        texts.extend_from_slice(text.as_bytes());
        let len = text.len() as u64;
        Ok::<_, BadProgram>(LastWord { at, len })
    };
    // What the program says as it ends because of one of them. Each library's name is there once.
    let mut libraries = BTreeMap::new();
    for MissingFunction { library, function } in missing {
        let library = match libraries.entry(library) {
            Entry::Occupied(its) => *its.get(),
            Entry::Vacant(its) => *its.insert(says(letters(library).collect())?),
        };
        let rest = says(last_words(function).collect())?;
        bytes.extend_from_slice(bytes_of(&LastWords { library, rest }))
    }
    bytes.extend(texts);
    let rights = if wrong!(TheListCanBeWritten) {
        WRITE
    } else {
        READ
    };
    let its = Piece {
        at: IMAGES_AT,
        pages: pages_for(bytes.len()),
        rights: Some(rights),
        begins: Some(Region::Own),
        bytes,
    };
    Ok((its, GuestVa::new(hears_at), GuestVa::new(words_at)))
}
/// Who hears of what, while the files are laid out.
#[derive(Default)]
struct Hearing {
    above: AboveStack,
    /// Bare: a count of files with data.
    with_data: u32,
    all: Vec<HearingFile>,
}
impl Hearing {
    /// One more file. It gives back which number its data has, if it has any.
    fn adds(&mut self, plan: &MappingPlan<'_>, wanted: Wanted) -> Result<Option<u32>, BadProgram> {
        let is_library = wanted == Wanted::Library;
        let entry = Some(plan.entry_point).filter(|at| is_library && *at != plan.image_base);
        let mut its = HearingFile {
            image: GuestVa::new(plan.image_base.as_u64()),
            entry: entry.map_or(GuestVa::NULL, |at| GuestVa::new(at.as_u64())),
            number: DataNumber::NONE,
            ..HearingFile::default()
        };
        let mut number = None;
        if let Some(tls) = &plan.tls {
            let copied = plan.first_bytes(tls).map_err(|_| BadProgram::ThreadLocal)?;
            let len = copied.len().checked_add(tls.size_of_zero_fill.into());
            let is = if wrong!(NobodyAsksWhereItsDataLies) {
                0
            } else {
                tls.characteristics
            };
            let at = len.and_then(|len| self.above.takes(len, is));
            its.at = at.ok_or(BadProgram::ThreadLocal)?;
            its.first = GuestVa::new(copied.start.as_u64());
            its.copied = copied.len();
            its.functions = GuestVa::new(tls.callbacks_va.as_u64());
            let own = if wrong!(AllFilesHaveOneNumber) {
                0
            } else {
                self.with_data
            };
            its.number = DataNumber(own.into());
            number = Some(own);
            self.with_data = self.with_data.checked_add(1).ok_or(BadProgram::Place)?
        }
        if entry.is_some() || number.is_some() {
            self.all.push(its)
        }
        Ok(number)
    }
    fn above_stacks(&self) -> Result<AboveStacks, BadProgram> {
        if self.all.is_empty() {
            return Ok(AboveStacks::default());
        }
        let room = self.above.room().ok_or(BadProgram::ThreadLocal)?;
        Ok(AboveStacks {
            takes: room.takes,
            files: room.files,
        })
    }
}
/// The second one is what goes into the file, and the third one what nobody has.
///
/// Bare: a program's file, and the bytes of all parts.
fn laid_out(
    file: &[u8],
    more: &Needs<'_>,
    gaps: Gaps,
) -> Result<(Layout, Vec<u8>, Vec<MissingFunction>), BadProgram> {
    let (left, more) = (more.left, &more.all);
    let mut all = Vec::new();
    let mut libraries = Libraries::default();
    let mut images = Vec::new();
    let mut hearing = Hearing::default();
    for its in &OURS {
        let numbers = Numbers::OURS;
        let plan = lay_out(
            its.file,
            Some(its.at),
            Wanted::Program,
            &libraries,
            &mut all,
            None,
        )?;
        let folder = if wrong!(OurLibrariesLieNowhere) {
            ""
        } else {
            r"C:\Windows\System32\"
        };
        images.push((
            loaded(its.file, Wanted::Program, numbers, &plan)?,
            format!("{folder}{}", its.name),
        ));
        libraries.ours(its.name, its.file, VirtualAddress::new(its.at))?
    }
    // As a program from another file has them too.
    let mut shared: BTreeSet<u64> = all.iter().map(|piece| piece.at).collect();
    shared.insert(HEAP_AT);
    let our_images = images.clone();
    // They can name each other, so all are known before the first is laid out.
    for its in more {
        libraries
            .found(its)
            .map_err(|why| BadProgram::from(why).of_library(&its.name))?
    }
    libraries.lacks(&gaps);
    let theirs = &OrMissing(&libraries, &gaps);
    let hears = Some(&mut hearing);
    let own = lay_out(file, None, Wanted::Program, theirs, &mut all, hears)?;
    for its in more {
        let numbers = if wrong!(AllNumbersAreOurs) {
            Numbers::OURS
        } else {
            Numbers::OF_ITS_FILE
        };
        let at = Some(its.at.as_u64());
        let hears = Some(&mut hearing);
        let plan = lay_out(its.file, at, Wanted::Library, theirs, &mut all, hears);
        let image = plan.and_then(|plan| loaded(its.file, Wanted::Library, numbers, &plan));
        let image = image.map_err(|why| why.of_library(&its.name))?;
        let path = if wrong!(ALibraryHasOnlyItsName) {
            &its.name
        } else {
            &its.path
        };
        images.push((image, path.clone()))
    }
    // The program itself has been the first one, and hears of the beginning after all libraries.
    if own.tls.is_some() && !wrong!(TheProgramHearsFirst) {
        hearing.all.rotate_left(1)
    }
    let numbers = Numbers::OF_ITS_FILE;
    images.insert(
        0,
        (loaded(file, Wanted::Program, numbers, &own)?, String::new()),
    );
    let images_count = images.len() as u64;
    let most_missing = gaps.most();
    let missing = gaps.functions();
    let (list, hears_at, words_at) = list_of(images, &hearing.all, &missing)?;
    all.push(list);
    let mut its_missing = MissingFunctions {
        pages: GuestVa::new(MISSING_AT),
        ..MissingFunctions::default()
    };
    if !missing.is_empty() {
        its_missing.words = words_at;
        its_missing.count = missing.len() as u64;
        all.push(pages_of(missing.len()))
    }
    let of_ntdll = |function| {
        let its = (&libraries).resolve("ntdll.dll", ImportSymbolRef::Named(function));
        its.map_err(PeError::Import).map(VirtualAddress::as_u64)
    };
    let (begins, hears) = (of_ntdll(BEGINS)?, of_ntdll(HEARS)?);
    let stack = stack_of(file)?;
    let stack_end = LOWEST.saturating_add(stack.bytes());
    let above_stacks = hearing.above_stacks()?;
    let above = usize::try_from(above_stacks.takes).map_err(|_| BadProgram::Place)?;
    let mut with_data = Pages(stack.0.saturating_add(pages_for(above).0));
    if wrong!(TheStackPaysForTheData) {
        with_data = stack
    }
    if with_data.bytes() > LONGEST_STACK {
        return Err(BadProgram::Place);
    }
    let mut lies = |at, pages, rights| {
        all.push(Piece {
            at,
            pages,
            rights,
            begins: Some(Region::Thread),
            bytes: Vec::new(),
        })
    };
    lies(STACK_AT, GUARD, None);
    lies(LOWEST, with_data, Some(WRITE));
    let heap = usize::try_from(HEAP_LEN).map_err(|_| BadProgram::Place)?;
    // No thread has to make it, so no two can do that at the same time. A page of it needs memory only when it's touched.
    all.push(Piece {
        at: HEAP_AT,
        pages: pages_for(heap),
        rights: Some(WRITE),
        begins: Some(Region::Own),
        bytes: Vec::new(),
    });

    all.extend(blocks((LOWEST, stack_end)));

    let mut sp = stack_end.saturating_sub(AS_AFTER_A_CALL);
    if wrong!(TheStackIsStraight) {
        sp = sp.saturating_sub(8)
    }
    let place = |at| UserVa::new(at).ok_or(BadProgram::Place);
    let start = Start {
        pc: place(begins)?,
        sp: place(sp)?,
        entry: place(own.entry_point.as_u64())?,
        thread: place(THREAD_AT)?,
        exceptions: place(hears)?,
    };
    all.sort_by_key(|piece| piece.at);
    let parts = parts_of(&all, Lie::InTheFile)?;
    let (base, parts) = with_a_base(
        start,
        parts,
        our_images,
        |at| shared.contains(&at),
        most_missing,
    )?;
    let (list, Parts { bytes, .. }) = with_its_list(start, parts, LIST_AT)?;
    let ours = OurParameters {
        standard_input: NtHandle::FIRST_INPUT,
        standard_output: NtHandle::FIRST_OUTPUT,
        standard_error: NtHandle::FIRST_ERROR,
        environment: GuestVa::NULL,
        folder: UnicodeString::default(),
        list: GuestVa::new(LIST_AT),
        list_len: list.len() as u64,
        images: GuestVa::new(IMAGES_AT),
        images_count,
        stack_len: stack.bytes(),
        above_stacks,
        hears: hears_at,
        hears_count: hearing.all.len() as u64,
        heap: GuestVa::new(HEAP_AT),
        missing: its_missing,
        left: left.words(),
        base,
        name: MachineName::default(),
        start: StartsLike {
            flags: StartupInfo::HAS_HANDLES,
            ..StartsLike::default()
        },
    };
    Ok((Layout { list, ours }, bytes, missing))
}
/// Each has a page that nobody may touch. So the program gets no answer, whatever it does there, and no code of ours has to run for that.
///
/// Bare: a count of functions.
fn pages_of(count: usize) -> Piece {
    let nobody = Piece {
        at: MISSING_AT,
        pages: Pages(count),
        rights: None,
        begins: Some(Region::Nobody),
        bytes: Vec::new(),
    };
    if !wrong!(AMissingFunctionAnswers0) {
        return nobody;
    }
    // `xor eax, eax`, and back.
    let mut page = vec![0x31, 0xc0, 0xc3];
    page.resize(PAGE, 0);
    Piece {
        rights: rights(PageProtection::ReadExecute),
        bytes: page.repeat(count),
        ..nobody
    }
}
impl Layout {
    /// All parts, and the one that only this launch has: what the program is told. `folder` is what [`Folders::begins_in`] has found.
    ///
    /// Bare: a path below the drive in UTF-16, and a launch's payload.
    fn list(&self, told: &Parameters, folder: &[u16]) -> Result<Vec<u8>, BadProgram> {
        let Parameters {
            path,
            command_line,
            environment,
            folder: _,
            name,
        } = told;
        let length = path.encode_utf16().count();
        let cant_be = length == 0 || length > LONGEST_PATH || path.contains('\0');
        if cant_be && !wrong!(AnyPathWillDo) {
            return Err(BadProgram::Path);
        }
        let is_long = command_line.encode_utf16().count() > LONGEST_COMMAND_LINE;
        if is_long || command_line.contains('\0') {
            return Err(BadProgram::CommandLine);
        }
        let bad = |(name, value): &(String, String)| {
            name.is_empty() || name.contains(['=', '\0']) || value.contains('\0')
        };
        if environment.iter().any(bad) {
            return Err(BadProgram::Environment);
        }
        let mut environment: Vec<_> = environment
            .iter()
            .map(|(name, value)| (&**name, &**value))
            .collect();
        // As on Windows, where a program finds them in the order of their large letters and puts a new one into its place.
        if !wrong!(TheEnvironmentHasNoOrder) {
            environment.sort_by_cached_key(|(name, _)| -> Vec<u16> {
                large_name(name.encode_utf16()).collect()
            });
        }
        let units = |text: &str| -> Vec<u16> { text.encode_utf16().collect() };
        let each = |(name, value): &(&str, &str)| units(&format!("{name}={value}\0"));
        let mut environment: Vec<_> = environment.iter().flat_map(each).collect();
        // One zero behind the last, and two if there is none.
        let zeros = if environment.is_empty() { 2 } else { 1 };
        environment.extend(iter::repeat_n(0, zeros));
        let (path, command_line) = (units(path), units(command_line));
        let told = Told {
            path: &path,
            command_line: Line::said(&command_line),
            folder: if wrong!(EachProgramBeginsInTheDrive) {
                &[]
            } else {
                folder
            },
            environment: &environment,
            block: Block::NONE,
            ours: OurParameters {
                name: if wrong!(EveryMachineIsCarrick) {
                    MachineName::default()
                } else {
                    *name
                },
                ..self.ours
            },
        };
        let mut bytes = vec![0; told.room().ok_or(BadProgram::Place)?];
        let done = told.write(GuestVa::new(PARAMETERS_AT), &mut bytes);
        done.ok_or(BadProgram::Place)?;
        // What is behind it is zero anyway.
        let last = bytes.iter().rposition(|byte| *byte != 0);
        let own = bytes.get(..=last.unwrap_or(0)).unwrap_or(&[]);
        let one = told_at(PARAMETERS_AT, bytes.len()).ok_or(BadProgram::Place)?;
        let image = Image::read(&self.list).ok_or(BadProgram::Place)?;
        let len = image.len_with(own).ok_or(BadProgram::Place)?;
        fits(len)?;
        let mut all = vec![0; len];
        let done = image.write_with(one, own, &mut all);
        done.map(|_| all).ok_or(BadProgram::Place)
    }
}
/// How long the program wants its stacks. The pages come with the first touch, so it all is there from the beginning, and `SizeOfStackCommit`
/// says nothing here.
fn stack_of(file: &[u8]) -> Result<Pages, BadProgram> {
    let mut wants = PeHeaders::parse(file)?.optional.size_of_stack_reserve;
    if wrong!(EveryStackIsTheSame) {
        wants = 1 << 20
    }
    let whole = wants.max(1).checked_next_multiple_of(STEP);
    let whole = whole.filter(|len| *len <= LONGEST_STACK);
    let whole = whole.and_then(|len| usize::try_from(len).ok());
    Ok(pages_for(whole.ok_or(BadProgram::Place)?))
}
/// What our `ntdll` has to know of a file that lies there, to find its functions.
fn loaded(
    file: &[u8],
    wanted: Wanted,
    numbers: Numbers,
    plan: &MappingPlan<'_>,
) -> Result<LoadedImage, BadProgram> {
    let heads = PeHeaders::parse_as(file, wanted)?;
    // "Exception Table" in "Optional header data directories".
    let functions = heads.data_directory(3);
    // "Export Table", in the same list.
    let exports = heads.data_directory(0);
    Ok(LoadedImage {
        base: GuestVa::new(plan.image_base.as_u64()),
        len: heads.optional.size_of_image,
        functions: functions.map_or(Rva(0), |its| its.virtual_address),
        functions_len: functions.map_or(0, |its| its.size),
        exports: exports.map_or(Rva(0), |its| its.virtual_address),
        exports_len: exports.map_or(0, |its| its.size),
        numbers,
        path: UnicodeString::empty(),
    })
}
fn parts_of(all: &[Piece], lie: Lie) -> Result<Parts, BadProgram> {
    let parts = all.iter().map(|piece| {
        // What is behind it is zero anyway.
        let last = piece.bytes.iter().rposition(|byte| *byte != 0);
        let mut rights = piece.rights;
        if wrong!(DataMayRun) {
            rights = rights.map(|its| Rights {
                execute: true,
                ..its
            })
        }
        Some(Laid {
            pages: VaRange {
                start: UserVa::new(piece.at)?,
                pages: piece.pages,
            },
            rights,
            begins: piece.begins,
            bytes: last.map_or(Some(&[][..]), |last| piece.bytes.get(..=last))?,
        })
    });
    let parts: Option<Vec<_>> = parts.collect();
    Parts::of(&parts.ok_or(BadProgram::Place)?, lie)
}

/// Adds the parts of a file, each with its own rights. Without a place it goes where its file wants to be. Ours hear of nothing.
fn lay_out<'f, P: ExportProvider>(
    file: &'f [u8],
    at: Option<u64>,
    wanted: Wanted,
    libraries: P,
    all: &mut Vec<Piece>,
    hears: Option<&mut Hearing>,
) -> Result<MappingPlan<'f>, BadProgram> {
    let mut loader = PeLoader::new(libraries).wanted(wanted);
    if let Some(at) = at {
        loader = loader.with_base(VirtualAddress::new(at))
    }
    let plan = loader.load(file)?;
    let len = usize::try_from(plan.total_virtual_size).ok();
    let fits = |len: &usize| *len <= LARGEST || wrong!(AnyLengthIsLaidOut);
    let len = len.filter(fits).ok_or(BadProgram::Place)?;
    let mut whole = vec![0; len];
    plan.apply_to_buffer(file, &mut whole)?;
    if let Some(hears) = hears
        && let Some(number) = hears.adds(&plan, wanted)?
    {
        plan.numbers_its_data(number, &mut whole)
            .map_err(|_| BadProgram::ThreadLocal)?
    }
    let mut regions: Vec<_> = plan.regions.iter().collect();
    regions.sort_by_key(|region| region.virtual_range.start);
    let mut end = None;
    for region in regions {
        let start = region.virtual_range.start.as_u64();
        // A file is one region, so nobody can have what lies between two of its parts.
        let hole = end.and_then(|end| Some((end, start.checked_sub(end).filter(|len| *len > 0)?)));
        if let Some((at, len)) = hole {
            all.push(Piece {
                at,
                pages: pages_for(usize::try_from(len).map_err(|_| BadProgram::Place)?),
                rights: None,
                begins: None,
                bytes: Vec::new(),
            })
        }
        let first = start.checked_sub(plan.image_base.as_u64());
        let first = first.and_then(|first| usize::try_from(first).ok());
        let its = first.and_then(|first| {
            let end = first.checked_add(usize::try_from(region.virtual_range.len()).ok()?)?;
            whole.get(first..end)
        });
        let bytes = its.ok_or(BadProgram::Place)?;
        let rights = rights(region.protection);
        let pages = pages_for(bytes.len());
        let begins = end.is_none().then_some(Region::File);
        end = Some(start.saturating_add(pages.bytes()));
        if rights.is_none() {
            // Nobody can read what nobody may touch.
            all.push(Piece {
                at: start,
                pages,
                rights,
                begins,
                bytes: Vec::new(),
            });
            continue;
        }
        // The kernel has zeros enough, so long runs of them needn't go along.
        for (nth, its) in stretches(bytes).into_iter().enumerate() {
            all.push(Piece {
                at: start.checked_add(its.at as u64).ok_or(BadProgram::Place)?,
                pages: its.pages,
                rights,
                begins: begins.filter(|_| nth == 0),
                bytes: its.bytes.to_vec(),
            })
        }
    }
    Ok(plan)
}
/// Only for a test: each of these is laid out, and nothing comes of it.
#[cfg(test)]
pub(crate) fn looks_at(
    more: &[carrick_pe_loader::needs::Found<'_>],
    libraries: &Libraries,
) -> Result<(), BadProgram> {
    more.iter().try_for_each(|its| {
        let at = Some(its.at.as_u64());
        let hears = &mut Hearing::default();
        lay_out(
            its.file,
            at,
            Wanted::Library,
            libraries,
            &mut Vec::new(),
            Some(hears),
        )
        .map(drop)
    })
}
/// Its heads may say any length, and here all of it lies in our own memory for a while. Node's own `node.exe` has 96.3 MiB, and no program has asked for more yet.
const LARGEST: usize = 128 << 20;
fn rights(protection: PageProtection) -> Option<Rights> {
    match protection {
        PageProtection::ReadOnly => Some(READ),
        PageProtection::ReadWrite => Some(WRITE),
        PageProtection::ReadExecute => Some(Rights {
            execute: true,
            ..READ
        }),
        PageProtection::ExecuteReadWrite => Some(Rights {
            execute: true,
            ..WRITE
        }),
        PageProtection::NoAccess => None,
    }
}

#[cfg(test)]
mod tests;
