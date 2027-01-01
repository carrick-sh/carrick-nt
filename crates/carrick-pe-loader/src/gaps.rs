//! What a program's files find in other libraries, and what becomes of a function that nobody has.
use crate::{
    file_name,
    names_of_ours::{is_ours, sent_to, WS2_32},
    needs::Found,
    parse_export_directory, ExportDirectoryInfo, ExportProvider, ImportError, ImportSymbolRef,
    Limit, PeError, PeExportProvider, PeHeaders, VirtualAddress, Wanted,
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::{String, ToString},
    vec::Vec,
};
use carrick_nt_user::socket_function;
use carrick_wire::wrong;
use core::{cell::RefCell, fmt};

/// Each of them has one.
const PAGE: u64 = 4096;

/// What happens if a program or a library of its own names a function that nobody has, or a library.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IfMissing {
    /// It doesn't start, and the error says what is missing. Windows does the same.
    #[default]
    StopsTheStart,
    /// It starts, and there is a list of them all. **When the program calls one of those functions, it ends** with the code
    /// `0xc0000139`, and says on its standard error which one it was. None of its handlers hears of it. No function ever gives an answer that nobody has thought about.
    ///
    /// Reading or writing at the function's address ends the program too. A program that only asks whether a function is there (`GetProcAddress`) hears that it isn't.
    EndsWhenCalled,
}
/// A function that a program names and nobody has.
///
/// **Both names are what somebody's file says, letter by letter.** Whoever prints one of them has to escape it first. As text (`to_string`) it's `library: function`, without anything that a terminal would do something about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingFunction {
    /// As the file calls it that names it.
    pub library: String,
    /// Its name, or `#` and its number.
    pub function: String,
}
impl fmt::Display for MissingFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let MissingFunction { library, function } = self;
        write!(f, "{}: {}", shown(library), shown(function))
    }
}
/// Without anything that a terminal would do something about.
///
/// Bare: a name in somebody's file.
fn shown(name: &str) -> String {
    if wrong!(ANameTalksToTheTerminal) {
        return name.into();
    }
    name.escape_default().to_string()
}
/// The same with an end, for what the program says itself.
///
/// Bare: a name in somebody's file.
pub fn cut(name: &str) -> String {
    /// Bare: a count of letters.
    const MOST: usize = 200;
    let its = shown(name);
    match its.char_indices().nth(MOST) {
        Some(_) if !wrong!(ALongNameIsSaidWhole) => {
            its.chars().take(MOST).collect::<String>() + "..."
        }
        _ => its,
    }
}
/// Every way to write the name of one library becomes this one.
///
/// Bare: names of libraries.
fn really_meant(library: &str) -> String {
    if wrong!(AnotherSpellingIsAnotherLibrary) {
        return library.into();
    }
    let whole = file_name(library);
    is_ours(&whole).unwrap_or(&whole).to_ascii_lowercase()
}
/// Everything that one program's files name and nobody has.
#[derive(Default)]
pub struct Gaps {
    if_missing: IfMissing,
    /// In small letters.
    libraries: BTreeSet<String>,
    functions: RefCell<Functions>,
    /// The first page of those functions.
    at: VirtualAddress,
}
/// Each is there once, in the order in which the files name them.
#[derive(Default)]
struct Functions {
    all: Vec<MissingFunction>,
    /// Which one it is, by the library that is really meant and its name.
    ///
    /// Bare: places in the list.
    places: BTreeMap<(String, String), usize>,
}
impl Gaps {
    /// The page of the first function that nobody has will lie there.
    pub fn new(if_missing: IfMissing, at: VirtualAddress) -> Gaps {
        Gaps {
            if_missing,
            at,
            ..Gaps::default()
        }
    }
    pub(crate) fn may_start_without(&self) -> bool {
        self.if_missing == IfMissing::EndsWhenCalled
    }
    pub(crate) fn adds_library(&mut self, name: &str) {
        self.libraries.insert(name.to_ascii_lowercase());
    }
    pub(crate) fn has_library(&self, name: &str) -> bool {
        self.libraries.contains(&name.to_ascii_lowercase())
    }
    /// What the program lacks, in the order of the pages.
    pub fn functions(self) -> Vec<MissingFunction> {
        self.functions.into_inner().all
    }
    /// The page of this one.
    fn page(&self, its: MissingFunction) -> Result<VirtualAddress, ImportError> {
        let mut functions = self.functions.borrow_mut();
        let Functions { all, places } = &mut *functions;
        let function = if wrong!(TheListHidesOne) {
            String::new()
        } else {
            its.function.clone()
        };
        let next = all.len();
        let nth = places.entry((really_meant(&its.library), function));
        let nth = *nth.or_insert(next);
        if nth == next {
            all.push(its)
        }
        // There are at most as many as imports.
        let place = (nth as u64).checked_mul(PAGE);
        let place = place.and_then(|place| self.at.as_u64().checked_add(place));
        let place = place.ok_or(ImportError::TooManyImports {
            limit: Limit::Imports.most(),
        })?;
        Ok(VirtualAddress::new(place))
    }
}
/// What the files of a program find: a function, or the page of one that nobody has.
pub struct OrMissing<'a>(pub &'a Libraries, pub &'a Gaps);
impl ExportProvider for &OrMissing<'_> {
    fn resolve(
        &self,
        dll: &str,
        symbol: ImportSymbolRef<'_>,
    ) -> Result<VirtualAddress, ImportError> {
        let OrMissing(libraries, gaps) = self;
        let found = libraries.resolve(dll, symbol);
        if gaps.if_missing == IfMissing::StopsTheStart {
            return found;
        }
        let (library, function) = match found {
            Err(ImportError::SymbolNotFound { dll, symbol }) => (dll, symbol),
            Err(ImportError::OrdinalNotFound { dll, ordinal }) => (dll, format!("#{ordinal}")),
            other => return other,
        };
        gaps.page(MissingFunction { library, function })
    }
}

/// What a file can find by its name when it's laid out.
pub struct Libraries(PeExportProvider);
impl Default for Libraries {
    fn default() -> Libraries {
        Libraries(PeExportProvider::with_other_names(sent_to))
    }
}
impl Libraries {
    /// One of ours. Their numbers aren't Windows' (`winsock_start.exe` has `WSAStartup`: 1 here, 115 there).
    ///
    /// Bare: its name, and its file.
    pub fn ours(&mut self, name: &str, file: &[u8], at: VirtualAddress) -> Result<(), PeError> {
        let headers = PeHeaders::parse(file)?;
        let known = if name == WS2_32 {
            socket_function
        } else {
            |_| None
        };
        self.0.gives_only_by_name(name, known);
        self.offers(name, at, &headers, file)
    }
    /// Somebody else's.
    pub fn found(&mut self, its: &Found<'_>) -> Result<(), PeError> {
        let headers = PeHeaders::parse_as(its.file, Wanted::Library)?;
        self.offers(&its.name, its.at, &headers, its.file)
    }
    /// Nobody has it, so it offers nothing.
    pub fn lacks(&mut self, gaps: &Gaps) {
        for name in &gaps.libraries {
            let (nowhere, nothing) = (VirtualAddress::new(0), ExportDirectoryInfo::default());
            self.0.register_module(name, nowhere, nothing)
        }
    }
    fn offers(
        &mut self,
        name: &str,
        at: VirtualAddress,
        headers: &PeHeaders,
        file: &[u8],
    ) -> Result<(), PeError> {
        let its = parse_export_directory(headers, file).map_err(PeError::Export)?;
        // A library can offer nothing. Whoever wants something of it hears that it isn't there.
        let its = its.unwrap_or_default();
        self.0.register_module(name, at, its);
        Ok(())
    }
}
impl ExportProvider for &Libraries {
    fn resolve(
        &self,
        dll: &str,
        symbol: ImportSymbolRef<'_>,
    ) -> Result<VirtualAddress, ImportError> {
        let whole = file_name(dll);
        let its = is_ours(&whole).unwrap_or(&whole);
        // A program that misses something hears the name that it has in its file. If that library has sent it on to another one, it hears of that.
        let mut found = self.0.resolve(its, symbol);
        if let Err(
            ImportError::SymbolNotFound { dll: named, .. }
            | ImportError::OrdinalNotFound { dll: named, .. }
            | ImportError::OnlyByName { dll: named, .. },
        ) = &mut found
        {
            if named.eq_ignore_ascii_case(its) {
                *named = dll.into()
            }
        }
        if wrong!(AMissingImportPasses) {
            return found.or(Ok(VirtualAddress::new(0)));
        }
        found
    }
}
