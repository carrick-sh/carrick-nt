//! Lays out in memory what every program begins with: our libraries, a short stack, and the blocks that they look for. The program's own file goes along as it is, and its first thread reads it there (`libraries/program.rs`
//! of our `ntdll`). That's the same for a program that another one starts.
//!
//! The host still looks at all files of the program first, so whoever starts it hears what is wrong with them before there is a machine.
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
    BaseList, GuestVa, HearingFile, LoadedImage, MachineName, MissingFunctions, NtHandle, Numbers,
    OurParameters, Peb, Rva, StartsLike, StartupInfo, Teb, ThreadSlots, UnicodeString,
};
use carrick_nt_payload::{Image, Lie, MayLack, Part, Region, Start, Stretch, told_at};
use carrick_nt_user::{AboveStack, Block, ItsStack, Line, REGION as HEAP_LEN, Told, large_name};
use carrick_pe_loader::{
    ExportProvider, ImportError, ImportSymbolRef, Left, MappingError, MappingPlan, PageProtection,
    PeError, PeHeaders, PeLoader, VirtualAddress, Wanted,
    gaps::{Gaps, IfMissing, Libraries, MissingFunction, OrMissing},
    needs::{Found, Installed, Needs},
};
use carrick_wire::{bytes_of, wrong};
use std::{error::Error, fmt, io, iter};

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
/// The list of all that ([`BaseList`]). It names itself, so every program can start others.
const BASE_AT: u64 = 0x7ffc_0c00_0000;
const PROCESS_AT: u64 = 0x7ffc_1000_0000;
const THREAD_AT: u64 = 0x7ffc_2000_0000;
const STACK_AT: u64 = 0x7ffc_3000_0000;
/// The longest first stack: there has to be room for it before the next thing.
const LONGEST_STACK: u64 = 128 << 20;
/// The program reads its file on this stack, before anybody knows how long its own has to be. It goes when that one is there.
const READS_AT: u64 = 0x7ffc_4000_0000;
const READS_ON: u64 = 1 << 20;
/// A function finds a return address, and above that 32 bytes that are its own to use ("x64 calling convention"). The first one has
/// nowhere to return to, so the address is 0.
const AS_AFTER_A_CALL: u64 = 8 + 32;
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
    /// All of them are found and looked through here. The program itself puts them into its memory before its first step, and they stay to its end. If one is missing or damaged, the error names it, and says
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
        let file = Shared::of((&bytes, may_lack), Some(file), files)?;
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
    /// All parts that each launch has, as the program has them in its memory too, at [`BASE_AT`].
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
fn with_its_list(start: Start, mut parts: Parts) -> Result<(Vec<u8>, Parts), BadProgram> {
    // The list itself is one more, and what the program is told is another.
    let count = parts.all.len().saturating_add(2);
    if count as u64 > Image::MOST_PARTS && !wrong!(NobodyCountsTheParts) {
        return Err(BadProgram::TooManyParts);
    }
    let none = Part {
        pages: VaRange {
            start: UserVa::new(BASE_AT).ok_or(BadProgram::Place)?,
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
/// What the program knows of each image, and behind that list the texts. The program's `ntdll` fills in the first image, and then nobody can write to it any more. Behind the images is also a place for the one file that
/// hears of something from the start. The other one is where that lies.
fn list_of(images: Vec<(LoadedImage, String)>) -> Result<(Piece, GuestVa), BadProgram> {
    let mut texts = Vec::new();
    let mut bytes = Vec::new();
    let behind = |at: u64, len: Option<usize>| {
        let at = len.and_then(|len| at.checked_add(len as u64));
        at.ok_or(BadProgram::Place)
    };
    let hears = HearingFile::default();
    let hears_at = images.len().checked_mul(size_of::<LoadedImage>());
    let hears_at = behind(IMAGES_AT, hears_at)?;
    let texts_at = behind(hears_at, Some(size_of_val(&hears)))?;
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
    bytes.extend_from_slice(bytes_of(&hears));
    bytes.extend(texts);
    let its = Piece {
        at: IMAGES_AT,
        pages: pages_for(bytes.len()),
        rights: Some(WRITE),
        begins: Some(Region::Own),
        bytes,
    };
    Ok((its, GuestVa::new(hears_at)))
}
/// The second one is what goes into the file, and the third one what nobody has.
///
/// Bare: a program's file, and the bytes of all parts.
fn laid_out(
    file: &[u8],
    more: &Needs<'_>,
    gaps: Gaps,
) -> Result<(Layout, Vec<u8>, Vec<MissingFunction>), BadProgram> {
    let mut all = Vec::new();
    let mut libraries = Libraries::default();
    // The program's own comes first. Its `ntdll` fills that in.
    let mut images = vec![(LoadedImage::default(), String::new())];
    for its in &OURS {
        let at = Some(its.at);
        let plan = lay_out(its.file, at, Wanted::Program, &libraries, &mut all)?;
        let folder = if wrong!(OurLibrariesLieNowhere) {
            ""
        } else {
            r"C:\Windows\System32\"
        };
        images.push((loaded(its.file, &plan)?, format!("{folder}{}", its.name)));
        libraries.ours(its.name, its.file, VirtualAddress::new(its.at))?
    }
    let images_count = images.len() as u64;
    let (list, hears) = list_of(images)?;
    let images_len = list.pages.bytes();
    all.push(list);
    let of_ntdll = |function| {
        let ours = &OURS[0];
        let its = (&libraries).resolve(ours.name, ImportSymbolRef::Named(function));
        its.map_err(PeError::Import).map(VirtualAddress::as_u64)
    };
    let (begins, hears_of) = (of_ntdll(BEGINS)?, of_ntdll(HEARS)?);
    looks_at(file, &more.all, libraries, &gaps)?;
    let most_missing = gaps.most();
    let missing = gaps.functions();
    if most_missing != 0 {
        all.push(pages_of(most_missing))
    }
    let mut lies = |at, len, whose| {
        let len = usize::try_from(len).map_err(|_| BadProgram::Place)?;
        all.push(Piece {
            at,
            pages: pages_for(len),
            rights: Some(WRITE),
            begins: Some(whose),
            bytes: Vec::new(),
        });
        Ok::<_, BadProgram>(())
    };
    lies(READS_AT, READS_ON, Region::Own)?;
    // No thread has to make it, so no two can do that at the same time. A page of it needs memory only when it's touched.
    lies(HEAP_AT, HEAP_LEN, Region::Own)?;
    let stack_end = READS_AT.saturating_add(READS_ON);
    all.extend(blocks((READS_AT, stack_end)));

    let mut sp = stack_end.saturating_sub(AS_AFTER_A_CALL);
    if wrong!(TheStackIsStraight) {
        sp = sp.saturating_sub(8)
    }
    let place = |at| UserVa::new(at).ok_or(BadProgram::Place);
    let start = Start {
        pc: place(begins)?,
        sp: place(sp)?,
        // The program has none before its file is read.
        entry: place(begins)?,
        thread: place(THREAD_AT)?,
        exceptions: place(hears_of)?,
    };
    all.sort_by_key(|piece| piece.at);
    let (list, Parts { bytes, .. }) = with_its_list(start, parts_of(&all, Lie::InTheFile)?)?;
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
    let ours = OurParameters {
        standard_input: NtHandle::FIRST_INPUT,
        standard_output: NtHandle::FIRST_OUTPUT,
        standard_error: NtHandle::FIRST_ERROR,
        images: base.images,
        images_count,
        hears,
        heap: GuestVa::new(HEAP_AT),
        missing: MissingFunctions {
            pages: GuestVa::new(MISSING_AT),
            ..MissingFunctions::default()
        },
        base,
        start: StartsLike {
            flags: StartupInfo::HAS_HANDLES,
            ..StartsLike::default()
        },
        ..OurParameters::default()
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
/// What our `ntdll` has to know of one of our libraries, to find its functions. What it knows of the other files it writes down itself.
fn loaded(file: &[u8], plan: &MappingPlan<'_>) -> Result<LoadedImage, BadProgram> {
    let heads = PeHeaders::parse(file)?;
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
        numbers: Numbers::OURS,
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

/// The file as it will lie in memory, with all that it finds elsewhere. Without a place it goes where it wants to be.
///
/// Bare: a file, and what is in memory of it.
fn reads<'f, P: ExportProvider>(
    file: &'f [u8],
    at: Option<u64>,
    wanted: Wanted,
    libraries: P,
) -> Result<(MappingPlan<'f>, Vec<u8>), BadProgram> {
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
    Ok((plan, whole))
}
/// Everything that our `ntdll` will look at as the program begins, so that whoever starts it hears now what is wrong. Nothing else comes of it: the program reads its files by itself.
///
/// Bare: the program's file.
fn looks_at(
    file: &[u8],
    more: &[Found<'_>],
    mut libraries: Libraries,
    gaps: &Gaps,
) -> Result<(), BadProgram> {
    // They can name each other, so all are known before the first one is looked at.
    for its in more {
        libraries
            .found(its)
            .map_err(|why| BadProgram::from(why).of_library(&its.name))?
    }
    libraries.lacks(gaps);
    let theirs = &OrMissing(&libraries, gaps);
    let above = above_its_stack(file, None, Wanted::Program, theirs)?;
    let wants = PeHeaders::parse(file)?.optional.size_of_stack_reserve;
    let stack = ItsStack::new(wants, above, LONGEST_STACK);
    stack.ok_or(BadProgram::Place)?;
    looks_at_each(more, theirs)
}
/// The same for its libraries.
pub(crate) fn looks_at_each<P: ExportProvider + Copy>(
    more: &[Found<'_>],
    libraries: P,
) -> Result<(), BadProgram> {
    more.iter().try_for_each(|its| {
        let at = Some(its.at.as_u64());
        let done = above_its_stack(its.file, at, Wanted::Library, libraries);
        done.map(drop).map_err(|why| why.of_library(&its.name))
    })
}
/// How much each thread gets for the data that this file wants (`.tls`).
///
/// Bare: a file, a place, and a count of bytes.
fn above_its_stack<P: ExportProvider>(
    file: &[u8],
    at: Option<u64>,
    wanted: Wanted,
    libraries: P,
) -> Result<u64, BadProgram> {
    let (plan, mut whole) = reads(file, at, wanted, libraries)?;
    let Some(tls) = &plan.tls else { return Ok(0) };
    let bad = |_| BadProgram::ThreadLocal;
    let copied = plan.first_bytes(tls).map_err(bad)?;
    let len = copied.len().checked_add(tls.size_of_zero_fill.into());
    let mut above = AboveStack::default();
    let room = len.and_then(|len| above.takes(len, tls.characteristics));
    let room = room.and_then(|_| above.room());
    let room = room.ok_or(BadProgram::ThreadLocal)?;
    plan.numbers_its_data(0, &mut whole).map_err(bad)?;
    Ok(room.takes)
}
/// Adds the parts of one of our libraries, each with its own rights.
fn lay_out<'f, P: ExportProvider>(
    file: &'f [u8],
    at: Option<u64>,
    wanted: Wanted,
    libraries: P,
    all: &mut Vec<Piece>,
) -> Result<MappingPlan<'f>, BadProgram> {
    let (plan, whole) = reads(file, at, wanted, libraries)?;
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
