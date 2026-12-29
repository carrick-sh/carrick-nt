//! Clean-room x86_64 Windows console fixture asking which numbers the documented functions of `ws2_32.dll` have.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `function: numbers`. The program says what it saw and never whether that is
//! right.
//! It calls none of these functions. It only asks `GetProcAddress` where they are, once by their names and once by each number that there can be, and says which
//! numbers lead to the same place as the name.
//!
//! Who needs it: programs whose files name functions of `ws2_32.dll` by a number alone, as Node's `node.exe` does with `WSAStartup` and `socket`. Without the
//! name nobody knows which function that is.
//!
//! The names are those that `windows-sys` 0.59.0 has for `ws2_32.dll` in `Win32::Networking::WinSock`.

#![no_std]
#![no_main]

use core::ffi::CStr;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::null_mut;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Threading::ExitProcess;

const NAMES: [&CStr; 160] = [
    c"accept",
    c"bind",
    c"closesocket",
    c"connect",
    c"freeaddrinfo",
    c"FreeAddrInfoEx",
    c"FreeAddrInfoExW",
    c"FreeAddrInfoW",
    c"getaddrinfo",
    c"GetAddrInfoExA",
    c"GetAddrInfoExCancel",
    c"GetAddrInfoExOverlappedResult",
    c"GetAddrInfoExW",
    c"GetAddrInfoW",
    c"gethostbyaddr",
    c"gethostbyname",
    c"gethostname",
    c"GetHostNameW",
    c"getnameinfo",
    c"GetNameInfoW",
    c"getpeername",
    c"getprotobyname",
    c"getprotobynumber",
    c"getservbyname",
    c"getservbyport",
    c"getsockname",
    c"getsockopt",
    c"htonl",
    c"htons",
    c"InetNtopW",
    c"InetPtonW",
    c"inet_addr",
    c"inet_ntoa",
    c"inet_ntop",
    c"inet_pton",
    c"ioctlsocket",
    c"listen",
    c"ntohl",
    c"ntohs",
    c"ProcessSocketNotifications",
    c"recv",
    c"recvfrom",
    c"select",
    c"send",
    c"sendto",
    c"SetAddrInfoExA",
    c"SetAddrInfoExW",
    c"setsockopt",
    c"shutdown",
    c"socket",
    c"WPUCompleteOverlappedRequest",
    c"WSAAccept",
    c"WSAAddressToStringA",
    c"WSAAddressToStringW",
    c"WSAAdvertiseProvider",
    c"WSAAsyncGetHostByAddr",
    c"WSAAsyncGetHostByName",
    c"WSAAsyncGetProtoByName",
    c"WSAAsyncGetProtoByNumber",
    c"WSAAsyncGetServByName",
    c"WSAAsyncGetServByPort",
    c"WSAAsyncSelect",
    c"WSACancelAsyncRequest",
    c"WSACancelBlockingCall",
    c"WSACleanup",
    c"WSACloseEvent",
    c"WSAConnect",
    c"WSAConnectByList",
    c"WSAConnectByNameA",
    c"WSAConnectByNameW",
    c"WSACreateEvent",
    c"WSADuplicateSocketA",
    c"WSADuplicateSocketW",
    c"WSAEnumNameSpaceProvidersA",
    c"WSAEnumNameSpaceProvidersExA",
    c"WSAEnumNameSpaceProvidersExW",
    c"WSAEnumNameSpaceProvidersW",
    c"WSAEnumNetworkEvents",
    c"WSAEnumProtocolsA",
    c"WSAEnumProtocolsW",
    c"WSAEventSelect",
    c"WSAGetLastError",
    c"WSAGetOverlappedResult",
    c"WSAGetQOSByName",
    c"WSAGetServiceClassInfoA",
    c"WSAGetServiceClassInfoW",
    c"WSAGetServiceClassNameByClassIdA",
    c"WSAGetServiceClassNameByClassIdW",
    c"WSAHtonl",
    c"WSAHtons",
    c"WSAInstallServiceClassA",
    c"WSAInstallServiceClassW",
    c"WSAIoctl",
    c"WSAIsBlocking",
    c"WSAJoinLeaf",
    c"WSALookupServiceBeginA",
    c"WSALookupServiceBeginW",
    c"WSALookupServiceEnd",
    c"WSALookupServiceNextA",
    c"WSALookupServiceNextW",
    c"WSANSPIoctl",
    c"WSANtohl",
    c"WSANtohs",
    c"WSAPoll",
    c"WSAProviderCompleteAsyncCall",
    c"WSAProviderConfigChange",
    c"WSARecv",
    c"WSARecvDisconnect",
    c"WSARecvFrom",
    c"WSARemoveServiceClass",
    c"WSAResetEvent",
    c"WSASend",
    c"WSASendDisconnect",
    c"WSASendMsg",
    c"WSASendTo",
    c"WSASetBlockingHook",
    c"WSASetEvent",
    c"WSASetLastError",
    c"WSASetServiceA",
    c"WSASetServiceW",
    c"WSASocketA",
    c"WSASocketW",
    c"WSAStartup",
    c"WSAStringToAddressA",
    c"WSAStringToAddressW",
    c"WSAUnadvertiseProvider",
    c"WSAUnhookBlockingHook",
    c"WSAWaitForMultipleEvents",
    c"WSCDeinstallProvider",
    c"WSCDeinstallProvider32",
    c"WSCEnableNSProvider",
    c"WSCEnableNSProvider32",
    c"WSCEnumNameSpaceProviders32",
    c"WSCEnumNameSpaceProvidersEx32",
    c"WSCEnumProtocols",
    c"WSCEnumProtocols32",
    c"WSCGetApplicationCategory",
    c"WSCGetProviderInfo",
    c"WSCGetProviderInfo32",
    c"WSCGetProviderPath",
    c"WSCGetProviderPath32",
    c"WSCInstallNameSpace",
    c"WSCInstallNameSpace32",
    c"WSCInstallNameSpaceEx",
    c"WSCInstallNameSpaceEx32",
    c"WSCInstallProvider",
    c"WSCInstallProvider64_32",
    c"WSCInstallProviderAndChains64_32",
    c"WSCSetApplicationCategory",
    c"WSCSetProviderInfo",
    c"WSCSetProviderInfo32",
    c"WSCUnInstallNameSpace",
    c"WSCUnInstallNameSpace32",
    c"WSCUpdateProvider",
    c"WSCUpdateProvider32",
    c"WSCWriteNameSpaceOrder",
    c"WSCWriteNameSpaceOrder32",
    c"WSCWriteProviderOrder",
    c"WSCWriteProviderOrder32",
    c"__WSAFDIsSet",
];

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Write for Line {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for &byte in text.as_bytes() {
            if self.len < self.bytes.len() {
                self.bytes[self.len] = byte;
                self.len += 1;
            }
        }
        Ok(())
    }
}
impl Line {
    unsafe fn goes(mut self) {
        let _ = self.write_str("\r\n");
        let mut written = 0u32;
        WriteFile(
            GetStdHandle(STD_OUTPUT_HANDLE),
            self.bytes.as_ptr(),
            self.len as u32,
            &mut written,
            null_mut(),
        );
    }
}
const EMPTY: Line = Line {
    bytes: [0; 256],
    len: 0,
};

/// Where each number leads. "The high-order word must be zero", so there are no others, and 0 is no number. It's 512 KiB, and too long for a stack.
static mut PLACES: [usize; 0x1_0000] = [0; 0x1_0000];

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let library = LoadLibraryW(w!("ws2_32.dll"));
        if library.is_null() {
            ExitProcess(2)
        }
        let places = &mut *(&raw mut PLACES);
        let mut numbers = 0u32;
        for number in 1..places.len() {
            let its = GetProcAddress(library, number as *const u8);
            places[number] = its.map_or(0, |its| its as usize);
            numbers += u32::from(its.is_some());
        }
        for name in NAMES {
            let mut line = EMPTY;
            let _ = write!(line, "{}:", name.to_str().unwrap_or("no text"));
            match GetProcAddress(library, name.as_ptr().cast()) {
                None => {
                    let _ = write!(line, " not there, error {}", GetLastError());
                }
                Some(its) => {
                    let mut any = false;
                    for (number, place) in places.iter().enumerate() {
                        if *place == its as usize {
                            any = true;
                            let _ = write!(line, " {number}");
                        }
                    }
                    if !any {
                        let _ = line.write_str(" no number");
                    }
                }
            }
            line.goes()
        }
        let mut line = EMPTY;
        let _ = write!(line, "numbers that lead somewhere: {numbers}");
        line.goes();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}
