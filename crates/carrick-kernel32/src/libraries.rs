//! Libraries, and functions by their names.
//!
//! Which ones there are our `ntdll` knows, and it loads and frees them. Here are the names that a program says, and the files.
use crate::{
    carrick_tell_priority, environment, files, gives, heap, process, says, text, texts::wide_name,
    SetLastError,
};
use carrick_nt_abi::{GuestVa, LoadedImage, NtHandle, NtStatus, UnicodeString, Win32Error};
use carrick_nt_user::{fits, says_where, Finds, SYSTEM_FOLDER};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_find_library(name: *const u16, units: u64, how: u32) -> GuestVa;
    fn carrick_library_with(at: GuestVa, how: u32) -> GuestVa;
    fn carrick_tell_library(at: GuestVa, to: *mut UnicodeString) -> u32;
    fn carrick_free_library(at: GuestVa) -> u32;
    fn carrick_list_libraries(to: *mut GuestVa, room: u64) -> u64;
    fn carrick_sees_program(process: NtHandle) -> NtStatus;
    fn carrick_find_function(
        module: GuestVa,
        name: *const u8,
        len: u64,
        to: *mut GuestVa,
    ) -> Win32Error;
    fn carrick_load_once_more(
        name: *const u16,
        units: u64,
        to: *mut GuestVa,
        why: *mut Win32Error,
    ) -> u32;
    fn carrick_load_library(
        file: NtHandle,
        path: *const u16,
        units: u64,
        flags: u32,
        says_where: u32,
        listed: *const u16,
        listed_units: u64,
        to: *mut GuestVa,
    ) -> Win32Error;
}
/// Somebody only looks whether a library is there.
const LOOKS: u32 = 0;
/// The flags of `LoadLibraryExW` that only say where to look, from `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR` to `LOAD_LIBRARY_SEARCH_DEFAULT_DIRS`,
/// and `LOAD_WITH_ALTERED_SEARCH_PATH`. They count for what the library needs (`carrick_nt_user::LooksFor`), and change nothing for the library itself.
const WHERE_TO_LOOK: u32 = 0x1f00 | 8;
/// All other flags that Microsoft's page has. Each wants something else than a library that runs.
const NOT_WRITTEN: u32 = 0x1 | 0x2 | 0x10 | 0x20 | 0x40 | 0x80 | 0x2000;

/// Everything that lies in memory. The program is the first one.
unsafe fn images() -> &'static [LoadedImage] {
    let ours = &(*process()).ours;
    #[expect(
        clippy::disallowed_methods,
        reason = "the list is an address and a count, and only the program itself could change it"
    )]
    core::slice::from_raw_parts(
        ours.images.as_u64() as *const LoadedImage,
        ours.images_count as usize,
    )
}
/// A library with this name, if it's there. A name alone finds the one that came first.
unsafe fn by_its_name(name: *const u16, how: u32) -> Option<GuestVa> {
    let name = text(name);
    let its = carrick_find_library(name.as_ptr(), name.len() as u64, how);
    (its != GuestVa::NULL).then_some(its)
}
/// Null, and the reason.
fn no(why: Win32Error) -> GuestVa {
    SetLastError(why);
    GuestVa::NULL
}

/// Where each library of the program begins, as many as there is room for, and how many bytes all of them would need. A length that is no multiple of 8 counts up to the last whole one.
///
/// Who calls it: Node, for the list of libraries in a report (`src/debug_utils.cc` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: EnumProcessModules function
///
/// # Safety
/// There has to be room for as many bytes as it says, or for all libraries, and `needed` has to be there.
#[no_mangle]
pub unsafe extern "system" fn K32EnumProcessModules(
    process: NtHandle,
    to: *mut GuestVa,
    room: u32,
    needed: *mut u32,
) -> i32 {
    const ONE: u64 = size_of::<GuestVa>() as u64;
    let status = carrick_sees_program(process);
    if status == NtStatus::STATUS_SUCCESS {
        let count = carrick_list_libraries(to, u64::from(room) / ONE);
        gives(needed, (count * ONE) as u32);
        1
    } else {
        says(status)
    }
}
/// A library that is there, or the program's own file.
///
/// Citations:
/// - Microsoft Learn: GetModuleHandleW function
///
/// # Safety
/// The name has to be there, or null.
#[no_mangle]
pub unsafe extern "system" fn GetModuleHandleW(name: *const u16) -> GuestVa {
    if name.is_null() {
        return images().first().map_or(GuestVa::NULL, |its| its.base);
    }
    by_its_name(name, LOOKS).unwrap_or_else(|| no(Win32Error::MOD_NOT_FOUND))
}
/// The same, and also the library that has an address. It counts like a load, unless a flag says something else.
///
/// Who calls it: Node's program finds it by its name before its first line.
///
/// Citations:
/// - Microsoft Learn: GetModuleHandleExW function
///
/// # Safety
/// The name has to be there if it's one, and there has to be room for the answer.
#[no_mangle]
pub unsafe extern "system" fn GetModuleHandleExW(
    flags: u32,
    name: *const u16,
    to: *mut GuestVa,
) -> i32 {
    let how = Finds::counts(flags);
    let found = match Finds::of(flags) {
        _ if to.is_null() => Err(Win32Error::INVALID_PARAMETER),
        Err(why) => Err(why),
        Ok(Finds::AnAddress) if name.is_null() => Err(Win32Error::INVALID_PARAMETER),
        Ok(Finds::AnAddress) => {
            let its = carrick_library_with(GuestVa::new(name as u64), how);
            Some(its)
                .filter(|its| *its != GuestVa::NULL)
                .ok_or(Win32Error::MOD_NOT_FOUND)
        }
        Ok(Finds::AName) if name.is_null() => Ok(GetModuleHandleW(name)),
        Ok(Finds::AName) => by_its_name(name, how).ok_or(Win32Error::MOD_NOT_FOUND),
    };
    if !to.is_null() {
        gives(to, found.unwrap_or(GuestVa::NULL))
    }
    match found {
        Ok(_) => 1,
        Err(why) => {
            SetLastError(why);
            0
        }
    }
}
/// The same with a name in the letters of the code page.
///
/// Citations:
/// - Microsoft Learn: GetModuleHandleA function
///
/// # Safety
/// The name has to be there, or null.
#[no_mangle]
pub unsafe extern "system" fn GetModuleHandleA(name: *const u8) -> GuestVa {
    if name.is_null() {
        return GetModuleHandleW(core::ptr::null());
    }
    wide_name(name).map_or_else(
        || no(Win32Error::MOD_NOT_FOUND),
        |name| GetModuleHandleW(name.as_ptr()),
    )
}
/// Citations:
/// - Microsoft Learn: LoadLibraryA function
///
/// # Safety
/// The name has to be there.
#[no_mangle]
pub unsafe extern "system" fn LoadLibraryA(name: *const u8) -> GuestVa {
    if name.is_null() {
        return LoadLibraryW(core::ptr::null());
    }
    wide_name(name).map_or_else(
        || no(Win32Error::MOD_NOT_FOUND),
        |name| LoadLibraryW(name.as_ptr()),
    )
}
/// Citations:
/// - Microsoft Learn: LoadLibraryW function
///
/// # Safety
/// The name has to be there.
#[no_mangle]
pub unsafe extern "system" fn LoadLibraryW(name: *const u16) -> GuestVa {
    LoadLibraryExW(name, NtHandle::NULL, 0)
}
/// A library that is there already only counts once more. Another one is read from its file, comes with those that it needs, and begins after them.
///
/// Who calls it: libuv, for each of Node's addons (`uv_dlopen` in `deps/uv/src/win/dl.c`, Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: LoadLibraryExW function
///
/// # Safety
/// The name has to be there.
#[no_mangle]
pub unsafe extern "system" fn LoadLibraryExW(
    name: *const u16,
    // "This parameter is reserved for future use."
    file: NtHandle,
    flags: u32,
) -> GuestVa {
    let known = WHERE_TO_LOOK | NOT_WRITTEN;
    if name.is_null() || text(name).is_empty() || file != NtHandle::NULL || flags & !known != 0 {
        return no(Win32Error::INVALID_PARAMETER);
    }
    if flags & NOT_WRITTEN != 0 {
        return no(Win32Error::INVALID_FUNCTION);
    }
    let said = text(name);
    let (mut its, mut why) = (GuestVa::NULL, Win32Error::NONE);
    if carrick_load_once_more(said.as_ptr(), said.len() as u64, &mut its, &mut why) != 0 {
        return if why == Win32Error::NONE {
            its
        } else {
            no(why)
        };
    }
    let says_where = says_where(said).into();
    // The library's own function may change the words, or end its thread. So nobody holds them meanwhile.
    let Some(listed) = environment::copies(&b"PATH".map(u16::from)) else {
        return no(Win32Error::NOT_ENOUGH_MEMORY);
    };
    let (words, units) = (listed.at.as_u64() as *const u16, listed.units);
    let loaded = files::with_library(name, |file, path| {
        let (path, len) = (path.as_ptr(), path.len() as u64);
        match carrick_load_library(file, path, len, flags, says_where, words, units, &mut its) {
            Win32Error::NONE => Ok(()),
            why => Err(why),
        }
    });
    heap::back(listed.at);
    match loaded {
        Ok(()) => its,
        Err(why) => no(why),
    }
}
/// The same with a name in the letters of the code page.
///
/// Who calls it: libuv, which looks for some libraries that not every Windows has (`deps/uv/src/win/winapi.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: LoadLibraryExA function
///
/// # Safety
/// The name has to be there.
#[no_mangle]
pub unsafe extern "system" fn LoadLibraryExA(
    name: *const u8,
    file: NtHandle,
    flags: u32,
) -> GuestVa {
    if name.is_null() {
        return LoadLibraryExW(core::ptr::null(), file, flags);
    }
    wide_name(name).map_or_else(
        || no(Win32Error::MOD_NOT_FOUND),
        |name| LoadLibraryExW(name.as_ptr(), file, flags),
    )
}
/// One load less. A library from the start stays, and hears a yes too. Any other one goes with its last load, if nobody else needs it.
///
/// Citations:
/// - Microsoft Learn: FreeLibrary function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn FreeLibrary(library: GuestVa) -> i32 {
    if library == GuestVa::NULL || carrick_free_library(library) == 0 {
        SetLastError(Win32Error::MOD_NOT_FOUND);
        return 0;
    }
    1
}
/// Where a function is. Null, and the last error, if this library hasn't got it.
///
/// "If this parameter is an ordinal value, it must be in the low-order word; the high-order word must be zero." Our functions have other numbers
/// than Windows', so no number is right there. The numbers in somebody else's file are.
///
/// If the library only says that another one has it, it's looked for there. That one has to be there already.
///
/// Citations:
/// - Microsoft Learn: GetProcAddress function
///
/// # Safety
/// The name has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetProcAddress(module: GuestVa, name: *const u8) -> GuestVa {
    let mut len = 0;
    // A number isn't a place, and has no letters.
    if u16::try_from(name as u64).is_err() {
        while *name.add(len) != 0 {
            len += 1;
        }
    }
    let mut at = GuestVa::NULL;
    match carrick_find_function(module, name, len as u64, &mut at) {
        Win32Error::NONE => at,
        why => no(why),
    }
}

/// Where Windows' own libraries lie. Programs look there and nowhere else, so that nobody can give them another one.
///
/// Citations:
/// - Microsoft Learn: GetSystemDirectoryW function
///
/// # Safety
/// There has to be room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn GetSystemDirectoryW(to: *mut u16, room: u32) -> u32 {
    tells(SYSTEM_FOLDER.iter().map(|byte| u16::from(*byte)), to, room)
}
/// The same in the letters of a code page. All of them are the same there.
///
/// Citations:
/// - Microsoft Learn: GetSystemDirectoryA function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn GetSystemDirectoryA(to: *mut u8, room: u32) -> u32 {
    tells(SYSTEM_FOLDER.iter().copied(), to, room)
}
pub(crate) unsafe fn tells<T: Copy + Default>(
    text: impl ExactSizeIterator<Item = T>,
    to: *mut T,
    room: u32,
) -> u32 {
    match fits(text.len(), room) {
        Ok(len) => {
            copies(text, to);
            len
        }
        Err(needs) => needs,
    }
}
/// And a zero behind it.
unsafe fn copies<T: Copy + Default>(text: impl Iterator<Item = T>, to: *mut T) {
    let mut len = 0;
    for letter in text {
        gives(to.add(len), letter);
        len += 1;
    }
    gives(to.add(len), T::default())
}
/// The path of the program's own file, or of a library's. If there is no room for all of it, the program gets its beginning, and hears so.
///
/// Who calls it: Node, for each library in a report (`src/debug_utils.cc` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetModuleFileNameW function
///
/// # Safety
/// There has to be room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn GetModuleFileNameW(module: GuestVa, to: *mut u16, room: u32) -> u32 {
    let module = if module == GuestVa::NULL {
        images().first().map_or(module, |its| its.base)
    } else {
        module
    };
    let mut its = UnicodeString::empty();
    if carrick_tell_library(module, &mut its) == 0 {
        // A text without a letter, as on Windows. Without room nobody has asked.
        if room > 0 {
            gives(to, 0)
        }
        SetLastError(Win32Error::MOD_NOT_FOUND);
        return 0;
    }
    #[expect(clippy::disallowed_methods, reason = "it is an address and a length")]
    let path = core::slice::from_raw_parts(
        its.buffer.as_u64() as *const u16,
        usize::from(its.length) / size_of::<u16>(),
    );
    let letters = path.iter().copied();
    if let Ok(len) = fits(path.len(), room) {
        copies(letters, to);
        SetLastError(Win32Error::NONE);
        return len;
    }
    if let Some(short) = room.checked_sub(1) {
        copies(letters.take(short as usize), to)
    }
    SetLastError(Win32Error::INSUFFICIENT_BUFFER);
    room
}
/// The name of a program's own file, without its folder, as far as there is room for it. Only a name that ends before the room does has a 0 behind it, and the last error stays as it was
/// (`child_ends.json`).
///
/// **It's the same for each program that this one can ask about:** a program starts only its own file, and has handles only of itself and of those that come from the same one.
///
/// Who calls it: libuv, for `process.kill` with `SIGQUIT` (`uv__kill` in `deps/uv/src/win/process.c` in Node v26.15.1). It says bytes where letters are meant, so nobody looks at more room than the name
/// needs.
///
/// Citations:
/// - Microsoft Learn: GetModuleBaseNameW function
///
/// # Safety
/// There has to be room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn K32GetModuleBaseNameW(
    process: NtHandle,
    module: GuestVa,
    to: *mut u16,
    room: u32,
) -> u32 {
    // Whoever may ask how urgent it is may ask for its name: the right is the same.
    let mut its = 0;
    let status = if module.is_null() {
        carrick_tell_priority(process, &mut its)
    } else {
        NtStatus::STATUS_NOT_IMPLEMENTED
    };
    let its = images().first().map_or(GuestVa::NULL, |its| its.base);
    let mut path = UnicodeString::empty();
    if says(status) == 0 || carrick_tell_library(its, &mut path) == 0 {
        return 0;
    }
    #[expect(clippy::disallowed_methods, reason = "it is an address and a length")]
    let path = core::slice::from_raw_parts(
        path.buffer.as_u64() as *const u16,
        usize::from(path.length) / size_of::<u16>(),
    );
    let folder = path.iter().rposition(|&its| its == u16::from(b'\\'));
    let name = path.iter().skip(folder.map_or(0, |at| at + 1)).copied();
    // The 0 behind it goes there too if there is room.
    let mut len = 0;
    for (at, letter) in name.chain([0]).take(room as usize).enumerate() {
        gives(to.add(at), letter);
        len += u32::from(letter != 0)
    }
    len
}
