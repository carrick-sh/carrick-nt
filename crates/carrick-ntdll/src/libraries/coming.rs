//! A library that is just coming, and all that it needs. Each of them is found, read and joined before anybody else can find one of them. If anything is missing or wrong, nothing is left of any.
//!
//! **A library begins after those that it names** (`late_libraries.json`): the order is the one of [`start_order`], as for those that a program has from the start. They are born in that order, so the
//! rules in `carrick_nt_user::late` begin and end them as Windows does.
//!
//! **Two that name each other** can't both wait for the other one. The one that was reached first comes last, as from the start, and the other one doesn't count as needing it. It does need it all the
//! same, so the first one is pinned: nobody frees it before the program ends. Nobody has asked Windows what happens there.
use super::*;
use crate::{
    carrick_close,
    files::{carrick_open_file, carrick_tell_folder},
};
use carrick_nt_abi::{FileRights, FileShares, OpenOptions};
use carrick_nt_user::{FileAsked, LibraryIn, Spot, WholePath, LIBRARIES_LIE_IN, LONGEST_PATH};
use carrick_pe_loader::start_order;

const BACKSLASH: u16 = b'\\' as u16;

/// Where somebody looks for what a file names.
pub(super) struct Looks<'a> {
    pub(super) folders: LooksFor,
    /// The whole path of the file that somebody loads.
    pub(super) loaded: &'a [u16],
    /// The program's `PATH`.
    pub(super) listed: &'a [u16],
}
/// One that is found, and whom it names.
#[derive(Clone, Copy, PartialEq)]
enum Needs {
    /// It was there before.
    Late(Its),
    /// It comes too: its place in the list.
    Comes(usize),
}
/// A library that lies in memory, and nobody else knows of it.
pub(super) struct Coming {
    /// It goes back before the memory does. Until the number is free, others copy the first bytes from there.
    data: Option<Numbered>,
    functions: GuestVa,
    plan: Option<MappingPlan<'static>>,
    heads: PeHeaders,
    /// With its path.
    pub(super) image: LoadedImage,
    path: Block,
    lies: Room,
    took: LeftForLibraries,
    names: Vec<NamedLibrary>,
    needs: Vec<Needs>,
}
impl Coming {
    /// The one with this name or path.
    pub(super) fn named<'a>(all: &'a [Coming], name: &[u16]) -> Option<&'a Coming> {
        all.iter().find(|its| means(name, path(&its.image)))
    }
    /// Reads the file and counts it. Nothing in its memory has changed yet.
    #[inline(never)]
    unsafe fn reads(file: NtHandle, path: &[u16], left: &mut Left) -> Result<Coming, NtStatus> {
        let file_len = len_of(file)?;
        let (heads, lies) = lies(file, file_len, left)?;
        let (names, took) = counts(&heads, &lies, file_len, left, Wanted::Library)?;
        let (path, its) = keeps(path)?;
        Ok(Coming {
            data: None,
            functions: GuestVa::NULL,
            plan: None,
            image: LoadedImage {
                path: its,
                ..image(&heads, &lies)
            },
            heads,
            path,
            lies,
            took,
            names,
            needs: Vec::new(),
        })
    }
}
/// A block of the heap. It goes back with this, unless somebody keeps it.
struct Block(GuestVa);
impl Block {
    /// Bare: a count of bytes.
    fn takes(len: u64) -> Result<Block, NtStatus> {
        let at = carrick_heap_take(len, 0);
        if at.is_null() {
            return Err(NtStatus::STATUS_NO_MEMORY);
        }
        Ok(Block(at))
    }
    fn stays(self) {
        core::mem::forget(self)
    }
}
impl Drop for Block {
    fn drop(&mut self) {
        carrick_heap_back(self.0);
    }
}
/// Puts one more into a list, if there is memory for that.
pub(super) fn puts<T>(to: &mut Vec<T>, its: T) -> Result<(), NtStatus> {
    let has_room = to.try_reserve(1);
    has_room.map_err(|_| NtStatus::STATUS_NO_MEMORY)?;
    to.push(its);
    Ok(())
}
/// All of them in a list, if there is memory for that.
fn collects<T>(all: impl Iterator<Item = T>) -> Result<Vec<T>, NtStatus> {
    let mut list = Vec::new();
    for its in all {
        puts(&mut list, its)?
    }
    Ok(list)
}
/// A copy of a path that stays as long as its record does.
unsafe fn keeps(path: &[u16]) -> Result<(Block, UnicodeString), NtStatus> {
    let len = u16::try_from(size_of_val(path)).map_err(bad)?;
    let block = Block::takes(len.into())?;
    let to = block.0.as_u64() as *mut u16;
    for (nth, unit) in path.iter().enumerate() {
        to.add(nth).write(*unit)
    }
    let its = UnicodeString::new(len, len, block.0);
    Ok((block, its))
}
/// The one that needed these has gone.
pub(super) fn needs_nothing(them: &[Its]) {
    for its in them {
        // This thread has the turn, and the count is its own. Whoever is at 0 then goes next.
        let _ = down(&mut All, *its, For::Another, Who::Owner);
    }
}
/// Those that somebody has counted at. They hear that he doesn't need them, unless he stays.
struct Counts(Vec<Its>);
impl Counts {
    fn stays(mut self) -> &'static [Its] {
        core::mem::take(&mut self.0).leak()
    }
}
impl Drop for Counts {
    fn drop(&mut self) {
        needs_nothing(&self.0)
    }
}

/// Reads the file and all that it needs, checks them, lays them out and puts them into the table. Nothing of them has run yet. This is the one of the file itself.
pub(super) unsafe fn brings(
    file: NtHandle,
    path: &[u16],
    looks: &Looks<'_>,
) -> Result<Its, NtStatus> {
    let mut left = left()?;
    let mut all = Vec::new();
    puts(&mut all, Coming::reads(file, path, &mut left)?)?;
    let mut first = Vec::new();
    puts(&mut first, 0)?;
    let mut those = Those {
        all,
        first,
        stays: 1,
    };
    those.find_the_rest(&mut left, looks, None)?;
    those.join(None)?;
    let its = those.publish()?;
    its.ok_or(NtStatus::STATUS_DLL_NOT_FOUND)
}
/// Libraries that come together.
pub(super) struct Those {
    all: Vec<Coming>,
    /// Who is wanted, by their places in the list. The others come because these need them.
    first: Vec<usize>,
    /// How often each of the first ones is loaded.
    stays: u32,
}
impl Those {
    /// What a program's file names, and what that needs. All that it names itself stays for good.
    pub(super) unsafe fn of_the_program(
        names: Vec<NamedLibrary>,
        left: &mut Left,
        looks: &Looks<'_>,
        missing: Option<&Missing>,
    ) -> Result<Those, NtStatus> {
        let mut its = Those {
            all: Vec::new(),
            first: Vec::new(),
            stays: u32::MAX,
        };
        for name in names {
            if let Some(Needs::Comes(nth)) = finds(&name, &mut its.all, left, looks, missing)? {
                if !its.first.contains(&nth) {
                    puts(&mut its.first, nth)?
                }
            }
        }
        its.find_the_rest(left, looks, missing)?;
        Ok(its)
    }
    /// The list grows meanwhile, and no longer than the limit for libraries lets it.
    unsafe fn find_the_rest(
        &mut self,
        left: &mut Left,
        looks: &Looks<'_>,
        missing: Option<&Missing>,
    ) -> Result<(), NtStatus> {
        let all = &mut self.all;
        let mut nth = 0;
        while let Some(its) = all.get_mut(nth) {
            for name in core::mem::take(&mut its.names) {
                let Some(its) = finds(&name, all, left, looks, missing)? else {
                    continue;
                };
                let whose = all.get_mut(nth);
                if let Some(whose) = whose.filter(|whose| !whose.needs.contains(&its)) {
                    puts(&mut whose.needs, its)?
                }
            }
            nth += 1
        }
        Ok(())
    }
    /// For whoever looks for a function.
    pub(super) fn which(&self) -> Which<'_> {
        Which::Comes(&self.all)
    }
    /// Puts the functions that each one names into it, and gives every part its rights.
    pub(super) fn join(&mut self, missing: Option<&Missing>) -> Result<(), NtStatus> {
        joins(&mut self.all, missing)
    }
    /// From here on others find them.
    pub(super) unsafe fn publish(self) -> Result<Option<Its>, NtStatus> {
        publishes(self)
    }
}
/// The library that a file names. `None` if it's from the start, and never goes, or if nobody has it and the program may start without. One that isn't there yet comes too.
unsafe fn finds(
    name: &NamedLibrary,
    all: &mut Vec<Coming>,
    left: &mut Left,
    looks: &Looks<'_>,
    missing: Option<&Missing>,
) -> Result<Option<Needs>, NtStatus> {
    let none = NtStatus::STATUS_DLL_NOT_FOUND;
    let said = &name.name;
    if missing.is_some_and(|missing| missing.has_library(said)) {
        return Ok(None);
    }
    let name = WideName::of(said).ok_or(none)?;
    let name = name.units();
    if first_with_name(name).is_some() {
        return Ok(None);
    }
    if let Some(its) = late_with_name(name) {
        return Ok(Some(Needs::Late(its)));
    }
    if let Some(nth) = all
        .iter()
        .position(|its| means(name, super::path(&its.image)))
    {
        return Ok(Some(Needs::Comes(nth)));
    }
    let its = with_file(name, looks, |file, path| Coming::reads(file, path, left));
    let its = match (its, missing) {
        (Err(why), Some(missing)) if why == none => {
            let taken = left.takes(Limit::Libraries, 1);
            taken.map_err(|_| NtStatus::STATUS_NO_MEMORY)?;
            missing.adds_library(said)?;
            return Ok(None);
        }
        (its, _) => its?,
    };
    puts(all, its)?;
    Ok(all.len().checked_sub(1).map(Needs::Comes))
}
/// The file of the first library with this name, and its whole path, for as long as `does` runs. The first file is the one that is meant, whatever comes of it. A folder with that name is passed over.
/// It has three paths on the stack. So nobody takes it into a frame of his own.
#[inline(never)]
unsafe fn with_file<T>(
    name: &[u16],
    looks: &Looks<'_>,
    does: impl FnOnce(NtHandle, &[u16]) -> Result<T, NtStatus>,
) -> Result<T, NtStatus> {
    let mut current = [0; LONGEST_PATH + 1];
    let mut len = 0;
    done(carrick_tell_folder(current.as_mut_ptr(), &mut len))?;
    let current = current.get(..len as usize).unwrap_or(&[]);
    let program = programs_path();
    #[expect(
        clippy::disallowed_methods,
        reason = "the program's path is an address and a length"
    )]
    let program = slice::from_raw_parts(
        program.buffer.as_u64() as *const u16,
        usize::from(program.length) / size_of::<u16>(),
    );
    for place in looks.folders.folders(name, looks.listed) {
        let mut said = Said::new();
        match place {
            LibraryIn::Loaded => said.adds(folder(looks.loaded)),
            LibraryIn::Programs => said.adds(folder(program)),
            LibraryIn::System => said.says(LIBRARIES_LIE_IN),
            LibraryIn::Windows => said.says(WINDOWS),
            LibraryIn::Current => {}
            LibraryIn::Listed(its) => said.adds(its),
        }
        if place != LibraryIn::Current {
            said.adds(&[BACKSLASH])
        }
        said.adds(name);
        let Some(whole) = said.units().and_then(|said| WholePath::of(said, current)) else {
            continue;
        };
        // Whatever stands in a `PATH` and is no place on the drive has no library.
        let Ok(Spot::Made) = whole.place() else {
            continue;
        };
        let mut path = Said::new();
        path.turned(whole);
        let Some(path) = path.units() else { continue };
        if let Some(file) = opens(path)? {
            let its = does(file, path);
            let _ = carrick_close(file);
            return its;
        }
    }
    Err(NtStatus::STATUS_DLL_NOT_FOUND)
}
/// Windows' own folder.
const WINDOWS: &[u8] = br"C:\Windows";
fn folder(path: &[u16]) -> &[u16] {
    let end = path.iter().rposition(|unit| *unit == BACKSLASH);
    path.get(..end.unwrap_or(0)).unwrap_or(&[])
}
/// Opens it as Windows opens a library: nobody may write to it meanwhile, and it may go or get another name. `None` if no file is there.
unsafe fn opens(path: &[u16]) -> Result<Option<NtHandle>, NtStatus> {
    /// `C:\` comes before what the kernel wants.
    const DRIVE: usize = 3;
    let below = path.get(DRIVE..).unwrap_or(&[]);
    let shares = FileShares::READING.with(FileShares::DELETING);
    let options = OpenOptions::NO_FOLDER.with(OpenOptions::WAITS);
    let asked = FileAsked::to_open(FileRights::TO_READ, shares, options);
    let mut to = [0; 2];
    let status = carrick_open_file(below.as_ptr(), below.len() as u64, &asked.words(), &mut to);
    match status {
        NtStatus::STATUS_OBJECT_NAME_NOT_FOUND
        | NtStatus::STATUS_OBJECT_PATH_NOT_FOUND
        | NtStatus::STATUS_OBJECT_NAME_INVALID
        | NtStatus::STATUS_FILE_IS_A_DIRECTORY => Ok(None),
        status => {
            done(status)?;
            let [file, _] = to;
            Ok(Some(NtHandle::from_raw(file)))
        }
    }
}
/// A path that somebody puts together. One that is too long is none.
struct Said {
    units: [u16; LONGEST_PATH + 1],
    len: usize,
}
impl Said {
    fn new() -> Said {
        Said {
            units: [0; LONGEST_PATH + 1],
            len: 0,
        }
    }
    fn puts(&mut self, unit: u16) {
        if let Some(to) = self.units.get_mut(self.len) {
            *to = unit
        }
        self.len = self.len.saturating_add(1)
    }
    fn adds(&mut self, units: &[u16]) {
        units.iter().for_each(|unit| self.puts(*unit))
    }
    fn says(&mut self, text: &[u8]) {
        text.iter().for_each(|byte| self.puts((*byte).into()))
    }
    fn turned(&mut self, path: WholePath<'_>) {
        path.units_backwards().for_each(|unit| self.puts(unit));
        if let Some(all) = self.units.get_mut(..self.len) {
            all.reverse()
        }
    }
    fn units(&self) -> Option<&[u16]> {
        self.units.get(..self.len)
    }
}
/// Puts the functions that each one names into it, and gives every part its rights. They find each other, and whoever was there before.
fn joins(all: &mut [Coming], missing: Option<&Missing>) -> Result<(), NtStatus> {
    for nth in 0..all.len() {
        let Some(its) = all.get(nth) else { break };
        let which = Which::Comes(all);
        let finds = Finds { which, missing };
        let plan = plan(&its.heads, its.lies.whole(), its.lies.at, finds)?;
        let plan = plan.lets_go();
        let Some(its) = all.get_mut(nth) else { break };
        let plan = plan.changes(its.lies.bytes()).map_err(bad)?;
        its.data = has_data(&plan, &mut its.lies)?;
        let functions = plan.tls.as_ref().map(|its| its.callbacks_va.as_u64());
        its.functions = functions.map_or(GuestVa::NULL, GuestVa::new);
        its.plan = Some(plan)
    }
    // Only now: until here each of them may be read by another one, wherever its list of functions lies.
    for its in all {
        its.plan.as_ref().map_or(Ok(()), protects)?
    }
    Ok(())
}
/// From here on others find them. Before the first one is in the table all memory is there, so nothing can go wrong in between.
///
/// This is the first one in the list.
unsafe fn publishes(those: Those) -> Result<Option<Its>, NtStatus> {
    let Those { all, first, stays } = those;
    let mut named = Vec::new();
    for its in &all {
        let comes = its.needs.iter().filter_map(|its| match its {
            Needs::Comes(nth) => Some(*nth),
            Needs::Late(_) => None,
        });
        puts(&mut named, collects(comes)?)?
    }
    let order = start_order(&first, &named);
    let turn = |nth: usize| order.iter().position(|its| *its == nth);
    // Where each record will be, by its place in the list.
    let mut blocks = Vec::new();
    for _ in &all {
        puts(&mut blocks, Block::takes(size_of::<Record>() as u64)?)?
    }
    let places = blocks.iter().map(|its| its.0.as_u64() as *mut Record);
    let places = collects(places)?;
    let mut slots = TABLE.iter().filter(|slot| slot.now() == 0);
    let mut comes = Vec::new();
    for (nth, its) in all.iter().enumerate() {
        let mut needs = Counts(Vec::new());
        // Also for those that come too. They get their places when nothing may fail any more.
        let has_room = needs.0.try_reserve(its.needs.len());
        has_room.map_err(|_| NtStatus::STATUS_NO_MEMORY)?;
        for need in &its.needs {
            if let Needs::Late(late) = need {
                if up(&mut All, *late, For::Another, Who::Owner) != Counted::Yes {
                    return Err(NtStatus::STATUS_NO_MEMORY);
                }
                needs.0.push(*late)
            }
        }
        let slot = slots.next().ok_or(NtStatus::STATUS_NO_MEMORY)?;
        puts(&mut comes, (needs, slot, turn(nth).unwrap_or(nth)))?
    }
    let is_before = |one: usize, other: usize| turn(one) < turn(other);
    let counts = collects((0..all.len()).map(|nth| {
        let who = named.iter().enumerate();
        // One that names itself is no circle.
        let who = who.filter(|(who, needs)| *who != nth && needs.contains(&nth));
        let all = who.clone().count();
        // Whoever needs it and comes before it is in a circle with it.
        let after = who.filter(|(who, _)| is_before(nth, *who)).count();
        Count {
            loads: if after < all {
                u32::MAX
            } else {
                u32::from(first.contains(&nth)) * stays
            },
            needed: after as u16,
        }
    }))?;
    let born = COME.now();
    COME.is(born + all.len() as u64);
    let mut its_first = None;
    for (nth, ((its, count), (needs, slot, turn))) in
        all.into_iter().zip(counts).zip(comes).enumerate()
    {
        let Some(at) = places.get(nth) else { break };
        let mut needs = needs;
        for other in named.get(nth).into_iter().flatten() {
            if let Some(place) = places.get(*other).filter(|_| is_before(*other, nth)) {
                needs.0.push(Its(&**place))
            }
        }
        let entry = its.heads.optional.address_of_entry_point;
        let entry = its
            .lies
            .at
            .checked_add(entry.0.into())
            .filter(|_| entry != Rva(0));
        at.write(Record {
            image: its.image,
            entry: entry.unwrap_or(GuestVa::NULL),
            functions: its.functions,
            data: its.data.as_ref().map(|its| its.0),
            born: Born((born + turn as u64) as u32),
            took: its.took,
            needs: needs.stays(),
            count: Shared64::new(count.word()),
            stage: Shared64::new(0),
        });
        slot.is(*at as u64);
        its.lies.stays();
        its.path.stays();
        core::mem::forget(its.data);
        its_first = its_first.or(Some(Its(&**at)))
    }
    blocks.into_iter().for_each(Block::stays);
    Ok(its_first)
}
