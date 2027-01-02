//! What the files of a program from another file name and nobody has, if whoever started the first program has let it start all the same (`IfMissing::EndsWhenCalled` of `carrick-nt`). Our kernel
//! tells that to each program's first thread, and it stands in the image. So no program can say it for another one.
//!
//! **It's as for the first program,** where the host does this (`gaps.rs` of `carrick-pe-loader`): each function has a page that nobody may touch, and the program ends when it touches one. A library
//! that comes later needs all that it names.
use super::{coming::puts, *};
use carrick_nt_abi::{LastWord, LastWords, MissingFunctions};
use carrick_pe_loader::gaps::{last_words, letters, same_library};
use core::{
    cell::RefCell,
    fmt::{self, Write},
    ops::Range,
};

const PAGE: u64 = 4096;
const ONLY_READ: u32 = 2;

/// Everything that one program's files name and nobody has.
pub(super) struct Missing {
    /// The page of the first function.
    pages: GuestVa,
    /// Bare: a count of pages.
    most: u64,
    found: RefCell<Found>,
}
#[derive(Default)]
struct Found {
    /// All names, one right behind the other.
    texts: Texts,
    /// Those that have no file.
    libraries: Vec<Range<usize>>,
    /// The library and the function, in the order of the pages.
    functions: Vec<[Range<usize>; 2]>,
}
impl Missing {
    /// `None` if the program has to have all that it names.
    ///
    /// # Safety
    /// Our loader has to have filled the block.
    ///
    /// Bare: a count of functions, as our kernel says it.
    pub(super) unsafe fn of_the_program(may_lack: u64) -> Option<Missing> {
        (may_lack != 0).then(|| Missing {
            pages: (*our_parameters()).missing.pages,
            most: may_lack,
            found: RefCell::default(),
        })
    }
    /// This library has no file.
    pub(super) fn adds_library(&self, name: &str) -> Result<(), NtStatus> {
        let Found {
            texts, libraries, ..
        } = &mut *self.found.borrow_mut();
        let its = texts.adds(format_args!("{name}"))?;
        puts(libraries, its)
    }
    pub(super) fn has_library(&self, name: &str) -> bool {
        let Found {
            texts, libraries, ..
        } = &*self.found.borrow();
        let mut all = libraries.iter().map(|its| texts.at(its));
        all.any(|its| same_library(its, name))
    }
    /// Bare: a count.
    pub(super) fn libraries(&self) -> usize {
        self.found.borrow().libraries.len()
    }
    /// The page of this function. Each has one, however many files name it.
    pub(super) fn page(
        &self,
        library: &str,
        function: ImportSymbolRef<'_>,
    ) -> Result<VirtualAddress, NtStatus> {
        let Found {
            texts, functions, ..
        } = &mut *self.found.borrow_mut();
        let before = texts.0.len();
        let its = match function {
            ImportSymbolRef::Named(name) => texts.adds(format_args!("{name}"))?,
            ImportSymbolRef::Ordinal(number) => texts.adds(format_args!("#{number}"))?,
        };
        let is = |[other, function]: &[Range<usize>; 2]| {
            texts.at(function) == texts.at(&its) && same_library(texts.at(other), library)
        };
        let nth = match functions.iter().position(is) {
            Some(nth) => {
                texts.0.truncate(before);
                nth
            }
            None => {
                let library = texts.adds(format_args!("{library}"))?;
                puts(functions, [library, its])?;
                functions.len() - 1
            }
        };
        let nth = nth as u64;
        // All lists of imports together have a limit, and there are as many pages.
        if nth >= self.most {
            return Err(NtStatus::STATUS_NO_MEMORY);
        }
        Ok(VirtualAddress::new(self.pages.as_u64() + nth * PAGE))
    }
    /// What the program says if it touches one of them, where it can only read it. All of it stays.
    pub(super) fn says(self) -> Result<MissingFunctions, NtStatus> {
        let Found {
            texts, functions, ..
        } = self.found.into_inner();
        if functions.is_empty() {
            return Ok(MissingFunctions {
                pages: self.pages,
                ..MissingFunctions::default()
            });
        }
        let mut said = Texts::default();
        let mut places = Vec::new();
        for [library, function] in &functions {
            let library = said.adds(Said(letters(texts.at(library))))?;
            let rest = said.adds(Said(last_words(texts.at(function))))?;
            puts(&mut places, [library, rest])?
        }
        let words_len = places.len() * size_of::<LastWords>();
        let mut room = Room::new(words_len + said.0.len(), Of::Anything)?;
        let texts_at = room.at.as_u64() + words_len as u64;
        let at = |its: Range<usize>| LastWord {
            at: GuestVa::new(texts_at + its.start as u64),
            len: its.len() as u64,
        };
        let count = places.len() as u64;
        let first = room.at.as_u64() as *mut LastWords;
        for (nth, [library, rest]) in places.into_iter().enumerate() {
            let its = LastWords {
                library: at(library),
                rest: at(rest),
            };
            // SAFETY: the room begins with a place for each, at the beginning of a page, and nobody else knows it.
            unsafe { first.add(nth).write(its) }
        }
        if let Some(to) = room.bytes().get_mut(words_len..) {
            to.copy_from_slice(&said.0)
        }
        becomes(room.at, room.len as u64, ONLY_READ)?;
        let words = room.at;
        room.stays();
        Ok(MissingFunctions {
            pages: self.pages,
            words,
            count,
        })
    }
}
/// It grows only if there is memory for that.
///
/// Bare: UTF-8.
#[derive(Default)]
struct Texts(Vec<u8>);
impl Texts {
    fn adds(&mut self, its: impl fmt::Display) -> Result<Range<usize>, NtStatus> {
        let from = self.0.len();
        let done = write!(self, "{its}");
        done.map_err(|_| NtStatus::STATUS_NO_MEMORY)?;
        Ok(from..self.0.len())
    }
    /// Only whole texts have gone in.
    fn at(&self, its: &Range<usize>) -> &str {
        let its = self.0.get(its.clone()).unwrap_or(&[]);
        core::str::from_utf8(its).unwrap_or("")
    }
}
impl Write for Texts {
    fn write_str(&mut self, its: &str) -> fmt::Result {
        self.0.try_reserve(its.len()).map_err(|_| fmt::Error)?;
        self.0.extend_from_slice(its.as_bytes());
        Ok(())
    }
}
/// Letters, one by one.
struct Said<I>(I);
impl<I: Iterator<Item = char> + Clone> fmt::Display for Said<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.clone().try_for_each(|its| f.write_char(its))
    }
}
