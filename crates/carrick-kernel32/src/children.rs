//! How a program starts another one. What Windows says is in `start_rules.json` and `child_rules.json`, and `carrick_nt_user` has the rules.
//!
//! **The new program is always the caller's own file.** Our loader has put the list of its parts into its memory, and here it comes back with what
//! the new program is told. The kernel reads that as it reads the list of a program that the host starts. It believes none of it, and takes the
//! bytes of the parts from the caller's own image.
use crate::{
    carrick_allocate, carrick_free, carrick_tell_process, carrick_tell_thread,
    files::{done, finds_folder, is_a_folder, with_whole, writes, yes, PATH_ROOM},
    gives,
    go_asks::{FreeEnvironmentStringsW, GetEnvironmentStringsW, GOES, NEW, READ_WRITE},
    process, taken, text,
};
use carrick_nt_abi::{
    GoesAlong, GuestVa, NewProgram, NtHandle, NtStatus, OurParameters, Win32Error,
};
use carrick_nt_payload::{told_at, Image};
use carrick_nt_user::{
    environment_len, is_same_name, Attribute, AttributesHead, Block, HandlesAt, Inherits, Line,
    Standard, StartFlags, StartupInfo, Told,
};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_start_program(
        asks: *const NewProgram,
        suspended: u32,
        to: *mut [NtHandle; 2],
    ) -> NtStatus;
}

/// `PROCESS_INFORMATION`.
///
/// Bare: the numbers of the two.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Started {
    process: NtHandle,
    thread: NtHandle,
    process_id: u32,
    thread_id: u32,
}

/// The attributes behind the head of a list.
///
/// # Safety
/// The list has room for as many as its head says.
unsafe fn attributes<'a>(
    list: *mut AttributesHead,
) -> (&'a mut AttributesHead, &'a mut [Attribute]) {
    let head = &mut *list;
    let first = list.add(1).cast();
    #[expect(
        clippy::disallowed_methods,
        reason = "the program's list is an address, and its head has the count"
    )]
    let all = core::slice::from_raw_parts_mut(first, head.room());
    (head, all)
}
/// Makes a list for so many attributes. Without room for it the program hears how much it needs, and that this is an error.
///
/// Citations:
/// - Microsoft Learn: InitializeProcThreadAttributeList function
///
/// # Safety
/// There has to be room for as many bytes as `len` says.
#[no_mangle]
pub unsafe extern "system" fn InitializeProcThreadAttributeList(
    list: *mut AttributesHead,
    count: u32,
    flags: u32,
    len: *mut u64,
) -> i32 {
    let its = || {
        if flags != 0 {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        let needs = AttributesHead::len(count).ok_or(Win32Error::INVALID_PARAMETER)? as u64;
        let there = taken(len);
        gives(len, needs);
        if list.is_null() || there < needs {
            return Err(Win32Error::INSUFFICIENT_BUFFER);
        }
        gives(list, AttributesHead::new(count));
        Ok(())
    };
    yes(its())
}
/// Puts an attribute into a list. There is only the one that says which handles go along. Its value stays where the program has it.
///
/// Citations:
/// - Microsoft Learn: UpdateProcThreadAttribute function
///
/// # Safety
/// The list has to be one.
#[no_mangle]
pub unsafe extern "system" fn UpdateProcThreadAttribute(
    list: *mut AttributesHead,
    flags: u32,
    which: u64,
    value: GuestVa,
    len: u64,
    before: GuestVa,
    returned: GuestVa,
) -> i32 {
    let its = || {
        // "This parameter is reserved and must be zero", and both of the others "must be NULL".
        if flags != 0 || !before.is_null() || !returned.is_null() {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        let (head, all) = attributes(list);
        let (place, attribute) = head.takes(all, which, value, len)?;
        if let Some(to) = all.get_mut(place) {
            *to = attribute
        }
        Ok(())
    };
    yes(its())
}
/// A list has nothing but the program's own memory, so nothing has to go.
///
/// Citations:
/// - Microsoft Learn: DeleteProcThreadAttributeList function
#[no_mangle]
pub extern "system" fn DeleteProcThreadAttributeList(_list: GuestVa) {}

/// Starts the program's own file once more, as a program of its own. It comes back when the new one has been loaded, or can't be.
///
/// Citations:
/// - Microsoft Learn: CreateProcessW function
///
/// # Safety
/// Each text has to end with a zero, the environment with two, and the rest has to be there.
#[no_mangle]
pub unsafe extern "system" fn CreateProcessW(
    name: *const u16,
    line: *const u16,
    process_security: GuestVa,
    thread_security: GuestVa,
    inherits: i32,
    flags: u32,
    environment: *const u16,
    folder: *const u16,
    info: *const StartupInfo,
    to: *mut Started,
) -> i32 {
    let its = || {
        let flags = StartFlags::of(flags)?;
        // Without a name the line says which file it is, in several ways. Nobody on our way asks for that.
        if name.is_null() || !process_security.is_null() || !thread_security.is_null() {
            return Err(Win32Error::INVALID_FUNCTION);
        }
        let inherits = if inherits == 0 {
            Inherits::Nothing
        } else {
            Inherits::Marked
        };
        let info = read(info, flags);
        let (standard, along) = tells_handles(&info, flags, inherits)?;
        let name = text(name);
        let line = Line::of(if line.is_null() { &[] } else { text(line) }, name)?;
        // The folder first: if both are wrong, that is what Windows says (`other_files.json`).
        let mut room = [0; PATH_ROOM];
        let folder = finds_folder(folder, &mut room)?;
        let mut path = [0; PATH_ROOM];
        let path = finds_itself(name, &mut path)?;
        let environment = Environment::of(environment, flags)?;
        // Windows makes copies of the caller's three then. Nobody on our way asks for that.
        let standard = standard.ok_or(Win32Error::INVALID_FUNCTION)?;
        let block = block(&info);
        let started = starts(
            |ours| Told {
                path,
                command_line: line,
                folder,
                environment: environment.units(),
                block,
                ours: OurParameters {
                    start: info.starts_like(),
                    ..ours
                },
            },
            standard,
            (along, flags),
        )?;
        gives(to, started);
        Ok(())
    };
    yes(its())
}
/// Behind the short one there may be no memory.
unsafe fn read(info: *const StartupInfo, flags: StartFlags) -> StartupInfo {
    let mut its = StartupInfo::default();
    let len = if flags.has_attributes() {
        size_of::<StartupInfo>()
    } else {
        StartupInfo::WITHOUT_LIST
    };
    for nth in 0..len / size_of::<u64>() {
        let word = taken(info.cast::<u64>().add(nth));
        (&raw mut its).cast::<u64>().add(nth).write(word)
    }
    its
}
/// What the caller gives to the new program's C library. It's never longer than its count can say.
unsafe fn block<'a>(info: &StartupInfo) -> Block<'a> {
    if info.reserved_2.is_null() || info.reserved_len == 0 {
        return Block::NONE;
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "the program's block is an address and a count"
    )]
    let bytes = core::slice::from_raw_parts(
        info.reserved_2.as_u64() as *const u8,
        info.reserved_len.into(),
    );
    Block::of(bytes).unwrap_or(Block::NONE)
}
/// What the new program is told of its handles, and which things go along. `None` if it should have copies of the caller's.
unsafe fn tells_handles(
    its: &StartupInfo,
    flags: StartFlags,
    inherits: Inherits,
) -> Result<(Option<Standard>, GoesAlong), Win32Error> {
    let own = &(*process()).ours;
    let own = Standard {
        input: own.standard_input,
        output: own.standard_output,
        error: own.standard_error,
    };
    let standard = its.standard(flags, inherits, own)?;
    let only = if its.attributes.is_null() {
        None
    } else {
        let (head, all) = attributes(its.attributes.as_u64() as *mut AttributesHead);
        head.handles(all)
    };
    let along = match (only, inherits) {
        (None, Inherits::Nothing) => GoesAlong::NOTHING,
        (None, Inherits::Marked) => GoesAlong::MARKED,
        (Some(HandlesAt { at, count }), Inherits::Marked) => GoesAlong::only(at, count),
        (Some(_), Inherits::Nothing) => return Err(Win32Error::INVALID_PARAMETER),
    };
    Ok((standard, along))
}
/// The whole path under which the new program will know itself. It's the caller's own file, in whatever letters the caller has said it. Any other
/// file can't be started yet, and the error is that of Windows for a file that isn't a program.
#[inline(never)]
unsafe fn finds_itself<'r>(
    name: &[u16],
    to: &'r mut [u16; PATH_ROOM],
) -> Result<&'r [u16], Win32Error> {
    let len = with_whole(name, |path| {
        let len = path.count();
        if len < PATH_ROOM {
            writes(path, len, to.as_mut_ptr());
            let own = text((*process()).image_path_name.buffer.as_u64() as *const u16);
            let its = path.units_backwards();
            if is_same_name(its, own.iter().rev().copied()) {
                return Ok(len);
            }
        }
        Err(if is_a_folder(path)? {
            Win32Error::ACCESS_DENIED
        } else {
            Win32Error::BAD_EXE_FORMAT
        })
    })?;
    Ok(to.get(..len).unwrap_or(&[]))
}

/// The variables of the new program: those that the caller gives, or a copy of its own.
struct Environment {
    at: *const u16,
    len: usize,
    is_a_copy: bool,
}
impl Environment {
    /// # Safety
    /// It has to be there, up to its last zero.
    unsafe fn of(given: *const u16, flags: StartFlags) -> Result<Environment, Win32Error> {
        let is_a_copy = given.is_null();
        if !is_a_copy && !flags.environment_is_wide() {
            return Err(Win32Error::INVALID_FUNCTION);
        }
        let at = if is_a_copy {
            GetEnvironmentStringsW().cast_const()
        } else {
            given
        };
        if at.is_null() {
            return Err(Win32Error::NOT_ENOUGH_MEMORY);
        }
        // From here on the copy goes back in any case.
        let mut its = Environment {
            at,
            len: 0,
            is_a_copy,
        };
        its.len = environment_len((0..).map(|nth| taken(at.add(nth))))?;
        Ok(its)
    }
    /// Bare: UTF-16, with every zero.
    fn units(&self) -> &[u16] {
        if self.len == 0 {
            // Nobody has read a second zero there.
            return &[0, 0];
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "a program's environment is an address, and its end has been found"
        )]
        // SAFETY: whoever has made this says that so many are there, and they have been read.
        unsafe {
            core::slice::from_raw_parts(self.at, self.len)
        }
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        if self.is_a_copy {
            // SAFETY: it's our own copy, and nobody has it any more.
            unsafe { FreeEnvironmentStringsW(GuestVa(self.at as u64)) };
        }
    }
}

/// Some memory for as long as the call takes.
struct Room {
    at: GuestVa,
    len: usize,
}
impl Room {
    unsafe fn new(len: usize) -> Result<Room, Win32Error> {
        let mut at = GuestVa::NULL;
        let how = READ_WRITE.as_u32();
        done(carrick_allocate(
            GuestVa::NULL,
            len as u64,
            NEW,
            how,
            &mut at,
        ))?;
        Ok(Room { at, len })
    }
    /// Bare: new memory, all of it zeros.
    fn bytes(&mut self) -> &mut [u8] {
        #[expect(clippy::disallowed_methods, reason = "the kernel gives an address")]
        // SAFETY: it's new, and nobody else knows it.
        unsafe {
            core::slice::from_raw_parts_mut(self.at.as_u64() as *mut u8, self.len)
        }
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        // SAFETY: nobody else knows it.
        unsafe { carrick_free(self.at, 0, GOES) };
    }
}
/// Puts the list of the caller's parts together with the one part that only the new program has, and gives both to the kernel.
#[inline(never)]
unsafe fn starts<'a>(
    told: impl FnOnce(OurParameters) -> Told<'a>,
    standard: Standard,
    (along, flags): (GoesAlong, StartFlags),
) -> Result<Started, Win32Error> {
    const NO_ROOM: Win32Error = Win32Error::NOT_ENOUGH_MEMORY;
    let own = process();
    let mut ours = (*own).ours;
    ours.standard_input = standard.input;
    ours.standard_output = standard.output;
    ours.standard_error = standard.error;
    #[expect(
        clippy::disallowed_methods,
        reason = "our loader has written where the list is"
    )]
    let list = core::slice::from_raw_parts(ours.list.as_u64() as *const u8, ours.list_len as usize);
    let image = Image::read(list).ok_or(Win32Error::BAD_EXE_FORMAT)?;
    let told = told(ours);
    let len = told.room().ok_or(NO_ROOM)?;
    let mut words = Room::new(len)?;
    // The new program has it where the caller has its own.
    let at = GuestVa(own as u64);
    told.write(at, words.bytes()).ok_or(NO_ROOM)?;
    let all = image.len_with(words.bytes()).ok_or(NO_ROOM)?;
    let mut payload = Room::new(all)?;
    let one = told_at(at.as_u64(), len).ok_or(NO_ROOM)?;
    image
        .write_with(one, words.bytes(), payload.bytes())
        .ok_or(NO_ROOM)?;
    let asks = NewProgram {
        payload: payload.at,
        len: all as u64,
        along,
    };
    let mut handles = [NtHandle::NULL; 2];
    done(carrick_start_program(
        &asks,
        flags.comes_suspended().into(),
        &mut handles,
    ))?;
    let [process, thread] = handles;
    let (mut its, mut threads) = ([0; 2], [0; 2]);
    done(carrick_tell_process(process, &mut its))?;
    done(carrick_tell_thread(thread, &mut threads))?;
    Ok(Started {
        process,
        thread,
        process_id: its[1],
        thread_id: threads[1],
    })
}
