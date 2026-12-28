//! Lays a program out in memory: its own file, our libraries, a stack, and the three blocks that they look for.
use crate::launch::{Laid, Ready};
use carrick::LaunchSpec;
use carrick_arch::{PAGE, Pages, Rights, UserVa, VaRange};
use carrick_nt_abi::{GuestVa, LoadedImage, NtHandle, Rva, ThreadSlots};
use carrick_nt_payload::{Region, Start};
use carrick_pe_loader::{
    ExportError, ExportProvider, ExportTarget, ImportError, ImportSymbolRef, MappingError,
    MappingPlan, PageProtection, PeError, PeExportProvider, PeHeaders, PeLoader,
    ProcessMemoryConfig, ProcessMemoryImage, VirtualAddress, parse_export_directory,
};
use carrick_wire::wrong;
use std::{error::Error, fmt, io};

/// Our own. `cargo xtask programs` makes them from their sources.
const NTDLL: &[u8] = include_bytes!("../../../programs/ntdll.dll");
const KERNEL32: &[u8] = include_bytes!("../../../programs/kernel32.dll");
const BCRYPTPRIMITIVES: &[u8] = include_bytes!("../../../programs/bcryptprimitives.dll");
/// Where a program's first thread begins, in our `ntdll`. It calls the entry point, and ends itself if that returns. The process ends with its
/// last thread.
const BEGINS: &str = "carrick_process_start";

/// Where a thread goes on after an instruction of its program has failed.
const HEARS: &str = "carrick_exception";

/// Each is a multiple of 64 KiB, as every place on Windows is (`VirtualAlloc`, "allocation granularity"), and has 256 MiB for itself. A
/// program lies where its file says, far below these. Nothing here is random: that would only make a failure harder to repeat.
const PARAMETERS_AT: u64 = 0x7ffc_0000_0000;
const PROCESS_AT: u64 = 0x7ffc_1000_0000;
const THREAD_AT: u64 = 0x7ffc_2000_0000;
const STACK_AT: u64 = 0x7ffc_3000_0000;
const KERNEL32_AT: u64 = 0x7ffd_0000_0000;
const NTDLL_AT: u64 = 0x7ffd_1000_0000;
const BCRYPTPRIMITIVES_AT: u64 = 0x7ffd_2000_0000;
/// Nobody may touch the first pages of the stack's place, so a program that needs more than its stack ends there. They are 64 KiB.
const GUARD: Pages = Pages(16);
/// The longest first stack: there has to be room for it before the next thing.
const LONGEST_STACK: u64 = 128 << 20;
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

/// A console program, and what it is told.
#[derive(Clone, Debug)]
pub struct Program {
    /// The whole file.
    ///
    /// Bare: somebody's program, and nobody has looked at it yet.
    pub file: Vec<u8>,
    /// Where the program thinks that its file is, as Windows writes a path. Nobody looks there.
    pub path: String,
    /// All of it, the program's own name too.
    pub command_line: String,
    /// Names and values, in the order in which the program finds them.
    pub environment: Vec<(String, String)>,
}
impl Program {
    /// It's called `C:\program.exe`, and has an empty command line and no environment.
    pub fn new(file: Vec<u8>) -> Program {
        Program {
            file,
            path: r"C:\program.exe".into(),
            command_line: String::new(),
            environment: Vec::new(),
        }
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
    /// It wants to lie where something else is, or where no program can be.
    Place,
    /// The command line is longer than Windows allows, or it has a zero in it.
    CommandLine,
    /// The same for its own path, or there is none.
    Path,
    /// A name or a value has a zero in it, or a name is empty or has a `=` in it.
    Environment,
    /// It has thread-local data (`.tls`), which is not supported yet.
    ThreadLocal,
    /// It has delay-loaded imports, which are not supported yet.
    DelayImports,
    /// The program is copied to a file without a name, where `TMPDIR` says, and that went wrong.
    NoRoom(io::ErrorKind),
}
impl From<PeError> for BadProgram {
    fn from(why: PeError) -> Self {
        let missing = |library, function| BadProgram::Missing { library, function };
        if let PeError::Import(ImportError::SymbolNotFound { dll, symbol }) = why {
            missing(dll, symbol)
        } else if let PeError::Import(ImportError::OrdinalNotFound { dll, ordinal }) = why {
            missing(dll, format!("#{ordinal}"))
        } else {
            BadProgram::File(why)
        }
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
            BadProgram::Place => f.write_str("it wants to lie where it can't"),
            BadProgram::CommandLine => f.write_str("its command line is too long, or has a zero"),
            BadProgram::Path => f.write_str("its own path is empty or too long, or has a zero"),
            BadProgram::Environment => f.write_str("its environment has a name that can't be"),
            BadProgram::ThreadLocal => {
                f.write_str("it has thread-local data (.tls), which is not supported")
            }
            BadProgram::DelayImports => {
                f.write_str("it has delay-loaded imports, which are not supported")
            }
            BadProgram::NoRoom(why) => write!(f, "there is no file for its bytes: {why}"),
        }
    }
}
impl Error for BadProgram {}

impl TryFrom<Program> for LaunchSpec {
    type Error = BadProgram;
    /// Nobody hears what it says, unless you say so. Its bytes are in a file without a name, which takes room where `TMPDIR` says. It's gone
    /// with the last launch that has it and the last machine that has run it.
    fn try_from(program: Program) -> Result<LaunchSpec, BadProgram> {
        ready(&program)?.launch()
    }
}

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

fn ready(program: &Program) -> Result<Ready, BadProgram> {
    let Program {
        file,
        path,
        command_line,
        environment,
    } = program;
    let length = path.encode_utf16().count();
    let cant_be = length == 0 || length > LONGEST_PATH || path.contains('\0');
    if cant_be && !wrong!(AnyPathWillDo) {
        return Err(BadProgram::Path);
    }
    if command_line.encode_utf16().count() > LONGEST_COMMAND_LINE || command_line.contains('\0') {
        return Err(BadProgram::CommandLine);
    }
    let bad = |(name, value): &(String, String)| {
        name.is_empty() || name.contains(['=', '\0']) || value.contains('\0')
    };
    if environment.iter().any(bad) {
        return Err(BadProgram::Environment);
    }

    let mut all = Vec::new();
    let mut libraries = Libraries::default();
    let ntdll = lay_out(NTDLL, Some(NTDLL_AT), &libraries, &mut all)?;
    let [begins, hears] = libraries.add("ntdll.dll", NTDLL, ntdll.image_base)?;
    let kernel32 = lay_out(KERNEL32, Some(KERNEL32_AT), &libraries, &mut all)?;
    libraries.add("kernel32.dll", KERNEL32, kernel32.image_base)?;
    let random = lay_out(
        BCRYPTPRIMITIVES,
        Some(BCRYPTPRIMITIVES_AT),
        &libraries,
        &mut all,
    )?;
    libraries.add("bcryptprimitives.dll", BCRYPTPRIMITIVES, random.image_base)?;
    let own = lay_out(file, None, &libraries, &mut all)?;

    let images = [
        loaded(file, &own)?,
        loaded(KERNEL32, &kernel32)?,
        loaded(NTDLL, &ntdll)?,
        loaded(BCRYPTPRIMITIVES, &random)?,
    ];
    let environment: Vec<_> = environment
        .iter()
        .map(|(name, value)| (&**name, &**value))
        .collect();
    let stack = stack_of(file)?;
    let stack_end = LOWEST.saturating_add(stack.bytes());
    let blocks = ProcessMemoryImage::build(&ProcessMemoryConfig {
        teb_va: VirtualAddress::new(THREAD_AT),
        peb_va: VirtualAddress::new(PROCESS_AT),
        process_parameters_va: VirtualAddress::new(PARAMETERS_AT),
        image_path: path,
        command_line,
        environment: &environment,
        standard_input: NtHandle::FIRST_INPUT,
        standard_output: NtHandle::FIRST_OUTPUT,
        standard_error: NtHandle::FIRST_ERROR,
        images,
        stack: (VirtualAddress::new(LOWEST), VirtualAddress::new(stack_end)),
    });
    let params = blocks.process_parameters_bytes;
    for (at, len, bytes, whose) in [
        // The slots for thread-local data begin with zeros.
        (
            THREAD_AT,
            ThreadSlots::BLOCK_LEN,
            blocks.teb_bytes,
            Region::Thread,
        ),
        (
            PROCESS_AT,
            blocks.peb_bytes.len(),
            blocks.peb_bytes,
            Region::Own,
        ),
        (PARAMETERS_AT, params.len(), params, Region::Own),
    ] {
        all.push(Piece {
            at,
            pages: pages_for(len),
            rights: Some(WRITE),
            begins: Some(whose),
            bytes,
        })
    }
    let mut room = |at, pages, rights| {
        all.push(Piece {
            at,
            pages,
            rights,
            begins: Some(Region::Thread),
            bytes: Vec::new(),
        })
    };
    room(STACK_AT, GUARD, None);
    room(LOWEST, stack, Some(WRITE));

    let mut sp = stack_end.saturating_sub(AS_AFTER_A_CALL);
    if wrong!(TheStackIsStraight) {
        sp = sp.saturating_sub(8)
    }
    let place = |at| UserVa::new(at).ok_or(BadProgram::Place);
    let start = Start {
        pc: place(begins.ok_or(BadProgram::Place)?.as_u64())?,
        sp: place(sp)?,
        entry: place(own.entry_point.as_u64())?,
        thread: place(THREAD_AT)?,
        exceptions: place(hears.ok_or(BadProgram::Place)?.as_u64())?,
    };
    write(start, all)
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
        _gap: 0,
    })
}
fn write(start: Start, mut all: Vec<Piece>) -> Result<Ready, BadProgram> {
    all.sort_by_key(|piece| piece.at);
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
    Ready::of(start, &parts.ok_or(BadProgram::Place)?)
}

/// What a file can find by its name when it's laid out.
#[derive(Default)]
struct Libraries(PeExportProvider);
impl Libraries {
    /// Returns where a thread begins, and where it hears of an exception, if this library has that.
    fn add(
        &mut self,
        name: &str,
        file: &[u8],
        base: VirtualAddress,
    ) -> Result<[Option<VirtualAddress>; 2], BadProgram> {
        let headers = PeHeaders::parse(file)?;
        let none = |_: ExportError| BadProgram::Missing {
            library: name.into(),
            function: "anything".into(),
        };
        let exports = parse_export_directory(&headers, file).map_err(none)?;
        let exports = exports.ok_or(BadProgram::Place)?;
        let ours = [BEGINS, HEARS].map(|name| match exports.find_by_name(name)?.target {
            ExportTarget::Rva(rva) => base.place(rva),
            ExportTarget::Forwarder(_) => None,
        });
        self.0.register_module(name, base, exports);
        Ok(ours)
    }
}
impl ExportProvider for &Libraries {
    fn resolve(
        &self,
        dll: &str,
        symbol: ImportSymbolRef<'_>,
    ) -> Result<VirtualAddress, ImportError> {
        let found = self.0.resolve(dll, symbol);
        if wrong!(AMissingImportPasses) {
            return found.or(Ok(VirtualAddress::new(NTDLL_AT)));
        }
        found
    }
}

/// Adds the parts of a file, each with its own rights. Without a place it goes where its file wants to be.
fn lay_out<'f>(
    file: &'f [u8],
    at: Option<u64>,
    libraries: &Libraries,
    all: &mut Vec<Piece>,
) -> Result<MappingPlan<'f>, BadProgram> {
    let mut loader = PeLoader::new(libraries);
    if let Some(at) = at {
        loader = loader.with_base(VirtualAddress::new(at))
    }
    let plan = loader.load(file)?;
    if plan.tls.is_some() && !wrong!(TlsIsIgnored) {
        return Err(BadProgram::ThreadLocal);
    }
    if !plan.delay_imports.is_empty() && !wrong!(DelayImportsAreIgnored) {
        return Err(BadProgram::DelayImports);
    }
    let len = usize::try_from(plan.total_virtual_size).ok();
    let len = len.filter(|len| *len <= LARGEST).ok_or(BadProgram::Place)?;
    let mut whole = vec![0; len];
    plan.apply_to_buffer(file, &mut whole)?;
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
        all.push(Piece {
            at: start,
            pages,
            rights,
            begins,
            // Nobody can read what nobody may touch.
            bytes: rights.map_or(Vec::new(), |_| bytes.to_vec()),
        })
    }
    Ok(plan)
}
/// Its heads may say any length, and here all of it lies in our own memory for a while. No program has asked for more yet.
const LARGEST: usize = 64 << 20;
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
