//! Which functions our own libraries offer, and whether anybody has asked real Windows about each.
//!
//! What a library offers is in its file, and what a program asks about is in its own: it imports the function. Only for what a program
//! finds by its name there is a short list, `FOUND_BY_NAME`, and each name in it has to be in that program. The question counts once Windows
//! has answered it, so the program has to have a recording.
use crate::programs::{
    root, Kept, Kind, ALL, FIRST_CALLS, LIBRARY_NAMES, MORE_ANSWERS, NODE_MORE, NODE_PRINTS,
    NODE_READS, NODE_SPENDS, OWN_CODE,
};
use carrick_nt_abi::exports::OURS;
use carrick_nt_user::{is_a_set, BEHIND_THE_SETS};
use carrick_pe_loader::{parse_all_imports, parse_export_directory, ImportSymbol, PeHeaders};
use carrick_wire::wrong;
use std::collections::BTreeSet;

/// A function of a library. The library's name is in small letters, because Windows doesn't care.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Function {
    pub library: String,
    /// Its name, or `#` and its number if it has none.
    pub name: String,
}

/// What a program finds by its name and calls then. That isn't in its list of imports.
const FOUND_BY_NAME: [(Kept, &str, &str); 30] = [
    (LIBRARY_NAMES, "bcryptprimitives.dll", "ProcessPrng"),
    (MORE_ANSWERS, "ntdll.dll", "RtlGetVersion"),
    (MORE_ANSWERS, "ntdll.dll", "RtlGetCurrentPeb"),
    (FIRST_CALLS, "ntdll.dll", "NtDeviceIoControlFile"),
    (FIRST_CALLS, "ntdll.dll", "NtSetInformationFile"),
    (FIRST_CALLS, "ntdll.dll", "NtQueryVolumeInformationFile"),
    (FIRST_CALLS, "ntdll.dll", "NtQueryDirectoryFile"),
    (FIRST_CALLS, "ntdll.dll", "NtQuerySystemInformation"),
    (FIRST_CALLS, "ntdll.dll", "NtQueryInformationProcess"),
    (FIRST_CALLS, "ntdll.dll", "VerSetConditionMask"),
    (FIRST_CALLS, "user32.dll", "GetSystemMetrics"),
    (NODE_PRINTS, "ntdll.dll", "RtlCaptureStackBackTrace"),
    (OWN_CODE, "ntdll.dll", "RtlAddGrowableFunctionTable"),
    (NODE_READS, "kernel32.dll", "AreFileApisANSI"),
    (NODE_READS, "kernel32.dll", "GetDynamicTimeZoneInformation"),
    (NODE_READS, "kernel32.dll", "GetGeoInfoW"),
    (NODE_READS, "kernel32.dll", "GetProcessIoCounters"),
    (NODE_READS, "kernel32.dll", "GetUserGeoID"),
    (NODE_READS, "kernel32.dll", "K32GetProcessMemoryInfo"),
    (OWN_CODE, "ntdll.dll", "RtlDeleteGrowableFunctionTable"),
    (NODE_SPENDS, "ws2_32.dll", "GetHostNameW"),
    (NODE_MORE, "crypt32.dll", "CertOpenStore"),
    (NODE_MORE, "crypt32.dll", "CertEnumCertificatesInStore"),
    (NODE_MORE, "crypt32.dll", "CertCloseStore"),
    (NODE_MORE, "dbghelp.dll", "SymInitialize"),
    (NODE_MORE, "dbghelp.dll", "SymCleanup"),
    (NODE_MORE, "dbghelp.dll", "SymSetOptions"),
    (NODE_MORE, "dbghelp.dll", "SymGetOptions"),
    (NODE_MORE, "dbghelp.dll", "SymFromAddr"),
    (NODE_MORE, "dbghelp.dll", "SymGetLineFromAddr64"),
];

/// All that one of our libraries offers to a program.
pub fn offered(library: &Kept) -> Result<BTreeSet<Function>, String> {
    let file = library.read();
    let no = |why: String| format!("{}: {why}", library.file);
    let heads = PeHeaders::parse(&file).map_err(|why| no(why.to_string()))?;
    let its = parse_export_directory(&heads, &file).map_err(|why| no(why.to_string()))?;
    let its = its.ok_or_else(|| no("it offers nothing".into()))?;
    let name = |name| Function {
        library: library.file.to_ascii_lowercase(),
        name,
    };
    let named: BTreeSet<_> = its.names.values().collect();
    let numbers = its.exports.iter().map(|one| one.ordinal);
    let numbers = numbers.filter(|number| !named.contains(number));
    let mut all: BTreeSet<_> = its.names.keys().cloned().map(name).collect();
    all.extend(numbers.map(|number| name(format!("#{number}"))));
    if wrong!(AnExportNobodyAskedFor) {
        all.insert(name("Beep".into()));
    }
    Ok(all)
}

/// All that a program calls.
pub fn asks_about(program: &Kept) -> Result<BTreeSet<Function>, String> {
    let file = program.read();
    let no = |why: String| format!("{}: {why}", program.file);
    let heads = PeHeaders::parse(&file).map_err(|why| no(why.to_string()))?;
    let its = parse_all_imports(&heads, &file).map_err(|why| no(why.to_string()))?;
    let library = |name: String| {
        let wanted: Vec<_> = name.encode_utf16().collect();
        if is_a_set(&wanted) {
            BEHIND_THE_SETS.into()
        } else {
            name.to_ascii_lowercase()
        }
    };
    let its = its.into_iter().map(|one| Function {
        library: library(one.dll_name),
        name: match one.symbol {
            ImportSymbol::Named(name) => name,
            ImportSymbol::Ordinal(number) => format!("#{number}"),
        },
    });
    let mut its: BTreeSet<_> = its.collect();
    for (by, library, name) in FOUND_BY_NAME {
        if by.file != program.file {
            continue;
        }
        let text = [name.as_bytes(), &[0]].concat();
        if !file.windows(text.len()).any(|its| its == text) {
            return Err(no(format!("it doesn't know the name {name}")));
        }
        its.insert(Function {
            library: library.into(),
            name: name.into(),
        });
    }
    Ok(its)
}

/// Has Windows run it?
fn is_recorded(program: &Kept) -> bool {
    let name = program.file.trim_end_matches(".exe");
    let recordings = root().join("tests/oracle/receipts");
    recordings.join(name).with_extension("json").exists()
}

/// What our libraries offer, and no recorded program has called on Windows.
pub fn unasked() -> Result<BTreeSet<Function>, String> {
    let mut left = BTreeSet::new();
    for library in ALL.iter().filter(|one| one.kind == Kind::Library) {
        left.extend(offered(library)?)
    }
    for program in ALL.iter().filter(|one| one.kind == Kind::Program) {
        if is_recorded(program) {
            for asked in asks_about(program)? {
                left.remove(&asked);
            }
        }
    }
    left.retain(|one| !one.name.starts_with(OURS));
    Ok(left)
}
