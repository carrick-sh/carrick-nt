//! What libuv and Node call as they start (`deps/uv/src/win` and `src/node_main.cc` in Node v26.15.1). `first_calls.json` and `version_plain.json` have what Windows
//! says.
use crate::{process, texts::WideCharToMultiByte, GetCommandLineW, SetLastError};
use carrick_nt_abi::{GuestVa, NtHandle, StartupInfo, VersionWanted};
use carrick_nt_user::{hides, is_a_code_page, is_wanted, shows, Shared64, Word};

/// Whether this Windows is as the program wants it.
///
/// Citations:
/// - Microsoft Learn: VerifyVersionInfoW function
///
/// # Safety
/// The record has to be there.
#[no_mangle]
pub unsafe extern "system" fn VerifyVersionInfoW(
    wanted: *const VersionWanted,
    fields: u32,
    mask: u64,
) -> i32 {
    match is_wanted(&crate::taken(wanted), fields, mask) {
        Ok(()) => 1,
        Err(why) => {
            SetLastError(why);
            0
        }
    }
}

/// The name of the desktop, and the word in the reserved field. Nobody gives us either.
static NOTHING: u16 = 0;
/// How the program was started, as its maker has said it. The block for its C library lies where the program was told everything else.
///
/// Citations:
/// - Microsoft Learn: GetStartupInfoW function, STARTUPINFOW structure
///
/// # Safety
/// There has to be room for the record.
#[no_mangle]
pub unsafe extern "system" fn GetStartupInfoW(to: *mut StartupInfo) {
    let process = process();
    let ours = &(*process).ours;
    let text = GuestVa::new(&raw const NOTHING as u64);
    // Without the flag these fields mean something else, and the program's own three aren't there (`start_info.json`).
    let handles = if ours.start.flags & StartupInfo::HAS_HANDLES == 0 {
        [NtHandle::NULL; 3]
    } else {
        [
            ours.standard_input,
            ours.standard_output,
            ours.standard_error,
        ]
    };
    let [standard_input, standard_output, standard_error] = handles;
    crate::gives(
        to,
        StartupInfo {
            len: size_of::<StartupInfo>() as u32,
            reserved: text,
            desktop: text,
            // Nobody gives a new program another one here.
            title: (*process).image_path_name.buffer,
            window: ours.start.window,
            flags: ours.start.flags,
            show: ours.start.show,
            more_len: ours.start.block_len,
            more: ours.start.block,
            standard_input,
            standard_output,
            standard_error,
        },
    )
}

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_give_random(to: *mut [u64; 2]);
}
/// The command line for functions that want bytes. The first one that asks makes it, and it stays.
///
/// Who calls it: the start of Microsoft's C library in Node's program.
///
/// Citations:
/// - Microsoft Learn: GetCommandLineA function
///
/// # Safety
/// It needs nothing.
#[no_mangle]
pub unsafe extern "system" fn GetCommandLineA() -> *const u8 {
    static ITS: Shared64 = Shared64::new(0);
    /// `CP_ACP`.
    const OF_THE_SYSTEM: u32 = 0;
    let before = ITS.now();
    if before != 0 {
        return before as *const u8;
    }
    let wide = GetCommandLineW();
    let into = |to: *mut u8, room| {
        let (instead, was) = (GuestVa::NULL, core::ptr::null_mut());
        WideCharToMultiByte(OF_THE_SYSTEM, 0, wide, -1, to, room, instead, was)
    };
    let error = crate::GetLastError();
    let len = into(core::ptr::null_mut(), 0);
    let bytes = u64::try_from(len).unwrap_or(0);
    let heap = crate::heap::GetProcessHeap();
    let to = crate::heap::HeapAlloc(heap, 0, bytes).as_u64() as *mut u8;
    if to.is_null() || into(to, len) != len {
        return core::ptr::null();
    }
    SetLastError(error);
    match ITS.goes(0, to as u64) {
        Ok(()) => to,
        // Another thread was faster, and all have to see the same one.
        Err(other) => {
            crate::heap::HeapFree(heap, 0, GuestVa::new(to as u64));
            other as *const u8
        }
    }
}
/// Whether Windows knows this code page. **That doesn't say that ours can use it:** `WideCharToMultiByte` knows only one.
///
/// Who calls it: the start of Microsoft's C library in Node's program.
///
/// Citations:
/// - Microsoft Learn: IsValidCodePage function
#[no_mangle]
pub extern "system" fn IsValidCodePage(page: u32) -> i32 {
    is_a_code_page(page).into()
}
/// An empty list: `SLIST_HEADER`, which is two words.
///
/// Who calls it: the start of Microsoft's C library in Node's program.
///
/// Citations:
/// - Microsoft Learn: InitializeSListHead function
///
/// # Safety
/// There has to be room for it.
#[no_mangle]
pub unsafe extern "system" fn InitializeSListHead(to: *mut [u64; 2]) {
    to.write([0; 2])
}
/// What our pointers are hidden with. It's another one in each program, and the same for as long as the program runs.
fn secret() -> u64 {
    static ITS: Shared64 = Shared64::new(0);
    let before = ITS.now();
    if before != 0 {
        return before;
    }
    let mut random = [0; 2];
    // SAFETY: it's on our stack.
    unsafe { carrick_give_random(&mut random) }
    // It isn't 0, so nobody asks again.
    let mine = random[0] | 1;
    match ITS.goes(0, mine) {
        Ok(()) => mine,
        Err(other) => other,
    }
}
/// Hides a pointer, so that nobody who overwrites it can choose where it leads.
///
/// Who calls it: the start of Microsoft's C library in Node's program.
///
/// Citations:
/// - Microsoft Learn: EncodePointer function
#[no_mangle]
pub extern "system" fn EncodePointer(its: GuestVa) -> GuestVa {
    hides(its, secret())
}
/// The pointer that somebody has hidden.
///
/// Who calls it: as above.
///
/// Citations:
/// - Microsoft Learn: DecodePointer function
#[no_mangle]
pub extern "system" fn DecodePointer(its: GuestVa) -> GuestVa {
    shows(its, secret())
}
