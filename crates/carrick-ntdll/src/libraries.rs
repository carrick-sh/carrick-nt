//! All libraries that a program has: those from the start, and those that it loads while it runs.
//!
//! **The first ones never change and never go.** The late ones are in a table. Only whoever has the turn changes that ([`Lock`]), and everybody else reads it and counts. The rules are in
//! `carrick_nt_user::late`, with a model of every order. Here are the files, the memory and the calls.
//!
//! **A record's memory is never used again.** So whoever has found one may keep it, without a lock and without a count. What the library itself has in memory goes with it. The unwinder reads
//! that as code that the program has written itself: a byte that nobody can read means that there is no function.
//!
//! **What a file names comes with it** (`coming`): all of its libraries are found, read and joined before anybody else can find one of them. Each counts at those that it needs, and lets them go
//! only once it has gone itself. So none of them goes before the one that needs it.
//!
//! **Order:** the turn, then [`READING`] or the lock of `lists`, then the heap, then our kernel. Nobody waits for the turn with anything else in hand.
//!
//! Who calls it: Node, for each addon (`uv_dlopen` in `deps/uv/src/win/dl.c`, Node v26.15.1).
use crate::{
    carrick_allocate, carrick_free, carrick_protect, carrick_tell_facts, free_image,
    heap::{carrick_heap_back, carrick_heap_take},
    lists::{self, First},
    own_data::{self, calls_in_a_frame, calls_or_breaks, tells_its_list, Turn, STAYED},
    take_image,
    threads::{images, our_parameters, programs_path, slots},
    told::Kernel,
    NtReadFile,
};
#[expect(clippy::disallowed_types, reason = "see `Names`")]
use alloc::vec::Vec;
use carrick_nt_abi::{
    FileFacts, FunctionTable, GuestVa, IoStatusBlock, LeftForLibraries, LoadedImage, NtHandle,
    NtStatus, Numbers, UnicodeString, WhoseImage, Win32Error,
};
use carrick_nt_user::{
    in_folder, is_a_set,
    late::{
        can_come, can_run,
        data::{Going, Number},
        down, fails, found, frees, listed, looks, may_read, next, next_at_the_end, next_to_begin,
        pin, seen, takes_over, up, Born, By, Count, Counted, For, Next, Reads, Stage, Table, Who,
        MOST,
    },
    means, socket_function, Called, Ends, Hears, Image, LateData, Library, LooksFor, Nowhere,
    Reason, Rva, SaidAs, Shared64, SmallLock, Whose, Word, BEHIND_THE_SETS, SYSTEM_FOLDER,
};
use carrick_pe_loader::{
    count_exports, file_name, library_heads, parse_named_libraries, ExportProvider, ImportError,
    ImportSymbolRef, Left, Limit, MappingPlan, NamedLibrary, PageProtection, PeError, PeHeaders,
    PeLoader, VirtualAddress, Wanted, MOST_HEADS,
};
use core::{
    alloc::{GlobalAlloc, Layout},
    cell::Cell,
    slice,
};

#[expect(
    clippy::disallowed_types,
    reason = "each list in there takes its memory where that can fail, and the load ends with error 8"
)]
mod coming;
#[expect(
    clippy::disallowed_types,
    reason = "each list in there takes its memory where that can fail, and the program ends with that error"
)]
mod missing;
mod program;
use coming::{brings, Coming, Looks, Those};
use missing::Missing;
pub(crate) use program::{goes_on, reads_itself};

/// The reader of files keeps its lists on the program's heap, for as long as a load takes.
struct Heap;
#[global_allocator]
static HEAP: Heap = Heap;
// SAFETY: the heap gives each block to one owner, and each lies at a multiple of 16.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, what: Layout) -> *mut u8 {
        const LIES_AT: usize = 16;
        if what.align() > LIES_AT {
            return core::ptr::null_mut();
        }
        carrick_heap_take(what.size() as u64, 0).as_u64() as *mut u8
    }
    unsafe fn dealloc(&self, at: *mut u8, _: Layout) {
        carrick_heap_back(GuestVa::new(at as u64));
    }
}

/// A library that has come while the program runs.
struct Record {
    image: LoadedImage,
    /// Its `DllMain`, or null.
    entry: GuestVa,
    /// The functions in its `.tls` list, or null.
    functions: GuestVa,
    /// Which word in each thread's list is its data's.
    data: Option<Number>,
    born: Born,
    /// What it has taken of the limits for all files.
    took: LeftForLibraries,
    /// Those that it can't run without, each once. None of them goes before this one has.
    needs: &'static [Its],
    count: Shared64,
    stage: Shared64,
}
#[derive(Clone, Copy)]
pub(crate) struct Its(&'static Record);
impl PartialEq for Its {
    fn eq(&self, other: &Its) -> bool {
        core::ptr::eq(self.0, other.0)
    }
}
/// As many as one program may have at all. The rule of who begins reads just as many, or this is no table.
static TABLE: [Shared64; MOST] = [const { Shared64::new(0) }; Limit::Libraries.most()];
/// Whoever reads in a library that has come late shares this one, or has the turn. Whoever takes one out of the table has it alone. No library's function runs meanwhile, and nobody waits for the turn with it.
static READING: SmallLock<Shared64> = SmallLock::new(Shared64::new(0));
/// 0, or 1 more than had come when the program's end began.
static END: Shared64 = Shared64::new(0);
/// How many have come. Only whoever has the turn changes it.
static COME: Shared64 = Shared64::new(0);
const STAGES: [Stage; 6] = [
    Stage::Bound,
    Stage::Beginning,
    Stage::Begun,
    Stage::SaidNo,
    Stage::Ending,
    Stage::Left,
];
/// The table, for the rules.
struct All;
impl Table for All {
    type Its = Its;
    fn all(&self) -> impl Iterator<Item = Its> {
        TABLE.iter().filter_map(|slot| {
            let at = slot.now() as *const Record;
            // SAFETY: what hangs here was whole before it was hung up, and a record's memory stays for as long as the program.
            unsafe { at.as_ref() }.map(Its)
        })
    }
    fn born(&self, its: Its) -> Born {
        its.0.born
    }
    fn stage(&self, its: Its) -> Stage {
        let nth = its.0.stage.now() as usize;
        *STAGES.get(nth).unwrap_or(&Stage::Left)
    }
    fn moves(&mut self, its: Its, to: Stage) {
        let nth = STAGES.iter().position(|stage| *stage == to);
        its.0.stage.is(nth.unwrap_or(STAGES.len()) as u64)
    }
    /// Those from the start never go, so nobody writes down that one needs them.
    fn needs(&self, its: Its, other: Its) -> bool {
        its.0.needs.contains(&other)
    }
    fn end(&self) -> Option<Born> {
        END.now().checked_sub(1).map(|come| Born(come as u32))
    }
    fn count(&self, its: Its) -> Count {
        Count::of(its.0.count.now())
    }
    fn swaps(&mut self, its: Its, from: Count, to: Count) -> bool {
        its.0.count.goes(from.word(), to.word()).is_ok()
    }
}

/// This thread has the turn, and may change the table.
#[must_use]
struct Lock(Turn);
/// How deep a library's own function may load others that load others. The number is ours (`docs/windows.md`).
const DEEPEST: u64 = 16;
impl Lock {
    fn takes() -> Lock {
        let turn = Turn::is_mine();
        // SAFETY: it's this thread's own word, and nobody else touches it. A new thread has 0 there.
        unsafe {
            let deep = &raw mut (*slots()).loads;
            if *deep == 0 {
                takes_over(&mut All)
            }
            *deep += 1
        }
        Lock(turn)
    }
    /// For the program's first thread, before anything else has run. Nobody can have left anything behind, and what waits there begins now.
    fn is_the_first() -> Lock {
        let turn = Turn::is_mine();
        // SAFETY: as above.
        unsafe { (*slots()).loads += 1 }
        Lock(turn)
    }
    /// Whatever is left to do is done, and then somebody else may have the turn.
    fn gives_on(self) {
        // SAFETY: as above.
        unsafe {
            settles();
            (*slots()).loads -= 1
        }
        self.0.gives_on()
    }
}
/// Whether this thread has the lock already.
fn who() -> Who {
    // SAFETY: it's this thread's own word, and nobody else touches it.
    if unsafe { (*slots()).loads } == 0 {
        Who::Anybody
    } else {
        Who::Owner
    }
}
/// Calls the functions in its `.tls` list and then `DllMain`, because of this library alone (`late_data.json`). No frame of the program's further up hears of an exception there.
unsafe fn tells(its: Its, why: Reason, whose: Whose) -> u64 {
    let Record { image, entry, .. } = its.0;
    tells_its_list(image.base, its.0.functions, why);
    if entry.is_null() {
        return 1;
    }
    calls_in_a_frame(image.base, why as u32, third(why, whose), *entry)
}
fn third(why: Reason, whose: Whose) -> GuestVa {
    GuestVa::new(carrick_nt_user::third(why, Hears::EntryPoint, whose))
}
/// Libraries that nobody wants any more hear so, and go.
unsafe fn settles() {
    while let Some(what) = next(&mut All) {
        let its = match what {
            Next::Ends(its) => {
                tells(its, Reason::ProcessEnds, Whose::ItsOwn);
                its
            }
            Next::Goes(its) => its,
        };
        for step in Going::steps() {
            match step {
                // Nobody still reads there after this.
                Going::LeavesTheTable => {
                    READING.takes_alone(&Kernel);
                    let at = core::ptr::from_ref(its.0) as u64;
                    for slot in TABLE.iter().filter(|slot| slot.now() == at) {
                        slot.is(0)
                    }
                    READING.gives_alone(&Kernel)
                }
                Going::NeedsNothing => coming::needs_nothing(its.0.needs),
                Going::DataGoes => its.0.data.into_iter().for_each(lists::file_goes),
                Going::MemoryGoes => {
                    let _ = free_image(its.0.image.base);
                }
            }
        }
    }
}

/// A thread begins or ends. This thread has the turn. A library that has come since hears of it only if it has begun.
///
/// An exception in a `DllMain` does here what it does in one of a library from the start.
pub(crate) unsafe fn tells_each(why: Reason) {
    let begins = why == Reason::ThreadBegins;
    let mut last: Option<Born> = None;
    // Each function can load and free others. So the next one is looked for anew.
    loop {
        let table = All;
        let waits = |its: &Its| {
            let is_next = last.is_none_or(|last| (its.0.born > last) == begins);
            table.stage(*its) == Stage::Begun && is_next && last != Some(its.0.born)
        };
        let all = table.all().filter(waits);
        let its = if begins {
            all.min_by_key(|its| its.0.born)
        } else {
            all.max_by_key(|its| its.0.born)
        };
        let Some(its) = its else { return };
        last = Some(its.0.born);
        let Record { image, entry, .. } = its.0;
        tells_its_list(image.base, its.0.functions, why);
        if !entry.is_null() {
            own_data::tells(image.base, why, Hears::EntryPoint, *entry);
        }
    }
}
/// The program ends. All other threads have gone.
///
/// It keeps the lock for good. A function that asks for a library, or puts one away, is inside of it. Otherwise whoever has heard of its end already would look like one that somebody has left behind.
///
/// If it ends because nobody is left, only `DllMain` hears, as for the libraries from the start.
pub(crate) unsafe fn tells_the_end(ends: Ends) {
    let _stays = Lock::takes();
    END.is(COME.now() + 1);
    let why = Reason::ProcessEnds;
    while let Some(its) = next_at_the_end(&mut All) {
        let Record { image, entry, .. } = its.0;
        if ends == Ends::IsAsked {
            tells_its_list(image.base, its.0.functions, why)
        }
        if !entry.is_null() {
            calls_or_breaks(
                image.base,
                why as u32,
                third(why, Whose::ThePrograms),
                *entry,
            );
        }
    }
}
/// Whether one is there that has come late.
pub(crate) fn has_some() -> bool {
    All.all().next().is_some()
}
/// What the unwinder needs to know of the one that has this address, if one has it.
pub(crate) fn functions_at(at: u64) -> Option<FunctionTable> {
    let its = All.all().find(|its| has(&its.0.image, at))?;
    /// "RUNTIME_FUNCTION": three words of 32 bits.
    const ENTRY: u32 = 12;
    let image = its.0.image;
    let list = image.base.checked_add(image.functions.0.into())?;
    let end = image.base.checked_add(image.len.into())?;
    Some(FunctionTable::new(
        list,
        image.functions_len / ENTRY,
        (image.base, end),
    ))
}
fn has(its: &LoadedImage, at: u64) -> bool {
    let into = at.checked_sub(its.base.as_u64());
    into.is_some_and(|into| into < its.len.into())
}

/// Those from the start. The program is the first one.
fn from_the_start() -> &'static [LoadedImage] {
    // SAFETY: nobody changes it.
    images(unsafe { &*our_parameters() })
}
/// The path of its file. Only the program's own record has none, because each launch can say another one.
fn path(its: &LoadedImage) -> &'static [u16] {
    let its = if its.path.buffer.is_null() {
        programs_path()
    } else {
        &its.path
    };
    if its.buffer.is_null() {
        return &[];
    }
    // SAFETY: whoever has written the record has written this too, and both stay.
    #[expect(clippy::disallowed_methods, reason = "it is an address and a length")]
    unsafe {
        slice::from_raw_parts(
            its.buffer.as_u64() as *const u16,
            usize::from(its.length) / size_of::<u16>(),
        )
    }
}
/// What it offers to others.
fn offers(its: &LoadedImage) -> Library<'static> {
    // SAFETY: one from the start stays, and whoever asks a late one has counted or has the turn.
    #[expect(
        clippy::disallowed_methods,
        reason = "an image is an address and a length"
    )]
    let bytes = unsafe { slice::from_raw_parts(its.base.as_u64() as *const u8, its.len as usize) };
    let bytes = Image::in_memory(bytes);
    Library::new(bytes, its.exports, its.exports_len, its.numbers)
}
fn first_with_name(name: &[u16]) -> Option<&'static LoadedImage> {
    let mut behind = [0; BEHIND_THE_SETS.len()];
    let mut kernel32 = [0; 12];
    writes(&mut behind, BEHIND_THE_SETS);
    writes(&mut kernel32, "kernel32.dll");
    let wanted = if is_a_set(name) { &behind } else { name };
    let its = from_the_start()
        .iter()
        .find(|its| means(wanted, path(its)))?;
    // `kernel32.dll` isn't in that folder, says the Windows of our recordings, and nobody has asked where it is (`more_answers.json`).
    let is_elsewhere = in_folder(name, SYSTEM_FOLDER).is_some() && means(&kernel32, path(its));
    (!is_elsewhere).then_some(its)
}
fn writes(to: &mut [u16], text: &str) {
    for (to, byte) in to.iter_mut().zip(text.bytes()) {
        *to = byte.into()
    }
}
/// The late one with this name, if somebody still wants it and nobody has said no. Any other one is only found by its address.
fn late_with_name(name: &[u16]) -> Option<Its> {
    found(&All, |its| is_named(name, its))
}
fn is_named(name: &[u16], its: Its) -> bool {
    means(name, path(&its.0.image)) && can_run(&All, its)
}

/// What somebody wants that asks for a library that is there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    Looks,
    Counts,
    Pins,
}
impl How {
    /// Our `kernel32` says no other number.
    fn of(word: u32) -> How {
        match word {
            0 => How::Looks,
            1 => How::Counts,
            _ => How::Pins,
        }
    }
    /// Whoever counts never finds one that is going.
    fn finds(self, is: impl Fn(Its) -> bool) -> Option<Its> {
        match self {
            How::Looks => seen(&All, is),
            How::Counts | How::Pins => found(&All, is),
        }
    }
    fn counts(self, its: Its, by: By, who: Who) -> Counted {
        match self {
            How::Looks => looks(&All, its, by, who),
            How::Counts => up(&mut All, its, For::TheProgram, who),
            How::Pins => pin(&mut All, its, who),
        }
    }
}
/// Null if it isn't there. Whoever wants to count one whose `DllMain` is running waits until that is over.
fn finds(is: impl Fn(Its) -> bool, by: By, how: How) -> GuestVa {
    let find = || how.finds(&is);
    match find().map(|its| (its, how.counts(its, by, Who::Anybody))) {
        Some((its, Counted::Yes)) => its.0.image.base,
        None => GuestVa::NULL,
        Some((_, Counted::Gone | Counted::Full | Counted::TakeTheLock)) => {
            let lock = Lock::takes();
            let its = find().filter(|its| how.counts(*its, by, Who::Owner) == Counted::Yes);
            lock.gives_on();
            its.map_or(GuestVa::NULL, |its| its.0.image.base)
        }
    }
}
/// `GetModuleHandleW` and the others: a name or a path, and what the program wants ([`How`]).
#[no_mangle]
unsafe extern "system" fn carrick_find_library(name: *const u16, units: u64, how: u32) -> GuestVa {
    let name = text(name, units);
    match first_with_name(name) {
        Some(its) => its.base,
        None => finds(|its| is_named(name, its), By::Name, How::of(how)),
    }
}
#[expect(
    clippy::disallowed_methods,
    reason = "our `kernel32` has counted its letters"
)]
unsafe fn text<'a>(name: *const u16, units: u64) -> &'a [u16] {
    slice::from_raw_parts(name, units as usize)
}
/// The same for an address in the library.
#[no_mangle]
extern "system" fn carrick_library_with(at: GuestVa, how: u32) -> GuestVa {
    let is = |its: &LoadedImage| has(its, at.as_u64());
    match from_the_start().iter().find(|its| is(its)) {
        Some(its) => its.base,
        None => finds(|its| is(&its.0.image), By::Address, How::of(how)),
    }
}
/// `GetModuleFileNameW`: the path of the library that begins there, or of the program. 0 if none does. One that is going still has its path (`late_goes.json`).
///
/// **The path stays when its library goes,** because a record's memory is never used again. So nobody counts here.
#[no_mangle]
unsafe extern "system" fn carrick_tell_library(at: GuestVa, to: *mut UnicodeString) -> u32 {
    let begins = |its: &LoadedImage| its.base == at;
    let late = || seen(&All, |its| begins(&its.0.image)).map(|its| &its.0.image);
    let its = from_the_start().iter().find(|its| begins(its));
    let Some(its) = its.or_else(late) else {
        return 0;
    };
    let path = path(its);
    let len = size_of_val(path) as u16;
    // SAFETY: our `kernel32` has it on its stack.
    to.write(UnicodeString::new(
        len,
        len,
        GuestVa::new(path.as_ptr() as u64),
    ));
    1
}
/// `K32EnumProcessModules` for this program: where each library begins, the program first, then those from the start, and then the others in the order in which they came. It gives back how many
/// there are, and writes no more than there is room for.
///
/// **Nothing is locked while it writes,** because the place is the program's, and could be none. A library that comes or goes meanwhile may be in the list or not, as on Windows.
#[no_mangle]
unsafe extern "system" fn carrick_list_libraries(to: *mut GuestVa, room: u64) -> u64 {
    let mut last = None;
    let late = core::iter::from_fn(|| {
        let its = listed(&All, last)?.0;
        last = Some(its.born);
        Some(its.image.base)
    });
    let mut count = 0;
    for base in from_the_start().iter().map(|its| its.base).chain(late) {
        if count < room {
            gives(to.add(count as usize), base)
        }
        count += 1
    }
    count
}
/// If nobody can write there, that's an exception of the program's.
#[expect(clippy::disallowed_methods, reason = "a program's address may be odd")]
unsafe fn gives(to: *mut GuestVa, its: GuestVa) {
    to.write_unaligned(its)
}
/// `FreeLibrary`. 0 if no library begins there.
#[no_mangle]
extern "system" fn carrick_free_library(at: GuestVa) -> u32 {
    if from_the_start().iter().any(|its| its.base == at) {
        return 1;
    }
    // One that is going is found too, and stays as it is.
    let find = || seen(&All, |its| its.0.image.base == at);
    let Some(its) = find() else { return 0 };
    if let Counted::Yes = frees(&mut All, its, Who::Anybody) {
        return 1;
    }
    let lock = Lock::takes();
    let is_there = find().map(|its| frees(&mut All, its, Who::Owner));
    lock.gives_on();
    (is_there == Some(Counted::Yes)).into()
}
/// `GetProcAddress`: a name and its length, or a number and 0. Null is the program's own file.
#[no_mangle]
unsafe extern "system" fn carrick_find_function(
    module: GuestVa,
    name: *const u8,
    len: u64,
    to: *mut GuestVa,
) -> Win32Error {
    let wanted = match u16::try_from(name as u64) {
        Ok(number) => Called::Number(number),
        Err(_) =>
        {
            #[expect(
                clippy::disallowed_methods,
                reason = "our `kernel32` has counted its letters"
            )]
            Called::Name(slice::from_raw_parts(name, len as usize))
        }
    };
    match function(module, wanted) {
        Ok(at) => {
            to.write(at);
            Win32Error::NONE
        }
        Err(why) => why,
    }
}
/// Whoever wants one of a late library that is just beginning waits until it has begun. For any other one nobody waits (`late_ends.json`). One that is going gives its functions only to the
/// thread in which it hears so (`late_goes.json`).
fn function(module: GuestVa, wanted: Called<'_>) -> Result<GuestVa, Win32Error> {
    let mut all = from_the_start().iter();
    let its = if module.is_null() {
        all.next()
    } else {
        all.find(|its| its.base == module)
    };
    let none = Err(Win32Error::MOD_NOT_FOUND);
    let without_a_lock = its.map_or(none, |its| looks_in(its, wanted, Which::FromTheStart));
    if without_a_lock != none || !has_some() {
        return without_a_lock;
    }
    let late = || seen(&All, |its| its.0.image.base == module);
    if its.is_none() && late().is_some_and(|its| may_read(&All, its, who()) == Reads::Never) {
        return Err(Win32Error::INVALID_PARAMETER);
    }
    let looks = |which: Which<'_>| {
        let late = || which.takes(late()?);
        let its = its.or_else(late).ok_or(Win32Error::MOD_NOT_FOUND)?;
        looks_in(its, wanted, which)
    };
    let has_met_another = Cell::new(false);
    READING.takes_shared(&Kernel);
    let found = looks(Which::Open(&has_met_another));
    READING.gives_shared(&Kernel);
    if !has_met_another.get() {
        return found;
    }
    let lock = Lock::takes();
    let found = looks(Which::All);
    lock.gives_on();
    found
}
/// In which libraries somebody may read, and to which another one may send it on.
#[derive(Clone, Copy)]
enum Which<'a> {
    /// Nobody else can find these yet, and whoever loads them has the turn. Those that were there before count first, as for any name.
    Comes(&'a [Coming]),
    FromTheStart,
    /// This thread shares [`READING`]. Whether it has met a late one that isn't open now.
    Open(&'a Cell<bool>),
    /// This thread has the turn, so none of them goes meanwhile.
    All,
}
impl<'a> Which<'a> {
    fn comes(self, name: &[u16]) -> Option<&'a LoadedImage> {
        let Which::Comes(all) = self else { return None };
        Coming::named(all, name).map(|its| &its.image)
    }
    fn takes(self, its: Its) -> Option<&'static LoadedImage> {
        let may = match self {
            Which::FromTheStart => false,
            Which::Open(has_met_another) => {
                let may = may_read(&All, its, Who::Anybody) == Reads::Now;
                has_met_another.set(has_met_another.get() || !may);
                may
            }
            Which::All | Which::Comes(_) => true,
        };
        may.then_some(&its.0.image)
    }
}
fn looks_in<'a>(
    its: &'a LoadedImage,
    wanted: Called<'a>,
    which: Which<'a>,
) -> Result<GuestVa, Win32Error> {
    looks_everywhere(its, wanted, which).map_err(|no| no.why)
}
/// The same, and if it's nowhere, who was asked last.
fn looks_everywhere<'a>(
    its: &'a LoadedImage,
    wanted: Called<'a>,
    which: Which<'a>,
) -> Result<GuestVa, Nowhere<'a>> {
    let other = |name: &[u8]| {
        let its = named(core::str::from_utf8(name).ok()?, which)?;
        Some((its, offers(its)))
    };
    let (its, Rva(at)) = offers(its).looks(its, wanted, other)?;
    let place = its.base.checked_add(at.into());
    place.ok_or(Nowhere {
        why: Win32Error::PROC_NOT_FOUND,
        sent_to: None,
    })
}
/// The library that a file means with this name.
fn named<'a>(name: &str, which: Which<'a>) -> Option<&'a LoadedImage> {
    let name = WideName::of(name)?;
    let to = name.units();
    let late = || which.takes(late_with_name(to)?);
    first_with_name(to)
        .or_else(late)
        .or_else(|| which.comes(to))
}
/// The name of a library's file, as another file means it.
struct WideName([u16; WideName::ROOM], usize);
impl WideName {
    /// A longer name is no library's: the longest path has 260 letters.
    const ROOM: usize = 260;
    /// `None` also for a name with other letters than those of ASCII. In which code page a linker writes one nobody has asked.
    fn of(name: &str) -> Option<WideName> {
        let name = file_name(name);
        let mut wide = WideName([0; WideName::ROOM], name.len());
        if !name.is_ascii() {
            return None;
        }
        writes(wide.0.get_mut(..name.len())?, &name);
        Some(wide)
    }
    fn units(&self) -> &[u16] {
        self.0.get(..self.1).unwrap_or(&[])
    }
}

/// Finds for a file what its list of imports names. The numbers that Windows has for sockets are known.
struct Finds<'a> {
    which: Which<'a>,
    /// `None`: nobody starts without one of them.
    missing: Option<&'a Missing>,
}
impl ExportProvider for Finds<'_> {
    fn resolve(
        &self,
        dll: &str,
        symbol: ImportSymbolRef<'_>,
    ) -> Result<VirtualAddress, ImportError> {
        let its = named(dll, self.which);
        let is_for_sockets = || {
            let mut wide = [0; 10];
            writes(&mut wide, "ws2_32.dll");
            its.is_some_and(|its| its.numbers == Numbers::OURS && means(&wide, path(its)))
        };
        let wanted = match symbol {
            ImportSymbolRef::Named(name) => Called::Name(name.as_bytes()),
            ImportSymbolRef::Ordinal(number) => {
                let known = socket_function(number).filter(|_| is_for_sockets());
                known.map_or(Called::Number(number), |name| Called::Name(name.as_bytes()))
            }
        };
        // Nobody starts without it. Only the number of the error goes on to the program.
        let stops = ImportError::OrdinalNotFound {
            dll: Default::default(),
            ordinal: 0,
        };
        let sent_to = match its.map(|its| looks_everywhere(its, wanted, self.which)) {
            Some(Ok(at)) => return Ok(VirtualAddress::new(at.as_u64())),
            Some(Err(no)) => no.sent_to,
            None => None,
        };
        let Some(missing) = self.missing else {
            return Err(stops);
        };
        // What goes wrong there is always the memory for one more.
        let no_room = |_| ImportError::TooManyImports {
            limit: Limit::Imports.most(),
        };
        // Ours have other numbers than Windows' own. So nobody would know which function that is, and the program doesn't start.
        let is_a_number_of_ours = |its: Option<&LoadedImage>, wanted| {
            let is_ours = its.is_some_and(|its| its.numbers == Numbers::OURS);
            is_ours && matches!(wanted, Called::Number(_))
        };
        let Some((library, last)) = sent_to else {
            if is_a_number_of_ours(its, wanted) {
                return Err(stops);
            }
            return missing.page(dll, symbol).map_err(no_room);
        };
        // That library has sent it on, so the last one lacks it. The host says the same (`OrMissing`).
        let Ok(library) = core::str::from_utf8(library) else {
            return Err(stops);
        };
        let its = named(library, self.which);
        let library = file_name(library);
        // No file names that library, so nobody has looked for it.
        let is_unknown = its.is_none() && !missing.has_library(&library);
        let last_symbol = match last {
            Called::Name(name) => core::str::from_utf8(name).ok().map(ImportSymbolRef::Named),
            Called::Number(number) => Some(ImportSymbolRef::Ordinal(number)),
        };
        match last_symbol {
            Some(last_symbol) if !is_unknown && !is_a_number_of_ours(its, last) => {
                missing.page(&library, last_symbol).map_err(no_room)
            }
            _ => Err(stops),
        }
    }
}

/// `LoadLibraryExW` of a library that is there. 0 if none has this name, and otherwise `why` says what has come of it.
///
/// **It may not have begun yet.** Then another library's function is running, and asks for one that came with it. So whatever the wanted one waits for begins now, as in any other load
/// (`late_orders.json`).
#[no_mangle]
unsafe extern "system" fn carrick_load_once_more(
    name: *const u16,
    units: u64,
    to: *mut GuestVa,
    why: *mut Win32Error,
) -> u32 {
    let name = text(name, units);
    why.write(Win32Error::NONE);
    if let Some(its) = first_with_name(name) {
        to.write(its.base);
        return 1;
    }
    let counts = |who| {
        let its = late_with_name(name)?;
        (up(&mut All, its, For::TheProgram, who) == Counted::Yes).then_some(its)
    };
    if let Some(its) = counts(Who::Anybody) {
        to.write(its.0.image.base);
        return 1;
    }
    if late_with_name(name).is_none() {
        return 0;
    }
    if (*slots()).loads >= DEEPEST {
        why.write(Win32Error::NOT_ENOUGH_MEMORY);
        return 1;
    }
    let lock = Lock::takes();
    let its = counts(Who::Owner).map(|its| begins(its));
    lock.gives_on();
    match its {
        // It has gone while this thread waited.
        None => return 0,
        Some(Ok(its)) => to.write(its.0.image.base),
        Some(Err(no)) => why.write(no),
    }
    1
}
/// `LoadLibraryExW` of a file that our `kernel32` has opened, with its whole path. Each load counts. `flags` say in which folders its own libraries are looked for, and `listed` is the program's `PATH`.
#[no_mangle]
unsafe extern "system" fn carrick_load_library(
    file: NtHandle,
    path: *const u16,
    units: u64,
    flags: u32,
    says_where: u32,
    listed: *const u16,
    listed_units: u64,
    to: *mut GuestVa,
) -> Win32Error {
    let path = text(path, units);
    let looks = Looks {
        folders: LooksFor::of(
            flags,
            if says_where == 0 {
                SaidAs::Name
            } else {
                SaidAs::Path
            },
        ),
        loaded: path,
        listed: text(listed, listed_units),
    };
    match load(file, path, &looks) {
        Ok(at) => {
            to.write(at);
            Win32Error::NONE
        }
        Err(why) => why,
    }
}
unsafe fn load(file: NtHandle, path: &[u16], looks: &Looks<'_>) -> Result<GuestVa, Win32Error> {
    if (*slots()).loads >= DEEPEST {
        return Err(Win32Error::NOT_ENOUGH_MEMORY);
    }
    let lock = Lock::takes();
    // Somebody may have brought it while this thread waited.
    let its = late_with_name(path)
        .filter(|its| up(&mut All, *its, For::TheProgram, Who::Owner) == Counted::Yes);
    let its = match its {
        Some(its) => Ok(its),
        None => brings(file, path, looks).map_err(error),
    };
    let its = its.and_then(|its| begins(its));
    lock.gives_on();
    its.map(|its| its.0.image.base)
}
/// It's in the table, and hears that it begins, unless its function is running already: then somebody loads it inside. If one that it needs says no, the program gets nothing.
unsafe fn begins(its: Its) -> Result<Its, Win32Error> {
    let mut wanted = Some(its);
    loop {
        if let Some(its) = wanted.filter(|its| !can_come(&All, *its)) {
            fails(&mut All, its);
            settles();
            wanted = None
        }
        let Some(one) = next_to_begin(&mut All, wanted) else {
            break;
        };
        let is_yes = says_yes(tells(one, Reason::ProcessBegins, Whose::ItsOwn));
        All.moves(one, if is_yes { Stage::Begun } else { Stage::SaidNo })
    }
    wanted.ok_or(Win32Error::DLL_INIT_FAILED)
}
fn says_yes(says: u64) -> bool {
    says != 0 && says != STAYED
}
/// The program begins, and those that its file needs begin before it does. They have been there since its file was read (`program`), and this thread has the turn. If one says no, there is no
/// program (`entry_points.json`).
pub(crate) unsafe fn begin_with_the_program() -> Result<(), NtStatus> {
    let lock = Lock::is_the_first();
    while let Some(one) = next_to_begin(&mut All, None) {
        if !says_yes(tells(one, Reason::ProcessBegins, Whose::ThePrograms)) {
            return Err(NtStatus::STATUS_DLL_INIT_FAILED);
        }
        All.moves(one, Stage::Begun)
    }
    lock.gives_on();
    Ok(())
}
/// What `LoadLibraryExW` and `CreateProcessW` say of something that would be a program's end.
fn error(why: NtStatus) -> Win32Error {
    match why {
        NtStatus::STATUS_INVALID_FILE_FOR_SECTION | NtStatus::STATUS_INVALID_IMAGE_NOT_MZ => {
            Win32Error::BAD_EXE_FORMAT
        }
        why => Win32Error::of(why).unwrap_or(Win32Error::BAD_EXE_FORMAT),
    }
}
/// What the files that are there leave of the limits.
fn left() -> Result<Left, NtStatus> {
    // SAFETY: nobody changes it.
    let mut left = Left::of(unsafe { (*our_parameters()).left });
    for its in All.all() {
        takes(&mut left, its.0.took)?
    }
    Ok(left)
}
/// Whoever has too many files hears that there is no room.
fn takes(left: &mut Left, its: LeftForLibraries) -> Result<(), NtStatus> {
    let LeftForLibraries {
        libraries,
        bytes,
        imports,
        exports,
    } = its;
    for (of, count) in [
        (Limit::Libraries, libraries),
        (Limit::Bytes, bytes),
        (Limit::Imports, imports),
        (Limit::Exports, exports),
    ] {
        let taken = left.takes(of, count as usize);
        taken.map_err(|_| NtStatus::STATUS_NO_MEMORY)?
    }
    Ok(())
}
/// Pages of our own. They go with this, unless somebody keeps them.
struct Room {
    at: GuestVa,
    len: usize,
    of: Of,
}
/// What the pages are for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Of {
    /// They are the program's, like any others.
    Anything,
    /// A library lies there. The program can neither give them back nor take more there.
    Library,
}
impl Room {
    fn new(len: usize, of: Of) -> Result<Room, NtStatus> {
        const COMMIT_AND_RESERVE: u32 = 0x3000;
        const READ_AND_WRITE: u32 = 4;
        let (mut at, none, bytes) = (GuestVa::NULL, GuestVa::NULL, len as u64);
        let taken = match of {
            // SAFETY: it's a new region.
            Of::Anything => match unsafe {
                carrick_allocate(none, bytes, COMMIT_AND_RESERVE, READ_AND_WRITE, &mut at)
            } {
                NtStatus::STATUS_SUCCESS => Ok(at),
                why => Err(why),
            },
            Of::Library => take_image(bytes, GuestVa::NULL, WhoseImage::ALibrarys),
        };
        let at = taken.map_err(|_| NtStatus::STATUS_NO_MEMORY)?;
        Ok(Room { at, len, of })
    }
    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: only this knows of the pages, and they are zeros or what somebody has written here.
        #[expect(clippy::disallowed_methods, reason = "it is an address and a length")]
        unsafe {
            slice::from_raw_parts_mut(self.at.as_u64() as *mut u8, self.len)
        }
    }
    /// The same for whoever only looks.
    fn whole(&self) -> &[u8] {
        // SAFETY: as above, and nobody writes there as long as somebody has this.
        #[expect(clippy::disallowed_methods, reason = "it is an address and a length")]
        unsafe {
            slice::from_raw_parts(self.at.as_u64() as *const u8, self.len)
        }
    }
    fn stays(self) {
        core::mem::forget(self)
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        const RELEASE: u32 = 0x8000;
        // SAFETY: nobody else has it.
        let _ = unsafe {
            match self.of {
                Of::Anything => carrick_free(self.at, 0, RELEASE),
                Of::Library => free_image(self.at),
            }
        };
    }
}
/// A file is never empty.
/// Bare: a count of bytes.
unsafe fn len_of(file: NtHandle) -> Result<usize, NtStatus> {
    let mut facts = FileFacts::default();
    let status = carrick_tell_facts(file, GuestVa::new(&raw mut facts as u64));
    done(status)?;
    match facts.len {
        0 => Err(NtStatus::STATUS_INVALID_FILE_FOR_SECTION),
        len => Ok(len as usize),
    }
}
/// Fills this with the file's bytes from `from` on. Each read says its place, so it doesn't matter who else moves in the file.
unsafe fn reads(file: NtHandle, from: u32, to: &mut [u8]) -> Result<(), NtStatus> {
    let mut has = 0;
    while has < to.len() {
        const AT_ONCE: usize = 1 << 20;
        let rest = to.get_mut(has..).unwrap_or_default();
        let len = rest.len().min(AT_ONCE) as u32;
        let mut block = IoStatusBlock::default();
        let none = GuestVa::NULL;
        let place = u64::from(from) + has as u64;
        let place = GuestVa::new(&raw const place as u64);
        let status = NtReadFile(
            file,
            NtHandle::NULL,
            none,
            none,
            &mut block,
            rest.as_mut_ptr(),
            len,
            place,
            core::ptr::null(),
        );
        done(status)?;
        if block.information == 0 {
            // The file has become shorter meanwhile.
            return Err(NtStatus::STATUS_INVALID_IMAGE_FORMAT);
        }
        has += block.information as usize
    }
    Ok(())
}
/// Reads a library straight into its place, each section where its heads say. Nobody has changed anything in it yet.
///
/// The heads are read once, and only that copy counts. The rest is checked as it lies there: nobody outside of the program can change that.
unsafe fn lies(
    file: NtHandle,
    file_len: usize,
    left: &Left,
) -> Result<(PeHeaders, Room), NtStatus> {
    let counts = |bytes: usize| {
        let its = LeftForLibraries {
            libraries: 1,
            bytes: bytes as u64,
            ..LeftForLibraries::default()
        };
        takes(&mut left.clone(), its)
    };
    // Before anything is read, and before it gets its memory.
    counts(file_len)?;
    let mut first = Room::new(file_len.min(MOST_HEADS), Of::Anything)?;
    reads(file, 0, first.bytes())?;
    // A text that is shorter than the heads says this too (`entry_points.json`, "a text").
    let has_no_mark = !first.bytes().starts_with(b"MZ");
    let heads = library_heads(first.bytes(), file_len).map_err(|why| match why {
        _ if has_no_mark => NtStatus::STATUS_INVALID_IMAGE_NOT_MZ,
        why => bad(why),
    })?;
    let len = heads.optional.size_of_image as usize;
    counts(len)?;
    let lies = Room::new(len, Of::Library)?;
    fills(file, heads, first, lies)
}
/// `lies` is as long as these heads say.
unsafe fn fills(
    file: NtHandle,
    heads: PeHeaders,
    mut first: Room,
    mut lies: Room,
) -> Result<(PeHeaders, Room), NtStatus> {
    let whole = lies.bytes();
    let first = first.bytes();
    let of_heads = first.len().min(heads.optional.size_of_headers as usize);
    let (Some(from), Some(to)) = (first.get(..of_heads), whole.get_mut(..of_heads)) else {
        return Err(NtStatus::STATUS_INVALID_IMAGE_FORMAT);
    };
    to.copy_from_slice(from);
    for section in &heads.sections {
        let at = section.virtual_address.0 as usize;
        let len = section.bytes_in_memory(heads.optional.section_alignment) as usize;
        let to = whole.get_mut(at..).and_then(|rest| rest.get_mut(..len));
        let to = to.ok_or(NtStatus::STATUS_INVALID_IMAGE_FORMAT)?;
        reads(file, section.pointer_to_raw_data, to)?
    }
    Ok((heads.in_place(), lies))
}
/// Bare: what our kernel takes for `VirtualProtect`.
fn protection(of: PageProtection) -> u32 {
    match of {
        PageProtection::NoAccess => 1,
        PageProtection::ReadOnly => 2,
        PageProtection::ReadWrite => 4,
        PageProtection::ReadExecute => 0x20,
        PageProtection::ExecuteReadWrite => 0x40,
    }
}
fn bad(_: impl Sized) -> NtStatus {
    NtStatus::STATUS_INVALID_IMAGE_FORMAT
}
/// What a file names.
#[expect(
    clippy::disallowed_types,
    reason = "the reader of files makes it so, for the host and for us. Our lists of these take memory only in `coming::puts`, and that can fail"
)]
type Names = Vec<NamedLibrary>;
/// Counts what a file takes of the limits, and says which libraries it names.
fn counts(
    heads: &PeHeaders,
    lies: &Room,
    file_len: usize,
    left: &mut Left,
    wanted: Wanted,
) -> Result<(Names, LeftForLibraries), NtStatus> {
    // What the limits count and what the program gets are read from the same bytes: nothing in them changes before all of it is done.
    let whole = lies.whole();
    let (names, imports) = parse_named_libraries(heads, whole).map_err(bad)?;
    // Nobody looks for functions in the program's own file.
    let (libraries, exports) = match wanted {
        Wanted::Library => (1, count_exports(heads, whole).map_err(bad)?),
        Wanted::Program => (0, 0),
    };
    let took = LeftForLibraries {
        libraries,
        bytes: lies.len.max(file_len) as u64,
        imports: imports as u64,
        exports: exports as u64,
    };
    takes(left, took)?;
    Ok((names, took))
}
/// Each part gets its own rights, as its file says.
fn protects(plan: &MappingPlan<'_>) -> Result<(), NtStatus> {
    for region in &plan.regions {
        let (at, len) = (region.virtual_range.start, region.virtual_range.len());
        let at = GuestVa::new(at.as_u64());
        if len != 0 {
            becomes(at, len, protection(region.protection))?
        }
    }
    Ok(())
}
/// Bare: a count of bytes, and what our kernel takes for `VirtualProtect`.
fn becomes(at: GuestVa, len: u64, its: u32) -> Result<(), NtStatus> {
    let mut was = 0u32;
    let was = GuestVa::new(&raw mut was as u64);
    // SAFETY: whoever calls this knows whose memory it is.
    let status = unsafe { carrick_protect(at, len, its, was) };
    done(status).map_err(|_| NtStatus::STATUS_NO_MEMORY)
}
/// What others need to know of it, without its path.
fn image(heads: &PeHeaders, lies: &Room) -> LoadedImage {
    let directory = |nth| {
        let its = heads.data_directory(nth);
        its.map_or((Rva(0), 0), |its| (its.virtual_address, its.size))
    };
    // "Export Table" and "Exception Table" in "Optional header data directories".
    let ((exports, exports_len), (functions, functions_len)) = (directory(0), directory(3));
    LoadedImage {
        base: lies.at,
        len: lies.len as u32,
        functions,
        functions_len,
        exports,
        exports_len,
        numbers: Numbers::OF_ITS_FILE,
        path: UnicodeString::empty(),
    }
}
/// A number that all threads have data for. It goes back with this, unless somebody keeps it.
struct Numbered(Number);
impl Drop for Numbered {
    fn drop(&mut self) {
        lists::file_goes(self.0)
    }
}
/// If its file says that each thread has data of its own, all of them get it now, and the file hears its number.
fn has_data(plan: &MappingPlan<'_>, lies: &mut Room) -> Result<Option<Numbered>, NtStatus> {
    let Some(tls) = &plan.tls else {
        return Ok(None);
    };
    let first = plan.first_bytes(tls).map_err(bad)?;
    let len = first.len().checked_add(tls.size_of_zero_fill.into());
    let data = len.and_then(|len| LateData::new(len, tls.characteristics));
    // Before anybody has data: this can be wrong too.
    plan.numbers_its_data(0, lies.bytes()).map_err(bad)?;
    let first = First {
        at: GuestVa::new(first.start.as_u64()),
        copied: first.len(),
        data: data.ok_or(NtStatus::STATUS_NO_MEMORY)?,
    };
    let number = lists::file_comes(first).ok_or(NtStatus::STATUS_NO_MEMORY)?;
    let its = Numbered(number);
    // It has room for 257 at most.
    let number = u32::try_from(number.place()).map_err(bad)?;
    plan.numbers_its_data(number, lies.bytes()).map_err(bad)?;
    Ok(Some(its))
}
/// Bare: all of the file, as it lies in memory.
fn plan<'f>(
    heads: &PeHeaders,
    whole: &'f [u8],
    at: GuestVa,
    finds: Finds<'_>,
) -> Result<MappingPlan<'f>, NtStatus> {
    let loader = PeLoader::new(finds).with_base(VirtualAddress::new(at.as_u64()));
    loader.plans(heads, whole).map_err(|why| match why {
        PeError::Import(ImportError::OrdinalNotFound { .. }) => {
            NtStatus::STATUS_ENTRYPOINT_NOT_FOUND
        }
        // All of them have been counted before. So this is [`Finds`], without memory for one that nobody has.
        PeError::Import(ImportError::TooManyImports { .. }) => NtStatus::STATUS_NO_MEMORY,
        why => bad(why),
    })
}
/// Yes, or why not.
fn done(status: NtStatus) -> Result<(), NtStatus> {
    Win32Error::of(status).map_or(Ok(()), |_| Err(status))
}
