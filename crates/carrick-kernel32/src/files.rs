//! Files, and the folder in which a program is. All files lie on the drive `C:`. New ones come only in the folder in memory, `C:\t`, and only files there can be written to.
//!
//! What a path means and what a program wants of a file is in `carrick-nt-user`, where it can be tested. Here are the calls.
use crate::{
    changes::sets, gives, marked, pipes::open_pipe, process, says, taken, text, NtReadFile,
    NtWriteFile, ResetEvent, SetEvent, SetLastError, WaitForSingleObject,
};
use carrick_nt_abi::{
    file::{FOLDER, READ_ONLY},
    BasicInfo, DeleteFlags, FileFacts, FileRights, FileShares, FileTime, FolderEntry, GuestVa,
    IoStatusBlock, Lists, NtHandle, NtStatus, ObjectAttributes, OpenOptions, Opens, UnicodeString,
    Win32Error,
};
use carrick_nt_user::{
    fits, fits_pattern, is_over, its_ending, may_lie_beside, may_search, names_in, names_no_folder,
    opens_again, says_where, FileAsked, FileDone, Opening, Spot, StatusBlock, Wants, WholePath,
    LIBRARIES_LIE_IN, LONGEST_PATH,
};
use core::sync::atomic::{fence, Ordering::Acquire};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtOpenFile(
        to: *mut NtHandle,
        rights: u32,
        what: *const ObjectAttributes,
        block: *mut IoStatusBlock,
        shares: u32,
        options: u32,
    ) -> NtStatus;
    fn carrick_lock_part(
        file: NtHandle,
        event: NtHandle,
        routine: GuestVa,
        context: GuestVa,
        block: *mut IoStatusBlock,
        from: GuestVa,
        len: GuestVa,
        key: u32,
        at_once: u32,
        alone: u32,
    ) -> NtStatus;
    fn carrick_unlock_part(
        file: NtHandle,
        block: *mut IoStatusBlock,
        from: GuestVa,
        len: GuestVa,
        key: u32,
    ) -> NtStatus;
    fn carrick_flush(pipe: NtHandle) -> NtStatus;
    fn carrick_open_file(
        path: *const u16,
        units: u64,
        asked: *const [u64; 2],
        to: *mut [u64; 2],
    ) -> NtStatus;
    fn carrick_open_nothing(how: Opens, to: *mut NtHandle) -> NtStatus;
    fn carrick_move_in_file(file: NtHandle, by: i64, from: u32, to: *mut u64) -> NtStatus;
    fn carrick_tell_facts(file: NtHandle, to: *mut FileFacts) -> NtStatus;
    fn carrick_list_folder(
        folder: NtHandle,
        room: GuestVa,
        len: u32,
        how: Lists,
        to: *mut u64,
    ) -> NtStatus;
    fn carrick_keep_folder(path: *const u16, units: u64) -> NtStatus;
    fn carrick_tell_folder(path: *mut u16, to: *mut u64) -> NtStatus;
    fn carrick_tell_path(file: NtHandle, to: *mut u16, room: u64, count: *mut u64) -> NtStatus;
    fn carrick_close(handle: NtHandle) -> NtStatus;
    fn carrick_heap_take(len: u64, zeros: u32) -> GuestVa;
}

/// A name in UTF-16, with a zero.
macro_rules! windows_text {
    ($text:literal) => {{
        const TEXT: [u16; $text.len() + 1] = {
            let mut to = [0; $text.len() + 1];
            let mut nth = 0;
            while nth < $text.len() {
                to[nth] = $text.as_bytes()[nth] as u16;
                nth += 1
            }
            to
        };
        TEXT.as_slice()
    }};
}

pub const PATH_ROOM: usize = LONGEST_PATH + 1;
/// `C:\` comes before what the kernel wants.
const DRIVE_LEN: usize = 3;

pub fn done(status: NtStatus) -> Result<(), Win32Error> {
    Win32Error::of(status).map_or(Ok(()), Err)
}
pub fn or_says<T>(its: Result<T, Win32Error>, no: T) -> T {
    its.unwrap_or_else(|why| {
        SetLastError(why);
        no
    })
}
/// Yes or no, and the reason for a no.
pub fn yes(its: Result<(), Win32Error>) -> i32 {
    or_says(its.map(|()| 1), 0)
}
/// A whole path of what a program has said, with the current folder of this moment.
pub unsafe fn with_whole<R>(
    said: &[u16],
    then: impl FnOnce(WholePath<'_>) -> Result<R, Win32Error>,
) -> Result<R, Win32Error> {
    let mut folder = [0u16; PATH_ROOM];
    let mut len = 0;
    done(carrick_tell_folder(folder.as_mut_ptr(), &mut len))?;
    let folder = folder.get(..len as usize).unwrap_or(&[]);
    // For a file that nobody has named (`file_opens.json`).
    then(WholePath::of(said, folder).ok_or(Win32Error::PATH_NOT_FOUND)?)
}
/// What is behind `C:\`, as the kernel wants it.
unsafe fn with_spot<R>(
    path: WholePath<'_>,
    spot: Spot<'_>,
    then: impl FnOnce(&[u16]) -> Result<R, Win32Error>,
) -> Result<R, Win32Error> {
    match spot {
        Spot::Said(rest) => then(rest),
        Spot::Made => {
            let mut whole = [0u16; PATH_ROOM];
            let len = path.count();
            let room = whole.get_mut(..len).unwrap_or(&mut []);
            for (to, unit) in room.iter_mut().rev().zip(path.units_backwards()) {
                *to = unit
            }
            then(whole.get(DRIVE_LEN..len).unwrap_or(&[]))
        }
        // Only `CreateFileW` knows it.
        Spot::Nothing => Err(Win32Error::FILE_NOT_FOUND),
    }
}
/// Opens the folder of this path to ask, and closes it again after `then`, which gets the last name too.
pub(crate) unsafe fn in_its_folder(
    name: *const u16,
    then: impl FnOnce(NtHandle, &[u16]) -> Result<(), Win32Error>,
) -> Result<(), Win32Error> {
    const BACKSLASH: u16 = b'\\' as u16;
    if name.is_null() {
        return Err(Win32Error::INVALID_PARAMETER);
    }
    with_whole(text(name), |path| {
        with_spot(path, path.place()?, |below| {
            let end = below.iter().rposition(|unit| *unit == BACKSLASH);
            let (above, last) = match end {
                Some(end) => (
                    below.get(..end).unwrap_or(&[]),
                    below.get(end + 1..).unwrap_or(&[]),
                ),
                None => (&[][..], below),
            };
            let (folder, _) = open_below(above, to_ask()).map_err(|why| match why {
                Win32Error::FILE_NOT_FOUND => Win32Error::PATH_NOT_FOUND,
                why => why,
            })?;
            let done_so = then(folder, last);
            let closed = done(carrick_close(folder));
            done_so.and(closed)
        })
    })
}
/// The handle, and what has been done.
unsafe fn open_below(below: &[u16], asked: FileAsked) -> Result<(NtHandle, FileDone), Win32Error> {
    let mut to = [0; 2];
    let len = below.len() as u64;
    done(carrick_open_file(
        below.as_ptr(),
        len,
        &asked.words(),
        &mut to,
    ))?;
    let [file, what] = to;
    Ok((NtHandle::from_raw(file), FileDone::of(what)))
}
/// Our own look at a file or a folder. It counts for nobody.
fn to_ask() -> FileAsked {
    FileAsked::to_open(FileRights::TO_ASK, FileShares::ALL, OpenOptions::WAITS)
}
/// The device that has nothing and takes everything, for Go's `os/exec`: each child without an input or output of its own gets it.
///
/// `None` if the name means something else.
unsafe fn open_nothing(
    name: *const u16,
    wants: Opening,
) -> Option<Result<(NtHandle, Win32Error), Win32Error>> {
    if name.is_null() {
        return None;
    }
    let is_it = with_whole(text(name), |path| {
        Ok(matches!(path.place(), Ok(Spot::Nothing)))
    });
    (is_it == Ok(true)).then(|| {
        let also = wants.is_the_device()?;
        let mut its = NtHandle::NULL;
        done(carrick_open_nothing(wants.device, &mut its))?;
        Ok((its, also))
    })
}
pub(crate) unsafe fn open(
    name: *const u16,
    asked: FileAsked,
) -> Result<(NtHandle, FileDone), Win32Error> {
    if name.is_null() {
        return Err(Win32Error::PATH_NOT_FOUND);
    }
    with_whole(text(name), |path| {
        with_spot(path, path.place()?, |below| open_below(below, asked))
    })
}
/// A library's file and its whole path, for as long as `then` runs. A name alone is looked for beside the program, and then in Windows' folder. If there is no such file, there is no such
/// library. The first file is the one that is meant, whatever comes of it.
pub(crate) unsafe fn with_library(
    name: *const u16,
    mut then: impl FnMut(NtHandle, &[u16]) -> Result<(), Win32Error>,
) -> Result<(), Win32Error> {
    let name = text(name);
    let is_a_name = !says_where(name);
    let beside = beside_the_program();
    let system = LIBRARIES_LIE_IN.iter().map(|byte| u16::from(*byte));
    let mut found = Err(Win32Error::MOD_NOT_FOUND);
    let mut is_there = false;
    for from in [From::Beside, From::Windows] {
        let mut said = [0u16; PATH_ROOM];
        let mut at = said.iter_mut();
        let mut fits = true;
        let mut puts = |unit| match at.next() {
            Some(to) => *to = unit,
            None => fits = false,
        };
        match from {
            From::Beside if is_a_name && !may_lie_beside(name) => continue,
            From::Beside if is_a_name => beside.iter().copied().for_each(&mut puts),
            From::Beside => {}
            From::Windows if !is_a_name => break,
            From::Windows => system.clone().chain([u16::from(b'\\')]).for_each(&mut puts),
        }
        name.iter().copied().for_each(&mut puts);
        let last = name
            .iter()
            .rposition(|unit| *unit == u16::from(b'\\') || *unit == u16::from(b'/'));
        let last = name.get(last.map_or(0, |at| at + 1)..).unwrap_or(&[]);
        its_ending(last)
            .iter()
            .copied()
            .map(u16::from)
            .for_each(&mut puts);
        let room = at.len();
        if !fits {
            break;
        }
        let said = said.get(..PATH_ROOM - room).unwrap_or(&[]);
        found = with_whole(said, |path| {
            let file = with_spot(path, path.place()?, |below| {
                // It may go or get another name meanwhile, and nobody may write to it.
                let shares = FileShares::READING.with(FileShares::DELETING);
                let options = OpenOptions::NO_FOLDER.with(OpenOptions::WAITS);
                let asked = FileAsked::to_open(FileRights::TO_READ, shares, options);
                Ok(open_below(below, asked)?.0)
            });
            let file = file.map_err(|why| match why {
                Win32Error::FILE_NOT_FOUND | Win32Error::PATH_NOT_FOUND => {
                    Win32Error::MOD_NOT_FOUND
                }
                why => why,
            })?;
            is_there = true;
            let mut whole = [0u16; PATH_ROOM];
            let len = path.count();
            let room = whole.get_mut(..len).unwrap_or(&mut []);
            for (to, unit) in room.iter_mut().rev().zip(path.units_backwards()) {
                *to = unit
            }
            let its = then(file, room);
            done(carrick_close(file))?;
            its
        });
        if is_there || found != Err(Win32Error::MOD_NOT_FOUND) {
            break;
        }
    }
    found
}
enum From {
    Beside,
    Windows,
}
/// The folder of the program's own file, with a `\` at its end.
pub(crate) unsafe fn beside_the_program() -> &'static [u16] {
    let path = text((*process()).image_path_name.buffer.as_u64() as *const u16);
    let last = path.iter().rposition(|unit| *unit == u16::from(b'\\'));
    path.get(..last.map_or(0, |at| at + 1)).unwrap_or(&[])
}
/// A program's file, to start it or to look at it: nobody may write to it meanwhile, and it may go or get another name.
pub(crate) unsafe fn opens_program(path: WholePath<'_>) -> Result<NtHandle, Win32Error> {
    let shares = FileShares::READING.with(FileShares::DELETING);
    let options = OpenOptions::NO_FOLDER.with(OpenOptions::WAITS);
    let asked = FileAsked::to_open(FileRights::TO_READ, shares, options);
    let (file, _) = with_spot(path, path.place()?, |below| open_below(below, asked))?;
    Ok(file)
}
pub(crate) unsafe fn facts_of(file: NtHandle) -> Result<FileFacts, Win32Error> {
    let mut facts = FileFacts::default();
    done(carrick_tell_facts(file, &mut facts))?;
    Ok(facts)
}
/// What is known of the file or folder with this path.
unsafe fn facts_of_path(path: WholePath<'_>) -> Result<FileFacts, Win32Error> {
    let (file, _) = with_spot(path, path.place()?, |below| open_below(below, to_ask()))?;
    let facts = facts_of(file);
    done(carrick_close(file))?;
    facts
}
/// Whether there is a folder with this path. An error if nothing is there.
pub unsafe fn is_a_folder(path: WholePath<'_>) -> Result<bool, Win32Error> {
    Ok(facts_of_path(path)?.attributes & FOLDER != 0)
}
/// What is known of the file or folder with this name.
pub(crate) unsafe fn facts_by_name(name: *const u16) -> Result<FileFacts, Win32Error> {
    let (file, _) = open(name, to_ask())?;
    let facts = facts_of(file);
    done(carrick_close(file))?;
    facts
}
/// What is known of the device that takes everything. `None` if the name means something else.
unsafe fn device_by_name(name: *const u16, wants: Wants) -> Option<Result<u32, Win32Error>> {
    if name.is_null() {
        return None;
    }
    let its = with_whole(text(name), |path| Ok(path.is_the_device(wants)));
    its.ok().flatten()
}

/// Opens a file, or comes to a pipe. Only in the folder in memory can a file be new, and be written to. Whoever wants more hears `ERROR_ACCESS_DENIED`.
/// `NUL` takes everything.
///
/// Whoever shares a file with nobody has it alone, also among those who only read. The folder of a `FindFirstFileW` and the file of a library count too.
///
/// Citations:
/// - Microsoft Learn: CreateFileW function
///
/// # Safety
/// The name has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn CreateFileW(
    name: *const u16,
    access: u32,
    shares: u32,
    security: GuestVa,
    how: u32,
    flags: u32,
    _like: NtHandle,
) -> NtHandle {
    if let Some(its) = open_pipe(name, [access, how, flags]) {
        return marked(security, or_says(its, NtHandle::INVALID));
    }
    let opened = Opening::of(access, how, flags).and_then(|wants| {
        if let Some(its) = open_nothing(name, wants) {
            let (its, also) = its?;
            SetLastError(also);
            return Ok(its);
        }
        let its = open(name, wants.of_a_file(shares)?);
        let (file, what) = its.map_err(|why| wants.is_refused(why))?;
        SetLastError(wants.is_done(what));
        Ok(file)
    });
    marked(security, or_says(opened, NtHandle::INVALID))
}
/// Opens once more what this handle is for. The new handle has rights, shares and a place of its own. Outside of the folder in memory nobody can change a file, so whoever wants to hears `ERROR_ACCESS_DENIED`.
///
/// Who calls it: libuv, for `fs.fchmod` (`fs__fchmod` in `deps/uv/src/win/fs.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: ReOpenFile function
///
/// # Safety
/// None of its arguments is a place in memory.
#[no_mangle]
pub unsafe extern "system" fn ReOpenFile(
    file: NtHandle,
    rights: u32,
    shares: u32,
    flags: u32,
) -> NtHandle {
    let opened = opens_again(rights, shares, flags).and_then(|asked| {
        // A name without a letter below a file's handle is that file.
        let no_name = UnicodeString::default();
        let what = ObjectAttributes {
            root_directory: file,
            ..ObjectAttributes::with_name(GuestVa::new((&raw const no_name) as u64), 0)
        };
        let (mut its, mut block) = (NtHandle::NULL, IoStatusBlock::default());
        let (rights, shares) = (asked.rights.as_u32(), asked.shares.as_u32());
        let options = asked.options.as_u32();
        done(NtOpenFile(
            &mut its, rights, &what, &mut block, shares, options,
        ))?;
        Ok(its)
    });
    or_says(opened, NtHandle::INVALID)
}
/// `OVERLAPPED`. The kernel writes the first part of it as the answer to a read.
///
/// Bare: a place in the file, as the page has it.
#[repr(C)]
pub struct Overlapped {
    block: IoStatusBlock,
    from: u64,
    event: NtHandle,
}
impl Overlapped {
    /// The event, as the program has it there, and what a packet brings: this record. "The low-order bit" of the event says that none comes.
    pub(crate) unsafe fn tells(at: *mut Overlapped) -> (NtHandle, GuestVa) {
        let event = taken(&raw const (*at).event);
        let packet = if event.as_u64() & 1 == 0 {
            GuestVa::new(at as u64)
        } else {
            GuestVa::NULL
        };
        (event, packet)
    }
    pub(crate) fn block(at: *mut Overlapped) -> *mut IoStatusBlock {
        at.cast()
    }
}
/// A program's status block. The kernel may write to it just now.
struct Theirs(*const IoStatusBlock);
/// A program's block may be at an odd address.
#[repr(C, packed)]
#[derive(Clone, Copy)]
struct Loose<T>(T);
impl StatusBlock for Theirs {
    #[expect(
        clippy::disallowed_methods,
        reason = "the kernel writes there, and a program's address may be odd"
    )]
    fn status(&self) -> NtStatus {
        // SAFETY: whoever makes one of these has said that it's there.
        let Loose(status) = unsafe {
            (&raw const (*self.0).status)
                .cast::<Loose<u32>>()
                .read_volatile()
        };
        NtStatus::from_raw(status)
    }
    fn fence(&self) {
        fence(Acquire)
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "the kernel writes there, and a program's address may be odd"
    )]
    fn count(&self) -> u64 {
        // SAFETY: as above.
        let Loose(count) = unsafe {
            (&raw const (*self.0).information)
                .cast::<Loose<u64>>()
                .read_volatile()
        };
        count
    }
}
/// How many bytes a call has moved that is over, or 0.
///
/// Bare: a count, as a program gets it.
pub(crate) unsafe fn count_at(block: *const IoStatusBlock) -> u32 {
    is_over(&Theirs(block)).map_or(0, |its| its.information as u32)
}
/// A call for a file with an `OVERLAPPED`. It's done when it comes back, also for a file that needn't wait.
///
/// `does` gets where its status goes, and where the place in the file is. After a no the status says `left`, or the answer itself if that is `None`.
unsafe fn at_once(
    at: *mut Overlapped,
    count: *mut u32,
    left: Option<NtStatus>,
    does: impl FnOnce(*mut IoStatusBlock, GuestVa) -> NtStatus,
) -> NtStatus {
    let from = GuestVa::new(&raw const (*at).from as u64);
    let block = &raw mut (*at).block;
    let status = does(block, from);
    if status != NtStatus::STATUS_SUCCESS {
        let is = IoStatusBlock {
            status: left.unwrap_or(status),
            ..IoStatusBlock::default()
        };
        gives(block, is)
    }
    if !count.is_null() {
        gives(count, count_at(block))
    }
    status
}
/// "The low-order bit" only says that no port wants to hear of it.
unsafe fn tells_its_event(at: *const Overlapped) {
    let event = NtHandle::from_raw(taken(&raw const (*at).event).as_u64() & !1);
    if !event.is_null() {
        SetEvent(event);
    }
}
/// A read that says from where.
pub(crate) unsafe fn read_from(
    file: NtHandle,
    buffer: *mut u8,
    len: u32,
    count: *mut u32,
    at: *mut Overlapped,
) -> i32 {
    let (none, nobody, key) = (GuestVa::NULL, NtHandle::NULL, core::ptr::null());
    let status = at_once(at, count, None, |block, from| {
        NtReadFile(file, nobody, none, none, block, buffer, len, from, key)
    });
    if matches!(
        status,
        NtStatus::STATUS_SUCCESS | NtStatus::STATUS_END_OF_FILE
    ) {
        tells_its_event(at)
    }
    says(status)
}
/// A write that says where to. If nothing is written, the status stays "pending", as it is on Windows for a file that waits (`write_rules.json`).
pub(crate) unsafe fn write_to(
    file: NtHandle,
    buffer: *const u8,
    len: u32,
    count: *mut u32,
    at: *mut Overlapped,
) -> i32 {
    let (none, nobody, key) = (GuestVa::NULL, NtHandle::NULL, core::ptr::null());
    let status = at_once(at, count, Some(NtStatus::STATUS_PENDING), |block, to| {
        NtWriteFile(file, nobody, none, none, block, buffer, len, to, key)
    });
    if status == NtStatus::STATUS_SUCCESS {
        tells_its_event(at)
    }
    says(status)
}
/// A length in two halves, as the calls for locks have it.
fn whole(low: u32, high: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}
/// `block` is where the kernel says how it went, and `from` where the first byte's place is.
unsafe fn locks(
    file: NtHandle,
    (block, from): (*mut IoStatusBlock, GuestVa),
    len: u64,
    (at_once, alone): (bool, bool),
) -> NtStatus {
    let (none, nobody) = (GuestVa::NULL, NtHandle::NULL);
    let len = GuestVa::new(&raw const len as u64);
    let [at_once, alone] = [at_once, alone].map(u32::from);
    carrick_lock_part(
        file, nobody, none, none, block, from, len, 0, at_once, alone,
    )
}
/// Locks a part of a file, shared or alone. **It doesn't wait yet:** without "at once" it gets what is free, and hears `ERROR_INVALID_FUNCTION` if somebody has it.
///
/// A program that gives an event finds it set, also after a no (`file_locks.json`).
///
/// Who calls it: SQLite in Node, always with "at once".
///
/// Citations:
/// - Microsoft Learn: LockFileEx function
///
/// # Safety
/// The record has to be there.
#[no_mangle]
pub unsafe extern "system" fn LockFileEx(
    file: NtHandle,
    flags: u32,
    reserved: u32,
    low: u32,
    high: u32,
    at: *mut Overlapped,
) -> i32 {
    // `LOCKFILE_FAIL_IMMEDIATELY` and `LOCKFILE_EXCLUSIVE_LOCK`. Nobody minds the other bits.
    const AT_ONCE: u32 = 1;
    const ALONE: u32 = 2;
    if reserved != 0 || at.is_null() {
        return yes(Err(Win32Error::INVALID_PARAMETER));
    }
    let how = (flags & AT_ONCE != 0, flags & ALONE != 0);
    let status = at_once(at, core::ptr::null_mut(), None, |block, from| {
        locks(file, (block, from), whole(low, high), how)
    });
    if matches!(
        status,
        NtStatus::STATUS_SUCCESS | NtStatus::STATUS_LOCK_NOT_GRANTED
    ) {
        tells_its_event(at)
    }
    says(status)
}
/// Unlocks a part. It has to be the very one that was locked.
///
/// Who calls it: SQLite in Node.
///
/// Citations:
/// - Microsoft Learn: UnlockFileEx function
///
/// # Safety
/// The record has to be there.
#[no_mangle]
pub unsafe extern "system" fn UnlockFileEx(
    file: NtHandle,
    reserved: u32,
    low: u32,
    high: u32,
    at: *mut Overlapped,
) -> i32 {
    if reserved != 0 || at.is_null() {
        return yes(Err(Win32Error::INVALID_PARAMETER));
    }
    let from = taken(&raw const (*at).from);
    unlocks(file, from, whole(low, high))
}
/// Bare: a place in a file, and a count of bytes.
unsafe fn unlocks(file: NtHandle, from: u64, len: u64) -> i32 {
    let mut block = IoStatusBlock::default();
    let [from, len] = [&raw const from, &raw const len].map(|its| GuestVa::new(its as u64));
    says(carrick_unlock_part(file, &mut block, from, len, 0))
}
/// Locks a part of a file alone, or says at once that somebody has it.
///
/// Who calls it: nobody on our way so far. It's [`LockFileEx`] without a record.
///
/// Citations:
/// - Microsoft Learn: LockFile function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn LockFile(
    file: NtHandle,
    from_low: u32,
    from_high: u32,
    low: u32,
    high: u32,
) -> i32 {
    let mut block = IoStatusBlock::default();
    let from = whole(from_low, from_high);
    let at = (&raw mut block, GuestVa::new(&raw const from as u64));
    says(locks(file, at, whole(low, high), (true, true)))
}
/// Unlocks a part that [`LockFile`] or [`LockFileEx`] has locked.
///
/// Citations:
/// - Microsoft Learn: UnlockFile function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn UnlockFile(
    file: NtHandle,
    from_low: u32,
    from_high: u32,
    low: u32,
    high: u32,
) -> i32 {
    unlocks(file, whole(from_low, from_high), whole(low, high))
}
/// How a read, a write or a wait for somebody has gone. If it still goes on, that is an error, or this waits for its event. Whoever has given it no event can't wait.
///
/// Who calls it: libuv, for its own side of a stream to a child, and Go's `internal/poll`.
///
/// Citations:
/// - Microsoft Learn: GetOverlappedResult function
///
/// # Safety
/// Both places have to be there.
#[no_mangle]
pub unsafe extern "system" fn GetOverlappedResult(
    _file: NtHandle,
    at: *const Overlapped,
    count: *mut u32,
    waits: i32,
) -> i32 {
    let block = Theirs(&raw const (*at).block);
    let mut its = is_over(&block);
    while its.is_none() && waits != 0 {
        let event = NtHandle::from_raw(taken(&raw const (*at).event).as_u64() & !1);
        if event.is_null() {
            // It would be told by the handle itself, and here nobody can wait for that.
            return says(NtStatus::STATUS_NOT_IMPLEMENTED);
        }
        if WaitForSingleObject(event, u32::MAX) == u32::MAX {
            return 0;
        }
        its = is_over(&block);
        if its.is_none() {
            // The event was set for something else, such as the operation before this one: its status is there first, and then its event. So this waits
            // once more. The end of this one may come just now, and then its event stays set.
            ResetEvent(event);
            its = is_over(&block);
            if its.is_some() {
                SetEvent(event);
            }
        }
    }
    let Some(its) = its else {
        SetLastError(Win32Error::IO_INCOMPLETE);
        return 0;
    };
    gives(count, its.information as u32);
    let is_done = says(its.status);
    if is_done != 0 {
        // Unlike a read that is done at once (`file_opens.json`).
        SetLastError(Win32Error::NONE)
    }
    is_done
}
/// Citations:
/// - Microsoft Learn: SetFilePointerEx function
///
/// # Safety
/// The place for the new number has to be there, or it's null.
#[no_mangle]
pub unsafe extern "system" fn SetFilePointerEx(
    file: NtHandle,
    by: i64,
    to: *mut u64,
    from: u32,
) -> i32 {
    let mut now = 0;
    let moved = if from > 2 {
        Err(Win32Error::INVALID_PARAMETER)
    } else {
        let status = carrick_move_in_file(file, by, from, &mut now);
        // All that can still be wrong is the place itself.
        done(status).map_err(|why| match why {
            Win32Error::INVALID_PARAMETER => Win32Error::NEGATIVE_SEEK,
            other => other,
        })
    };
    if moved.is_ok() && !to.is_null() {
        gives(to, now)
    }
    yes(moved)
}
/// Where a handle is in its file.
///
/// Bare: a count of bytes.
pub(crate) unsafe fn place_of(file: NtHandle) -> Result<u64, Win32Error> {
    let mut now = 0;
    done(carrick_move_in_file(file, 0, 1, &mut now)).map(|()| now)
}
/// Citations:
/// - Microsoft Learn: GetFileSizeEx function
///
/// # Safety
/// The place for the length has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetFileSizeEx(file: NtHandle, to: *mut u64) -> i32 {
    yes(facts_of(file).map(|facts| gives(to, facts.len)))
}
/// What all of these records begin with: the marks, and when it was made, read and written to.
///
/// Bare: numbers for programs, as the pages have them. Two halves are a number of 64 bits, and a file's time has no better alignment.
#[repr(C)]
#[derive(Clone, Copy)]
struct Common {
    attributes: u32,
    times: [[u32; 2]; 3],
}
fn halves(of: u64) -> [u32; 2] {
    [of as u32, (of >> 32) as u32]
}
impl Common {
    fn of(facts: &FileFacts) -> Common {
        Common {
            attributes: facts.attributes,
            times: [facts.made, facts.read, facts.changed].map(halves),
        }
    }
}
/// All of our files are on one drive, and its number is ours.
const VOLUME: u32 = carrick_nt_abi::VOLUME_NUMBER;
/// `BY_HANDLE_FILE_INFORMATION`.
///
/// Bare: as above.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ByHandle {
    common: Common,
    volume: u32,
    len: [u32; 2],
    links: u32,
    number: [u32; 2],
}
/// Citations:
/// - Microsoft Learn: GetFileInformationByHandle function
///
/// # Safety
/// The place for the answer has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetFileInformationByHandle(file: NtHandle, to: *mut ByHandle) -> i32 {
    yes(facts_of(file).map(|facts| {
        let [len, len_high] = halves(facts.len);
        let [number, number_high] = halves(facts.number);
        let all = ByHandle {
            common: Common::of(&facts),
            volume: VOLUME,
            len: [len_high, len],
            links: facts.links,
            number: [number_high, number],
        };
        gives(to, all)
    }))
}
/// What our volume can do: it keeps the case of names, has them in UTF-16, and nobody can write on it (`FILE_CASE_PRESERVED_NAMES`,
/// `FILE_UNICODE_ON_DISK` and `FILE_READ_ONLY_VOLUME`).
///
/// It doesn't say that it's NTFS, or that it can open a file by its number: a program would go on to ask what isn't here.
const VOLUME_CAN: u32 = 0x2 | 0x4 | 0x8_0000;
const LONGEST_NAME: u32 = 255;
/// The volume on which a file is. It has no name of its own.
///
/// Citations:
/// - Microsoft Learn: GetVolumeInformationByHandleW function
///
/// # Safety
/// Each place has to be there, or null.
#[no_mangle]
pub unsafe extern "system" fn GetVolumeInformationByHandleW(
    file: NtHandle,
    name: *mut u16,
    name_room: u32,
    number: *mut u32,
    longest: *mut u32,
    can: *mut u32,
    system: *mut u16,
    system_room: u32,
) -> i32 {
    yes(facts_of(file).and_then(|_| {
        for (its, to) in [(VOLUME, number), (LONGEST_NAME, longest), (VOLUME_CAN, can)] {
            if !to.is_null() {
                gives(to, its)
            }
        }
        let texts = [
            (windows_text!(""), name, name_room),
            (windows_text!("carrick"), system, system_room),
        ];
        for (its, to, room) in texts {
            if to.is_null() {
                continue;
            }
            if its.len() > room as usize {
                return Err(Win32Error::BAD_LENGTH);
            }
            for (nth, unit) in its.iter().enumerate() {
                gives(to.add(nth), *unit)
            }
        }
        Ok(())
    }))
}
/// `FILE_BASIC_INFO`, `FILE_STANDARD_INFO` and `FILE_ATTRIBUTE_TAG_INFO`.
///
/// Bare: as above.
#[repr(C)]
#[derive(Clone, Copy)]
struct Basic {
    times: [u64; 4],
    attributes: u32,
    nothing: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Standard {
    takes: u64,
    len: u64,
    links: u32,
    goes: u8,
    is_folder: u8,
    nothing: u16,
}
/// Citations:
/// - Microsoft Learn: GetFileInformationByHandleEx function
/// - Microsoft Learn: FILE_INFO_BY_HANDLE_CLASS enumeration
///
/// # Safety
/// There has to be room for so many bytes.
#[no_mangle]
pub unsafe extern "system" fn GetFileInformationByHandleEx(
    file: NtHandle,
    class: u32,
    to: GuestVa,
    len: u32,
) -> i32 {
    unsafe fn answers<T: Copy>(its: T, to: GuestVa, len: u32) -> Result<(), Win32Error> {
        if (len as usize) < size_of::<T>() {
            return Err(Win32Error::BAD_LENGTH);
        }
        gives(to.as_u64() as *mut T, its);
        Ok(())
    }
    yes(facts_of(file).and_then(|facts| match class {
        0 => {
            let its = Basic {
                times: [facts.made, facts.read, facts.changed, facts.touched],
                attributes: facts.attributes,
                nothing: 0,
            };
            answers(its, to, len)
        }
        1 => {
            let its = Standard {
                takes: facts.len,
                len: facts.len,
                links: facts.links,
                goes: facts.has_no_name().into(),
                is_folder: (facts.attributes & FOLDER != 0).into(),
                nothing: 0,
            };
            answers(its, to, len)
        }
        // The second one says where a link leads, and there are none.
        9 => answers([facts.attributes, 0], to, len),
        // `FileFullDirectoryInfo`, and the same from the beginning.
        14 | 15 => {
            let how = if class == 14 { Lists::ON } else { Lists::ANEW };
            let mut count = 0;
            done(carrick_list_folder(file, to, len, how, &mut count))
        }
        // Nobody has written it.
        _ => Err(Win32Error::INVALID_FUNCTION),
    }))
}
/// `INVALID_FILE_ATTRIBUTES`.
const NO_ATTRIBUTES: u32 = u32::MAX;
/// Citations:
/// - Microsoft Learn: GetFileAttributesW function
///
/// # Safety
/// The name has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn GetFileAttributesW(name: *const u16) -> u32 {
    let its = device_by_name(name, Wants::Attributes)
        .unwrap_or_else(|| facts_by_name(name).map(|facts| facts.attributes));
    or_says(its, NO_ATTRIBUTES)
}
/// `WIN32_FILE_ATTRIBUTE_DATA`.
///
/// Bare: as above.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AttributeData {
    common: Common,
    len: [u32; 2],
}
/// Citations:
/// - Microsoft Learn: GetFileAttributesExW function
///
/// # Safety
/// As for [`GetFileAttributesW`], and the place for the answer has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetFileAttributesExW(
    name: *const u16,
    level: u32,
    to: *mut AttributeData,
) -> i32 {
    if level != 0 {
        return yes(Err(Win32Error::INVALID_PARAMETER));
    }
    if let Some(its) = device_by_name(name, Wants::All) {
        return yes(its.map(|_| ()));
    }
    yes(facts_by_name(name).map(|facts| {
        let [len, high] = halves(facts.len);
        let common = Common::of(&facts);
        let all = AttributeData {
            common,
            len: [high, len],
        };
        gives(to, all)
    }))
}
/// Citations:
/// - Microsoft Learn: GetFullPathNameW function
///
/// # Safety
/// The name has to end with a zero, there has to be room for so many letters, and `last` is a place or null.
#[no_mangle]
pub unsafe extern "system" fn GetFullPathNameW(
    name: *const u16,
    room: u32,
    to: *mut u16,
    last: *mut *mut u16,
) -> u32 {
    let its = with_whole(text(name), |path| {
        let len = path.count();
        let Ok(count) = fits(len, room) else {
            return Ok(len as u32 + 1);
        };
        writes(path, len, to);
        if !last.is_null() {
            let at = path.last_name_at();
            gives(last, at.map_or(core::ptr::null_mut(), |at| to.add(at)))
        }
        Ok(count)
    });
    its.unwrap_or_else(|_| {
        SetLastError(Win32Error::INVALID_NAME);
        0
    })
}
/// And a zero behind it.
pub unsafe fn writes(path: WholePath<'_>, len: usize, to: *mut u16) {
    gives(to.add(len), 0);
    for (nth, unit) in path.units_backwards().enumerate() {
        gives(to.add(len - 1 - nth), unit)
    }
}

/// Citations:
/// - Microsoft Learn: GetCurrentDirectory function
///
/// # Safety
/// There has to be room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn GetCurrentDirectoryW(room: u32, to: *mut u16) -> u32 {
    let here = [u16::from(b'.')];
    let its = with_whole(&here, |path| {
        let len = path.count();
        Ok(match fits(len, room) {
            Ok(count) => {
                writes(path, len, to);
                count
            }
            Err(needs) => needs,
        })
    });
    or_says(its, 0)
}
/// Citations:
/// - Microsoft Learn: SetCurrentDirectory function
///
/// # Safety
/// The path has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn SetCurrentDirectoryW(name: *const u16) -> i32 {
    yes(with_named_folder(text(name), |below| {
        done(carrick_keep_folder(below.as_ptr(), below.len() as u64))
    }))
}
/// What is behind `C:\` in the path of a folder, without a backslash at its end. An error if there is no such folder.
unsafe fn with_folder<R>(
    name: &[u16],
    then: impl FnOnce(&[u16]) -> Result<R, Win32Error>,
) -> Result<R, Win32Error> {
    with_whole(name, |path| {
        if !is_a_folder(path)? {
            return Err(Win32Error::DIRECTORY);
        }
        with_spot(path, path.place()?, |below| {
            then(below.strip_suffix(&[u16::from(b'\\')]).unwrap_or(below))
        })
    })
}
/// The same, and no name isn't one, nor is a space: 123, where other calls say 3 (`pipes_and_words.json`, `start_rules.json`).
unsafe fn with_named_folder<R>(
    name: &[u16],
    then: impl FnOnce(&[u16]) -> Result<R, Win32Error>,
) -> Result<R, Win32Error> {
    if names_no_folder(name) {
        return Err(Win32Error::INVALID_NAME);
    }
    with_folder(name, then)
}
/// The folder in which a new program begins: the one with this name, or the caller's own if it says none. `start_rules.json` has the errors.
///
/// Bare: UTF-16.
#[inline(never)]
pub unsafe fn finds_folder(
    name: *const u16,
    to: &mut [u16; PATH_ROOM],
) -> Result<&[u16], Win32Error> {
    let len = if name.is_null() {
        let mut len = 0;
        done(carrick_tell_folder(to.as_mut_ptr(), &mut len))?;
        len as usize
    } else {
        let name = text(name);
        if names_no_folder(name) {
            return Err(Win32Error::INVALID_NAME);
        }
        let its = with_folder(name, |below| {
            let room = to.get_mut(..below.len());
            room.ok_or(Win32Error::DIRECTORY)?.copy_from_slice(below);
            Ok(below.len())
        });
        its.map_err(|_| Win32Error::DIRECTORY)?
    };
    Ok(to.get(..len).unwrap_or(&[]))
}

/// `WIN32_FIND_DATAW`. There are no short names here, and Windows leaves out most of them too.
///
/// Bare: as above.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Found {
    common: Common,
    len: [u32; 2],
    reserved: [u32; 2],
    name: [u16; 260],
    short: [u16; 14],
}
/// What a program has a search's handle of. It lies in the heap.
///
/// Bare: names in UTF-16, and counts of bytes and units.
#[repr(C)]
struct Search {
    folder: NtHandle,
    used: u64,
    there: u64,
    pattern_len: u64,
    pattern: [u16; 260],
    /// [`FolderEntry`]s, as the kernel writes them. It has room for some of the longest.
    entries: [u64; 512],
}
impl Search {
    /// The next name that fits, whatever else is there.
    unsafe fn next(&mut self, to: *mut Found) -> Result<(), Win32Error> {
        loop {
            if self.used >= self.there {
                let len = size_of_val(&self.entries) as u32;
                let room = GuestVa::new(self.entries.as_mut_ptr() as u64);
                let status =
                    carrick_list_folder(self.folder, room, len, Lists::ON, &mut self.there);
                self.used = 0;
                if let Err(why) = done(status) {
                    self.there = 0;
                    return Err(why);
                }
            }
            let at = self.entries.as_ptr().cast::<u8>().add(self.used as usize);
            let entry = taken(at.cast::<FolderEntry>());
            self.used = match entry.next {
                0 => self.there,
                next => self.used + u64::from(next),
            };
            let mut name = [0u16; 260];
            let units = entry.name_len as usize / 2;
            let first = at.add(size_of::<FolderEntry>()).cast::<u16>();
            for (nth, to) in name.iter_mut().take(units).enumerate() {
                *to = taken(first.add(nth))
            }
            let pattern = self.pattern.get(..self.pattern_len as usize);
            let its = name.get(..units).unwrap_or(&[]);
            if !fits_pattern(its, pattern.unwrap_or(&[])) {
                continue;
            }
            let [len, high] = halves(entry.len);
            let found = Found {
                common: Common {
                    attributes: entry.attributes,
                    times: [entry.made, entry.read, entry.changed].map(halves),
                },
                len: [high, len],
                reserved: [0; 2],
                name,
                short: [0; 14],
            };
            gives(to, found);
            return Ok(());
        }
    }
}
/// The same with more to say. Of that nothing changes what is found: nobody looks at the filter, short names there are none, and large letters count as small ones also if the program wants it otherwise
/// (`copy_rules.json`).
///
/// Who calls it: `node.exe` v26.15.1 imports it. That is most likely for `fs.rmSync` and `fs.cpSync`, which go through folders with the library of C++. Nobody has read how that does it.
///
/// Citations:
/// - Microsoft Learn: FindFirstFileExW function
///
/// # Safety
/// As for [`FindFirstFileW`].
#[no_mangle]
pub unsafe extern "system" fn FindFirstFileExW(
    name: *const u16,
    level: i32,
    to: *mut Found,
    op: i32,
    _filter: GuestVa,
    flags: u32,
) -> GuestVa {
    if let Err(why) = may_search(level, op, flags) {
        return or_says(Err(why), GuestVa::new(u64::MAX));
    }
    FindFirstFileW(name, to)
}
/// Citations:
/// - Microsoft Learn: FindFirstFileW function
///
/// # Safety
/// The name has to end with a zero, and the place for the answer has to be there.
#[no_mangle]
pub unsafe extern "system" fn FindFirstFileW(name: *const u16, to: *mut Found) -> GuestVa {
    let found = with_whole(text(name), |path| {
        with_spot(path, path.place_of_pattern()?, |below| {
            let end = below.iter().rposition(|unit| *unit == u16::from(b'\\'));
            let (folder, pattern) = match end {
                Some(end) => (&below[..end], &below[end + 1..]),
                None => (&below[..0], below),
            };
            if pattern.is_empty() {
                // A backslash at the end is wrong behind a folder (`copy_rules.json`). Of the drive alone nobody has asked Windows.
                let is_the_drive = below.is_empty();
                return Err(if is_the_drive {
                    Win32Error::FILE_NOT_FOUND
                } else {
                    Win32Error::INVALID_PARAMETER
                });
            }
            let waits = OpenOptions::WAITS;
            let asked = FileAsked::to_open(FileRights::TO_READ, FileShares::ALL, waits);
            // Whatever is wrong with the folder is wrong on the way.
            let (folder, _) = open_below(folder, asked).map_err(|why| match why {
                Win32Error::FILE_NOT_FOUND => Win32Error::PATH_NOT_FOUND,
                other => other,
            })?;
            let its = carrick_heap_take(size_of::<Search>() as u64, 1);
            if its.is_null() {
                done(carrick_close(folder))?;
                return Err(Win32Error::NOT_ENOUGH_MEMORY);
            }
            let search = &mut *(its.as_u64() as *mut Search);
            search.folder = folder;
            search.pattern_len = pattern.len().min(search.pattern.len()) as u64;
            for (to, unit) in search.pattern.iter_mut().zip(pattern) {
                *to = *unit
            }
            search.next(to).map_err(|why| {
                carrick_close(folder);
                crate::heap::back(its);
                match why {
                    Win32Error::NO_MORE_FILES => Win32Error::FILE_NOT_FOUND,
                    // It's a file, and has no list.
                    Win32Error::INVALID_PARAMETER => Win32Error::DIRECTORY,
                    other => other,
                }
            })?;
            Ok(its)
        })
    });
    or_says(found, GuestVa::new(u64::MAX))
}
unsafe fn search<'a>(handle: GuestVa) -> Result<&'a mut Search, Win32Error> {
    if handle.is_null() || handle.as_u64() == u64::MAX {
        return Err(Win32Error::INVALID_HANDLE);
    }
    Ok(&mut *(handle.as_u64() as *mut Search))
}
/// Citations:
/// - Microsoft Learn: FindNextFileW function
///
/// # Safety
/// It has to be a search's handle, and one thread at a time uses it. The place for the answer has to be there.
#[no_mangle]
pub unsafe extern "system" fn FindNextFileW(handle: GuestVa, to: *mut Found) -> i32 {
    yes(search(handle).and_then(|its| its.next(to)))
}
/// Citations:
/// - Microsoft Learn: FindClose function
///
/// # Safety
/// It has to be a search's handle, and nobody uses it afterwards.
#[no_mangle]
pub unsafe extern "system" fn FindClose(handle: GuestVa) -> i32 {
    yes(search(handle).and_then(|its| {
        let closed = done(carrick_close(its.folder));
        crate::heap::back(handle);
        closed
    }))
}

/// To change what has the name, and not its bytes: a file or a folder, and everybody else may do all meanwhile.
pub(crate) fn by_its_handle(rights: FileRights) -> FileAsked {
    FileAsked::to_open(rights, FileShares::ALL, OpenOptions::WAITS)
}
/// Somebody wants to change something. It says what is wrong with the name first, as Windows does, and then that nobody can.
unsafe fn no_change(name: *const u16) -> Win32Error {
    facts_by_name(name).map_or_else(|why| why, |_| Win32Error::ACCESS_DENIED)
}
/// The name goes with this call, also if somebody else has the file open: that one goes on without a name (`delete_rules.json`).
///
/// It has to share the file with everybody who has it open, so a program that lets nobody delete it keeps it there.
unsafe fn goes(name: *const u16, kind: OpenOptions) -> Result<(), Win32Error> {
    let rights = FileRights::DELETE.with(FileRights::TO_ASK);
    let asked = FileAsked::to_open(rights, FileShares::ALL, OpenOptions::WAITS.with(kind));
    let (file, _) = open(name, asked)?;
    let flags = DeleteFlags::GOES.with(DeleteFlags::AT_ONCE);
    let what = GuestVa::new((&raw const flags) as u64);
    let said = sets(file, 64, what, size_of::<DeleteFlags>() as u32);
    let closed = done(carrick_close(file));
    said.and(closed)
}
/// Only in the folder in memory. Everywhere else the last error is 5.
///
/// Citations:
/// - Microsoft Learn: DeleteFileW function
///
/// # Safety
/// The name has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn DeleteFileW(name: *const u16) -> i32 {
    yes(goes(name, OpenOptions::NO_FOLDER))
}
/// An empty folder, and only in the folder in memory. Everywhere else the last error is 5.
///
/// Citations:
/// - Microsoft Learn: RemoveDirectoryW function
///
/// # Safety
/// The name has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn RemoveDirectoryW(name: *const u16) -> i32 {
    yes(goes(name, OpenOptions::A_FOLDER))
}
/// A new folder. It can come only in the folder in memory, and everywhere else the last error is 5.
///
/// Citations:
/// - Microsoft Learn: CreateDirectoryW function
///
/// # Safety
/// The name has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn CreateDirectoryW(name: *const u16, _security: GuestVa) -> i32 {
    let made = open(name, FileAsked::to_make_a_folder());
    yes(made.and_then(|(folder, _)| done(carrick_close(folder))))
}
/// The marks of a file or a folder in the folder in memory. A file that somebody has given the program is only for reading, and whoever says that hears yes.
///
/// Citations:
/// - Microsoft Learn: SetFileAttributesW function
///
/// # Safety
/// The name has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn SetFileAttributesW(name: *const u16, wanted: u32) -> i32 {
    /// `FILE_ATTRIBUTE_NORMAL`. 0 by a handle means that nothing changes, and by a name no mark at all.
    const NO_MARKS: u32 = 0x80;
    let rights = FileRights::WRITE_MARKS.with(FileRights::WAIT);
    let file = match open(name, by_its_handle(rights)) {
        Ok((file, _)) => file,
        Err(Win32Error::ACCESS_DENIED) => {
            return match facts_by_name(name) {
                Ok(facts) if wanted == READ_ONLY && facts.attributes == READ_ONLY => 1,
                _ => yes(Err(no_change(name))),
            };
        }
        Err(why) => return yes(Err(why)),
    };
    // A file that is called a folder stays a file (`time_rules.json`).
    let marks = match wanted & !FOLDER {
        0 => NO_MARKS,
        marks => marks,
    };
    let info = BasicInfo {
        made: FileTime(0),
        read: FileTime(0),
        written: FileTime(0),
        changed: FileTime(0),
        marks,
        unused: 0,
    };
    let what = GuestVa::new((&raw const info) as u64);
    let set = sets(file, 4, what, size_of::<BasicInfo>() as u32);
    let closed = done(carrick_close(file));
    yes(set.and(closed))
}
/// For a pipe: comes back once the other side has read all that is in it. If that side has gone and hasn't, the last error is 109. What is written to a file is in it at once, so nothing waits
/// there. "The file handle must have the GENERIC_WRITE access right", and for a file the right to append is enough (`write_rules.json`).
///
/// Who calls it: libuv, when a program ends its side of a pipe (`pipe_shutdown_thread_proc` in `deps/uv/src/win/pipe.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: FlushFileBuffers function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn FlushFileBuffers(file: NtHandle) -> i32 {
    says(carrick_flush(file))
}
/// The path behind a handle, with the names as they are and not as the program has written them. There are no links. If there is too little room, it says how much it needs and writes nothing.
///
/// Who calls it: libuv, for `fs.realpath.native` (`fs__realpath_handle` in `deps/uv/src/win/fs.c` in Node v26.15.1), and Go's `os.Readlink`, if a link leads to a volume. It knows the path with
/// its drive, and the one without. The device that takes everything has none (`null_device.json`).
///
/// Citations:
/// - Microsoft Learn: GetFinalPathNameByHandleW function
///
/// # Safety
/// There has to be room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn GetFinalPathNameByHandleW(
    file: NtHandle,
    to: *mut u16,
    room: u32,
    flags: u32,
) -> u32 {
    /// `VOLUME_NAME_NONE`. 0 is `VOLUME_NAME_DOS` and `FILE_NAME_NORMALIZED`.
    const WITHOUT_ITS_DRIVE: u32 = 4;
    let before: &[u8] = match flags {
        0 => br"\\?\C:",
        WITHOUT_ITS_DRIVE => b"",
        _ => return or_says(Err(Win32Error::INVALID_FUNCTION), 0),
    };
    let left = u64::from(room).saturating_sub(before.len() as u64 + 1);
    let mut letters = 0;
    let behind = to.wrapping_add(before.len());
    if let Err(why) = done(carrick_tell_path(file, behind, left, &mut letters)) {
        return or_says(Err(why), 0);
    }
    let len = before.len() + letters as usize;
    match fits(len, room) {
        Ok(count) => {
            for (nth, byte) in before.iter().enumerate() {
                gives(to.add(nth), u16::from(*byte))
            }
            gives(to.add(len), 0);
            if flags == 0 {
                // Only this one takes the last error away (`node_spends-path.json`).
                SetLastError(Win32Error::NONE)
            }
            count
        }
        Err(needs) => {
            SetLastError(Win32Error::NOT_ENOUGH_MEMORY);
            needs
        }
    }
}
/// The short name of a file. No file here has one, as on a volume of Windows that makes none. So it's the name as the program has written it, if something is there.
///
/// Who calls it: libuv, for `fs.watch` of a file (`uv_fs_event_start` in `deps/uv/src/win/fs-event.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetShortPathNameW function
///
/// # Safety
/// The name has to end with a zero, and there has to be room for so many letters. Both may be in the same place.
#[no_mangle]
pub unsafe extern "system" fn GetShortPathNameW(name: *const u16, to: *mut u16, room: u32) -> u32 {
    if name.is_null() {
        return or_says(Err(Win32Error::INVALID_PARAMETER), 0);
    }
    if let Err(why) = facts_by_name(name) {
        return or_says(Err(why), 0);
    }
    let len = text(name).len();
    match fits(len, room) {
        Ok(count) => {
            // One by one, and the zero with them.
            for nth in 0..=len {
                gives(to.add(nth), taken(name.add(nth)))
            }
            count
        }
        Err(needs) => needs,
    }
}
/// The path as the program has written it, but each name in the letters that it has in its folder. No file here has a short name, so each is as long as before.
///
/// If there isn't room for all of it, those names are written that have room, as on Windows (`folder_changes.json`). `NUL` stays as it is.
///
/// Who calls it: libuv, for each name that `fs.watch` tells (`deps/uv/src/win/fs-event.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetLongPathNameW function
///
/// # Safety
/// The name has to end with a zero, and there has to be room for so many letters. Both may be in the same place.
#[no_mangle]
pub unsafe extern "system" fn GetLongPathNameW(name: *const u16, to: *mut u16, room: u32) -> u32 {
    if name.is_null() {
        return or_says(Err(Win32Error::INVALID_PARAMETER), 0);
    }
    let device = device_by_name(name, Wants::Attributes);
    let is_the_device = device.is_some();
    let found = device.unwrap_or_else(|| facts_by_name(name).map(|its| its.attributes));
    if let Err(why) = found {
        return or_says(Err(why), 0);
    }
    let len = text(name).len();
    let has_room = |end: usize| fits(end, room).is_ok();
    let mut from = 0;
    // The program's text is looked at anew for each name, because the last one may have been written there.
    loop {
        let mut names = names_in(text(name)).filter(|_| !is_the_device);
        let next = names.find(|at| at.start >= from);
        let end = next.as_ref().map_or(len, |at| at.start);
        for nth in (from..end).filter(|nth| has_room(nth + 1)) {
            gives(to.add(nth), taken(name.add(nth)))
        }
        let Some(at) = next else {
            break;
        };
        let mut real = [0; PATH_ROOM];
        let real = match real_name(text(name).get(..at.end).unwrap_or(&[]), &mut real) {
            Ok(real) => real,
            Err(why) => return or_says(Err(why), 0),
        };
        for (nth, place) in at.clone().enumerate().filter(|_| has_room(at.end)) {
            // Behind `\\?\` a path may be too long for us here, and then it stays as it is.
            let unit = real.get(nth).filter(|_| real.len() == at.len());
            let unit = unit.copied().unwrap_or_else(|| taken(name.add(place)));
            gives(to.add(place), unit)
        }
        from = at.end
    }
    if has_room(len) {
        gives(to.add(len), 0)
    }
    fits(len, room).unwrap_or_else(|needs| needs)
}
/// The last name of this path, as it is in its folder. Nothing if the path has no room there.
unsafe fn real_name<'a>(
    said: &[u16],
    room: &'a mut [u16; PATH_ROOM],
) -> Result<&'a [u16], Win32Error> {
    let (file, _) = with_whole(said, |path| {
        with_spot(path, path.place()?, |below| open_below(below, to_ask()))
    })?;
    let mut len = 0;
    let told = carrick_tell_path(file, room.as_mut_ptr(), room.len() as u64, &mut len);
    done(carrick_close(file))?;
    done(told)?;
    let path = room.get(..len as usize).unwrap_or(&[]);
    Ok(path
        .rsplit(|unit| *unit == u16::from(b'\\'))
        .next()
        .unwrap_or(&[]))
}
/// Where a program may put files for a while: what `TMP`, `TEMP` or `USERPROFILE` says, the first one that is there, or else the folder of Windows.
/// "The function does not verify that the path exists".
///
/// Citations:
/// - Microsoft Learn: GetTempPathW function
///
/// # Safety
/// There has to be room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn GetTempPathW(room: u32, to: *mut u16) -> u32 {
    let mut said = [0u16; PATH_ROOM];
    let mut len = 0;
    for name in [
        windows_text!("TMP"),
        windows_text!("TEMP"),
        windows_text!("USERPROFILE"),
    ] {
        let its = crate::environment::says(crate::text(name.as_ptr()), said.as_mut_ptr(), 260);
        let its = its.map_or(0, |its| its as usize);
        if its > 0 && its < said.len() {
            len = its;
            break;
        }
    }
    if len == 0 {
        for (to, from) in said.iter_mut().zip(br"C:\Windows") {
            *to = (*from).into();
            len += 1
        }
    }
    // A backslash is always at its end. One more there makes no difference.
    said[len.min(PATH_ROOM - 1)] = u16::from(b'\\');
    let said = said.get(..(len + 1).min(PATH_ROOM)).unwrap_or(&[]);
    let its = with_whole(said, |path| {
        let len = path.count();
        Ok(match fits(len, room) {
            Ok(count) => {
                writes(path, len, to);
                count
            }
            Err(needs) => needs,
        })
    });
    or_says(its, 0)
}
