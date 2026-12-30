//! Libraries, and functions by their names.
//!
//! **All libraries are there from the program's beginning and stay to its end:** ours, and those that a file names. So nobody loads one or takes one
//! away, and this only looks for it.
use crate::{
    gives, process, text,
    texts::{wide_name, NAME},
    SetLastError,
};
use carrick_nt_abi::{GuestVa, Image, LoadedImage, NtHandle, UnicodeString, Win32Error};
use carrick_nt_user::{fits, in_folder, is_a_set, means, Called, Finds, Library, BEHIND_THE_SETS};

/// "C:\Windows\system32", as Windows writes it itself (`library_names.json`).
const SYSTEM_FOLDER: &[u8] = br"C:\Windows\system32";
const KERNEL32: [u16; 12] = wide("kernel32.dll");
const KERNELBASE: [u16; BEHIND_THE_SETS.len()] = wide(BEHIND_THE_SETS);
const fn wide<const LEN: usize>(text: &str) -> [u16; LEN] {
    let mut name = [0; LEN];
    let mut at = 0;
    while at < LEN {
        name[at] = text.as_bytes()[at] as u16;
        at += 1
    }
    name
}
/// The flags of `LoadLibraryExW` that only say where to look, from `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR` to `LOAD_LIBRARY_SEARCH_DEFAULT_DIRS`,
/// and `LOAD_WITH_ALTERED_SEARCH_PATH`. All that there is lies in one place here.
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
/// The same is true of it.
unsafe fn path(its: &UnicodeString) -> &'static [u16] {
    if its.buffer == GuestVa::NULL {
        return &[];
    }
    #[expect(clippy::disallowed_methods, reason = "it is an address and a length")]
    core::slice::from_raw_parts(
        its.buffer.as_u64() as *const u16,
        usize::from(its.length) / size_of::<u16>(),
    )
}
/// What it offers to others.
unsafe fn library(its: &LoadedImage) -> Library<'static> {
    #[expect(
        clippy::disallowed_methods,
        reason = "an image is an address and a length"
    )]
    let bytes = core::slice::from_raw_parts(its.base.as_u64() as *const u8, its.len as usize);
    Library::new(
        Image::in_memory(bytes),
        its.exports,
        its.exports_len,
        its.numbers,
    )
}
unsafe fn by_its_name(name: *const u16) -> Option<GuestVa> {
    with_the_name(text(name)).map(|its| its.base)
}
unsafe fn with_the_name(name: &[u16]) -> Option<&'static LoadedImage> {
    let wanted = if is_a_set(name) { &KERNELBASE } else { name };
    let its = images().iter().find(|its| means(wanted, path(&its.path)))?;
    // `kernel32.dll` isn't in that folder, says the Windows of our recordings, and nobody has asked where it is (`more_answers.json`).
    let is_elsewhere =
        in_folder(name, SYSTEM_FOLDER).is_some() && means(&KERNEL32, path(&its.path));
    (!is_elsewhere).then_some(its)
}
/// Null, and the reason.
fn no(why: Win32Error) -> GuestVa {
    SetLastError(why);
    GuestVa::NULL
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
    by_its_name(name).unwrap_or_else(|| no(Win32Error::MOD_NOT_FOUND))
}
/// The same, and also the library that has an address. How long a library stays, which two of the flags are about, doesn't matter here: all of them stay.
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
    let found = match Finds::of(flags) {
        _ if to.is_null() => Err(Win32Error::INVALID_PARAMETER),
        Err(why) => Err(why),
        Ok(Finds::AnAddress) if name.is_null() => Err(Win32Error::INVALID_PARAMETER),
        Ok(Finds::AnAddress) => {
            let at = name as u64;
            let has_it = |its: &&LoadedImage| {
                let into = at.checked_sub(its.base.as_u64());
                into.is_some_and(|into| into < its.len.into())
            };
            let its = images().iter().find(has_it).map(|its| its.base);
            its.ok_or(Win32Error::MOD_NOT_FOUND)
        }
        Ok(Finds::AName) if name.is_null() => Ok(GetModuleHandleW(name)),
        Ok(Finds::AName) => by_its_name(name).ok_or(Win32Error::MOD_NOT_FOUND),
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
    by_its_name(name).unwrap_or_else(|| no(Win32Error::MOD_NOT_FOUND))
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
/// Says yes for each library that is there. It stays.
///
/// Citations:
/// - Microsoft Learn: FreeLibrary function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn FreeLibrary(library: GuestVa) -> i32 {
    let is_there = images().iter().any(|its| its.base == library);
    if library == GuestVa::NULL || !is_there {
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
    // Without a library, it's about the program's own file.
    let mut all = images().iter();
    let its = if module == GuestVa::NULL {
        all.next()
    } else {
        all.find(|its| its.base == module)
    };
    let Some(its) = its else {
        return no(Win32Error::MOD_NOT_FOUND);
    };
    let wanted = match u16::try_from(name as u64) {
        Ok(number) => Called::Number(number),
        Err(_) => {
            let mut len = 0;
            while *name.add(len) != 0 {
                len += 1;
            }
            #[expect(
                clippy::disallowed_methods,
                reason = "a program's text is an address, and ends with a null"
            )]
            Called::Name(core::slice::from_raw_parts(name, len))
        }
    };
    let found = library(its).follows(its, wanted, |name| {
        let mut wide = [0; NAME];
        let to = wide.get_mut(..name.len())?;
        for (to, letter) in to.iter_mut().zip(name) {
            *to = u16::from(*letter)
        }
        let its = with_the_name(to)?;
        Some((its, library(its)))
    });
    match found {
        Ok((its, at)) => {
            let place = its.base.checked_add(at.0.into());
            place.unwrap_or_else(|| no(Win32Error::PROC_NOT_FOUND))
        }
        Err(why) => no(why),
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
/// The path of the program's own file. If there is no room for all of it, the program gets its beginning, and hears so.
///
/// Citations:
/// - Microsoft Learn: GetModuleFileNameW function
///
/// # Safety
/// There has to be room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn GetModuleFileNameW(module: GuestVa, to: *mut u16, room: u32) -> u32 {
    let its = images().iter().position(|its| its.base == module);
    if module != GuestVa::NULL && its != Some(0) {
        // Nobody has asked Windows what the paths of its libraries are.
        SetLastError(if its.is_some() {
            Win32Error::INVALID_FUNCTION
        } else {
            Win32Error::MOD_NOT_FOUND
        });
        return 0;
    }
    let path = text((*process()).image_path_name.buffer.as_u64() as *const u16);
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
