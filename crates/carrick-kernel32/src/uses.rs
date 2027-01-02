//! What Node's program asks for a date and for its own use of the machine: the time zone, the user's country, memory and time.
use crate::{gives, says, taken, time, GetSystemInfo, SetLastError};
use carrick_nt_abi::{
    GuestVa, IoCounters, MemoryCounters, MoreMemoryCounters, NamedTimeZone, NtHandle, NtStatus,
    ProcessUse, SystemInfo, SystemTime, TimeZone, Win32Error,
};
use carrick_nt_user::{
    file_time, has_room, letters_of_place, memory_counters, milliseconds, place_of_user,
    system_time, time_there, Chain, Shared64,
};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_tell_use(to: GuestVa) -> NtStatus;
}
/// What this process has used until now. Nobody can ask about another one yet.
unsafe fn used(process: NtHandle) -> Result<ProcessUse, NtStatus> {
    if process != NtHandle::CURRENT_PROCESS {
        return Err(NtStatus::STATUS_INVALID_HANDLE);
    }
    let mut its = ProcessUse::default();
    match carrick_tell_use(GuestVa::new(&raw mut its as u64)) {
        NtStatus::STATUS_SUCCESS => Ok(its),
        why => Err(why),
    }
}

/// How much memory the program has.
///
/// Who calls it: libuv, for `process.memoryUsage()` and `process.resourceUsage()` (`uv_resident_set_memory` and `uv_getrusage` in `deps/uv/src/win/util.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetProcessMemoryInfo function, PROCESS_MEMORY_COUNTERS structure
///
/// # Safety
/// There has to be room for so many bytes.
#[no_mangle]
pub unsafe extern "system" fn K32GetProcessMemoryInfo(
    process: NtHandle,
    to: *mut MoreMemoryCounters,
    room: u32,
) -> i32 {
    const LEN: u32 = size_of::<MemoryCounters>() as u32;
    const MORE: u32 = size_of::<MoreMemoryCounters>() as u32;
    if room < LEN {
        SetLastError(Win32Error::INSUFFICIENT_BUFFER);
        return 0;
    }
    let mut all = match used(process) {
        Ok(used) => memory_counters(&used),
        Err(why) => return says(why),
    };
    if room < MORE {
        all.its.len = LEN;
        gives(to.cast(), all.its)
    } else {
        all.its.len = MORE;
        gives(to, all)
    }
    1
}
/// What the program has read and written. Nobody counts its other calls to files here.
///
/// Who calls it: libuv, for `process.cpuUsage()` and `process.resourceUsage()` (`uv_getrusage` in the same file). If it fails, so do those
/// two. Node's own tests want them (`test-process-cpuUsage.js`, `test-resource-usage.js`).
///
/// Citations:
/// - Microsoft Learn: GetProcessIoCounters function, IO_COUNTERS structure
///
/// # Safety
/// The place for the answer has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetProcessIoCounters(process: NtHandle, to: *mut IoCounters) -> i32 {
    let its = match used(process) {
        Ok(its) => its,
        Err(why) => return says(why),
    };
    let its = IoCounters {
        reads: its.reads,
        writes: its.writes,
        others: 0,
        read: its.read,
        written: its.written,
        moved_otherwise: 0,
    };
    gives(to, its);
    1
}

/// As [`GetTimeZoneInformation`](crate::go_asks::GetTimeZoneInformation), with the zone's name in the registry.
///
/// Who calls it: ICU, for the first date that a program shows (`uprv_detectWindowsTimeZone` in `deps/icu-small/source/common/wintz.cpp` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetDynamicTimeZoneInformation function
///
/// # Safety
/// The place for the answer has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetDynamicTimeZoneInformation(to: *mut NamedTimeZone) -> u32 {
    gives(to, NamedTimeZone::UTC);
    SetLastError(Win32Error::NONE);
    // "TIME_ZONE_ID_UNKNOWN": the zone has no summer.
    0
}
/// The user's country. Nobody has said one.
///
/// Who calls it: ICU, in the same function.
///
/// Citations:
/// - Microsoft Learn: GetUserGeoID function
#[no_mangle]
pub extern "system" fn GetUserGeoID(kind: u32) -> i32 {
    /// `GEOID_NOT_AVAILABLE`.
    const NOWHERE: i32 = -1;
    place_of_user(kind).unwrap_or(NOWHERE)
}
/// The two letters of a country.
///
/// Who calls it: ICU, in the same function.
///
/// Citations:
/// - Microsoft Learn: GetGeoInfoW function
///
/// # Safety
/// There has to be room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn GetGeoInfoW(
    place: i32,
    kind: u32,
    to: *mut u16,
    room: i32,
    _language: u16,
) -> i32 {
    let text = letters_of_place(place, kind);
    match text.and_then(|text| Ok((text, has_room(text, room)?))) {
        Ok((text, needs)) => {
            if room != 0 {
                for (nth, unit) in text.bytes().chain([0]).enumerate() {
                    gives(to.add(nth), u16::from(unit))
                }
                // Windows leaves none behind either, for this place (`node_reads-zone.json`).
                SetLastError(Win32Error::NONE)
            }
            needs
        }
        Err(why) => {
            SetLastError(why);
            0
        }
    }
}
/// The day and the hour that a count of time means.
///
/// Who calls it: libuv, for `process.resourceUsage()` (`uv_getrusage` again).
///
/// Citations:
/// - Microsoft Learn: FileTimeToSystemTime function
///
/// # Safety
/// Both places have to be there.
#[no_mangle]
pub unsafe extern "system" fn FileTimeToSystemTime(from: *const u64, to: *mut SystemTime) -> i32 {
    match system_time(taken(from)) {
        Some(its) => {
            gives(to, its);
            1
        }
        None => {
            SetLastError(Win32Error::INVALID_PARAMETER);
            0
        }
    }
}
/// The other way round. Without such a day or hour, the place stays as it is.
///
/// Who calls it: OpenSSL, for the time now (`crypto/time.c` in `deps/openssl/openssl` in Node v26.15.1), and V8
/// (`deps/v8/src/base/platform/platform-win32.cc`).
///
/// Citations:
/// - Microsoft Learn: SystemTimeToFileTime function, SYSTEMTIME structure
///
/// # Safety
/// Both places have to be there.
#[no_mangle]
pub unsafe extern "system" fn SystemTimeToFileTime(from: *const SystemTime, to: *mut u64) -> i32 {
    match file_time(&taken(from)) {
        Some(its) => {
            gives(to, its);
            1
        }
        None => {
            SetLastError(Win32Error::INVALID_PARAMETER);
            0
        }
    }
}
/// What time it is in another zone. Without one it's the machine's, and that is UTC. Without such a time or zone, the place stays as it is.
///
/// Who calls it: SQLite in Node v26.15.1, for a time that a program wants as people there say it (`localtime`).
///
/// Citations:
/// - Microsoft Learn: SystemTimeToTzSpecificLocalTime function, TIME_ZONE_INFORMATION structure
///
/// # Safety
/// The times have to be there, and the zone if it isn't null.
#[no_mangle]
pub unsafe extern "system" fn SystemTimeToTzSpecificLocalTime(
    zone: *const TimeZone,
    from: *const SystemTime,
    to: *mut SystemTime,
) -> i32 {
    let zone = if zone.is_null() {
        TimeZone::UTC
    } else {
        taken(zone)
    };
    match time_there(&zone, &taken(from)) {
        Some(its) => {
            gives(to, its);
            1
        }
        None => {
            SetLastError(Win32Error::INVALID_PARAMETER);
            0
        }
    }
}
/// How many milliseconds the machine has run. [`QueryPerformanceCounter`](crate::QueryPerformanceCounter) counts the same time in smaller steps.
///
/// Who calls it: Node v26.15.1.
///
/// Citations:
/// - Microsoft Learn: GetTickCount64 function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn GetTickCount64() -> u64 {
    let [run, _] = time();
    milliseconds(run)
}
/// What day and hour it is, on UTC.
///
/// Who calls it: Node v26.15.1.
///
/// Citations:
/// - Microsoft Learn: GetSystemTime function
///
/// # Safety
/// The place for it has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetSystemTime(to: *mut SystemTime) {
    let [_, now] = time();
    // The clock never comes so far that a count of time means no day.
    if let Some(its) = system_time(now) {
        gives(to, its)
    }
}
/// The same where the machine is, and that is on UTC, as [`GetTimeZoneInformation`](crate::go_asks::GetTimeZoneInformation) says.
///
/// Who calls it: Node's writer of reports, for the name of a report's file (Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetLocalTime function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn GetLocalTime(to: *mut SystemTime) {
    GetSystemTime(to)
}

/// `SLIST_HEADER`. All zeros is an empty one.
///
/// Bare: the first word means nothing here. Windows counts there.
#[repr(C, align(16))]
pub struct ListHead {
    unused: u64,
    chain: Chain<Shared64>,
}
/// Adds an entry at the front of a list, and says which one was the first before.
///
/// Who calls it: Microsoft's C++ library in Node's program, which keeps the names of types so.
///
/// Citations:
/// - Microsoft Learn: InterlockedPushEntrySList function, SLIST_ENTRY structure
///
/// # Safety
/// Both have to be there, and the entry in no list.
#[no_mangle]
pub unsafe extern "system" fn InterlockedPushEntrySList(
    list: *const ListHead,
    entry: *mut u64,
) -> u64 {
    (*list).chain.adds(entry as u64, |next| gives(entry, next))
}
/// Takes all entries out of a list, and says which one was the first.
///
/// Who calls it: the same library, as the program ends.
///
/// Citations:
/// - Microsoft Learn: InterlockedFlushSList function
///
/// # Safety
/// The list has to be there.
#[no_mangle]
pub unsafe extern "system" fn InterlockedFlushSList(list: *const ListHead) -> u64 {
    (*list).chain.takes_all()
}
/// The same as [`GetSystemInfo`]: our programs have 64 bits, as their machine does.
///
/// Who calls it: `node.exe` v26.15.1, before it starts a second thread for a program.
///
/// Citations:
/// - Microsoft Learn: GetNativeSystemInfo function
///
/// # Safety
/// The place for it has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetNativeSystemInfo(to: *mut SystemInfo) {
    GetSystemInfo(to)
}
