//! Clean-room in-guest ws2_32.dll for Carrick NT: how a program begins with sockets, what its machine is called, and what names and addresses mean on a machine without a
//! network. There are no sockets yet.
//!
//! **A function is exported only if a program on our way calls it, and real Windows has been asked about it** (`every_export_has_its_question`).

#![cfg(windows)]
#![no_std]

use carrick_nt_abi::{
    AddressInfo, GuestVa, MachineName, Peb, RtlUserProcessParameters, SocketAddress4,
    SocketAddress6, SocketsBegin, SocketsVersion, Teb, Win32Error,
};
use carrick_nt_user::{
    gives_name, limits, looks_up, shape, speaks, tells_names, why_no_socket, Address, CalledAs,
    HasBegun, InMemory, Plain, Rooms, Said, Shape, Shared64, WhichText,
};
use core::panic::PanicInfo;

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_ends_now(exit_status: u32) -> !;
    fn carrick_heap_take(len: u64, zeros: u32) -> GuestVa;
    fn carrick_heap_back(block: GuestVa) -> u32;
}

// Where a library begins and ends, for the linker, and what the compiler calls for memory. They are assembler because a Rust function with a name of its own would be exported too, and
// no program may call these.
core::arch::global_asm!(
    ".globl DllMain",
    "DllMain:",
    "mov eax, 1", // TRUE
    "ret",
    // `rcx` is where it goes, `rdx` where it comes from, `r8` how many bytes. It returns `rcx`.
    ".globl memcpy",
    "memcpy:",
    "mov rax, rcx",
    "2: test r8, r8",
    "jz 3f",
    "dec r8",
    "mov r9b, [rdx + r8]",
    "mov [rcx + r8], r9b",
    "jmp 2b",
    "3: ret",
    // `rcx` is where it goes, `dl` the byte, `r8` how many of them. It returns `rcx`.
    ".globl memset",
    "memset:",
    "mov rax, rcx",
    "2: test r8, r8",
    "jz 3f",
    "dec r8",
    "mov [rcx + r8], dl",
    "jmp 2b",
    "3: ret",
    // 0 if the `r8` bytes at `rcx` and `rdx` are the same. If not, it's below or above 0, as the first of them that differs.
    ".globl memcmp",
    "memcmp:",
    "xor r9d, r9d",
    "2: cmp r9, r8",
    "je 3f",
    "movzx eax, byte ptr [rcx + r9]",
    "movzx r10d, byte ptr [rdx + r9]",
    "inc r9",
    "sub eax, r10d",
    "jz 2b",
    "ret",
    "3: xor eax, eax",
    "ret",
);

/// The rest is zeros.
const fn text<const LEN: usize>(its: &str) -> [u8; LEN] {
    let mut all = [0; LEN];
    let (mut at, its) = (0, its.as_bytes());
    while at < its.len() {
        all[at] = its[at];
        at += 1
    }
    all
}
/// How often the program has begun with sockets and not ended, on all of its threads.
static BEGUN: Shared64 = Shared64::new(0);
fn has_begun() -> HasBegun {
    HasBegun::now(&BEGUN)
}
/// Says which version of sockets the program should use. Only that it has begun is kept: whatever a socket needs comes with the socket.
///
/// Who calls it: Go's package `net`, when any program begins that names it (`InitWSA` in `internal/poll`, Go 1.27.5).
///
/// Citations:
/// - Microsoft Learn: WSAStartup function
///
/// # Safety
/// There has to be room for the answer, or null. If a place isn't there, that's an exception of the program's, as with any write.
#[no_mangle]
pub unsafe extern "system" fn WSAStartup(wanted: u16, to: *mut SocketsBegin) -> i32 {
    if to.is_null() {
        return Win32Error::SOCKETS_FAULT.as_u32() as i32;
    }
    // Whoever wants a version that is too old hears so, and the record says what there is.
    let version = speaks(SocketsVersion::from_raw(wanted));
    let is_there = version.is_some();
    let version = version.unwrap_or(SocketsVersion::V2_2);
    let [most_sockets, longest] = limits(version);
    // Field by field, because Windows leaves the one for the maker alone.
    (&raw mut (*to).version).write(version);
    (&raw mut (*to).highest).write(SocketsVersion::V2_2);
    (&raw mut (*to).most_sockets).write(most_sockets);
    (&raw mut (*to).longest).write(longest);
    (&raw mut (*to).what).write(text("WinSock 2.0"));
    (&raw mut (*to).state).write(text("Running"));
    if is_there {
        HasBegun::once_more(&BEGUN);
        0
    } else {
        Win32Error::SOCKETS_VERSION.as_u32() as i32
    }
}

/// Takes back one beginning. After the last one no name is found any more.
///
/// Who names it: the file of Node v26.15.1, by its number 116 (`library_numbers.json`).
///
/// Citations:
/// - Microsoft Learn: WSACleanup function
#[no_mangle]
pub extern "system" fn WSACleanup() -> i32 {
    match HasBegun::once_less(&BEGUN) {
        Ok(()) => 0,
        Err(why) => {
            // SAFETY: each thread begins with its block there.
            unsafe { *last_error() = why }
            // "SOCKET_ERROR".
            -1
        }
    }
}

/// Says of every address family that there are no sockets of it, as Windows does for one that doesn't exist, or that the program hasn't begun yet (`first_calls.json`).
///
/// Who calls it: libuv asks for one as it starts, to learn something about it, and goes on without it (`deps/uv/src/win/winsock.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: socket function
#[no_mangle]
pub extern "system" fn socket(_family: i32, _kind: i32, _protocol: i32) -> u64 {
    // "INVALID_SOCKET".
    const NONE: u64 = u64::MAX;
    // SAFETY: each thread begins with its block there.
    unsafe {
        *last_error() = match has_begun() {
            HasBegun::Yes => Win32Error::SOCKETS_NO_FAMILY,
            HasBegun::No => Win32Error::SOCKETS_NOT_BEGUN,
        }
    }
    NONE
}
/// Says no: whatever number the program has, no socket has it. Nothing of the program's is read or written. Each of these five is as `node_names.json` has it.
fn is_no_socket() -> i32 {
    // SAFETY: each thread begins with its block there.
    unsafe { *last_error() = why_no_socket(has_begun()) }
    // "SOCKET_ERROR".
    -1
}
/// Who calls it: libuv, wherever it's done with a socket (`uv__tcp_close` in `deps/uv/src/win/tcp.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: closesocket function
#[no_mangle]
pub extern "system" fn closesocket(_its: u64) -> i32 {
    is_no_socket()
}
/// Who calls it: libuv, before a server listens (`uv__tcp_try_bind` in `deps/uv/src/win/tcp.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: bind function
#[no_mangle]
pub extern "system" fn bind(_its: u64, _address: *const SocketAddress4, _len: i32) -> i32 {
    is_no_socket()
}
/// Who calls it: libuv, for a pair of sockets that are connected with each other (`uv_socketpair` in `deps/uv/src/win/tcp.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: getsockname function
#[no_mangle]
pub extern "system" fn getsockname(_its: u64, _to: *mut SocketAddress4, _len: *mut i32) -> i32 {
    is_no_socket()
}
/// Who calls it: libuv, for a connection that is to send at once (`uv__tcp_nodelay` in `deps/uv/src/win/tcp.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: setsockopt function
#[no_mangle]
pub extern "system" fn setsockopt(
    _its: u64,
    _level: i32,
    _which: i32,
    _value: *const u8,
    _len: i32,
) -> i32 {
    is_no_socket()
}
/// Who calls it: libuv, so that no call on a new socket waits (`uv__tcp_set_socket` in `deps/uv/src/win/tcp.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: ioctlsocket function
#[no_mangle]
pub extern "system" fn ioctlsocket(_its: u64, _what: i32, _number: *mut u32) -> i32 {
    is_no_socket()
}
/// The name of the machine in bytes: the one that whoever started the program has given it.
///
/// Who calls it: c-ares, each time that somebody makes a resolver (`deps/cares/src/lib/ares_init.c` in Node v26.15.1). It looks for a domain in the name, and goes on without.
///
/// Citations:
/// - Microsoft Learn: gethostname function
///
/// # Safety
/// There has to be room for so many bytes.
#[no_mangle]
pub unsafe extern "system" fn gethostname(to: *mut u8, room: i32) -> i32 {
    name(to, room, |letter| letter)
}
/// The same in UTF-16.
///
/// Who calls it: libuv, for `os.hostname()` (`uv_os_gethostname` in `deps/uv/src/win/util.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetHostNameW function
///
/// # Safety
/// There has to be room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn GetHostNameW(to: *mut u16, room: i32) -> i32 {
    name(to, room, u16::from)
}
unsafe fn name<T>(to: *mut T, room: i32, letter: impl Fn(u8) -> T) -> i32 {
    let its = ours();
    let letters = its.letters();
    let done = gives_name(has_begun(), letters.len(), GuestVa::new(to as u64), room);
    if done.is_ok() {
        for (nth, its) in letters.chain([0]).enumerate() {
            puts(to.add(nth), letter(its))
        }
    }
    // A yes takes the last error away (`node_names.json`).
    *last_error() = done.err().unwrap_or(Win32Error::NONE);
    // "SOCKET_ERROR".
    if done.is_ok() {
        0
    } else {
        -1
    }
}
/// If nobody can write there, that's an exception of the program's.
#[expect(clippy::disallowed_methods, reason = "a program's address may be odd")]
unsafe fn puts<T>(to: *mut T, its: T) {
    to.write_unaligned(its)
}
/// The addresses of a machine, by its name or written as a number, and the port of a service. Only this machine is known, and nobody is asked for any other: the error comes at
/// once. The list is on the program's heap until it's [given back](FreeAddrInfoW).
///
/// Who calls it: libuv, for `dns.lookup()` and wherever a program names a machine (`uv_getaddrinfo` in `deps/uv/src/win/getaddrinfo.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetAddrInfoW function
///
/// # Safety
/// Both texts have to end with a zero, or be null. The wish has to be there, or null, and so has the place for the list.
#[no_mangle]
pub unsafe extern "system" fn GetAddrInfoW(
    name: *const u16,
    service: *const u16,
    wish: *const AddressInfo,
    to: *mut GuestVa,
) -> Win32Error {
    // Whatever happens, no old list is there.
    puts(to, GuestVa::NULL);
    let its = finds(name, service, wish);
    if let Ok(first) = its {
        puts(to, first)
    }
    let why = its.err().unwrap_or(Win32Error::NONE);
    *last_error() = why;
    why
}
unsafe fn finds(
    name: *const u16,
    service: *const u16,
    wish: *const AddressInfo,
) -> Result<GuestVa, Win32Error> {
    let begun = has_begun();
    if begun == HasBegun::No {
        // Nothing of the program's is read then.
        return looks_up(begun, Said::Nothing, Said::Nothing, None, [].into_iter())
            .map(|_| GuestVa::NULL);
    }
    let mut texts = [Plain::EMPTY; 2];
    let [name, service] = match &mut texts {
        [first, second] => [says(name, first), says(service, second)],
    };
    let wish = (!wish.is_null()).then(|| takes(wish));
    let ours = ours();
    let answer = looks_up(begun, name, service, wish, ours.letters())?;
    let mut first = GuestVa::NULL;
    let mut link = &raw mut first;
    for (nth, (info, address)) in answer.entries().enumerate() {
        let at = match (answer.called, name) {
            (CalledAs::AsAsked, Said::Text(its)) if nth == 0 => {
                entry(info, address, Some(its.letters()))
            }
            (CalledAs::AsTheMachine, _) if nth == 0 => entry(info, address, Some(ours.letters())),
            _ => entry(info, address, None::<core::iter::Empty<u8>>),
        };
        let Some(at) = at else {
            FreeAddrInfoW(first);
            return Err(Win32Error::NOT_ENOUGH_MEMORY);
        };
        puts(link, at);
        link = &raw mut (*(at.as_u64() as *mut AddressInfo)).next;
    }
    Ok(first)
}
unsafe fn says(from: *const u16, to: &mut Plain) -> Said<'_> {
    if from.is_null() {
        Said::Nothing
    } else if to.takes(units(from)) {
        Said::Text(to)
    } else {
        Said::Odd
    }
}
/// One block for all that belongs to an address: what is said of it, then the address, then its name.
unsafe fn entry(
    info: AddressInfo,
    address: InMemory,
    called: Option<impl ExactSizeIterator<Item = u8>>,
) -> Option<GuestVa> {
    const ADDRESS_AT: usize = size_of::<AddressInfo>();
    const NAME_AT: usize = ADDRESS_AT + size_of::<SocketAddress6>();
    let units = called.as_ref().map_or(0, |its| its.len() + 1);
    let at = carrick_heap_take((NAME_AT + 2 * units) as u64, 0);
    if at.is_null() {
        return None;
    }
    let block = at.as_u64() as *mut u8;
    match address {
        InMemory::V4(its) => puts(block.add(ADDRESS_AT).cast(), its),
        InMemory::V6(its) => puts(block.add(ADDRESS_AT).cast(), its),
    }
    let mut name = GuestVa::NULL;
    if let Some(called) = called {
        let to = block.add(NAME_AT).cast::<u16>();
        for (nth, its) in called.chain([0]).enumerate() {
            puts(to.add(nth), u16::from(its))
        }
        name = GuestVa::new(to as u64)
    }
    let address = GuestVa::new(block.add(ADDRESS_AT) as u64);
    puts(
        block.cast(),
        AddressInfo {
            name,
            address,
            ..info
        },
    );
    Some(at)
}
/// Gives back a list of [`GetAddrInfoW`]'s, or nothing. The last error stays.
///
/// Who calls it: libuv, as above.
///
/// Citations:
/// - Microsoft Learn: FreeAddrInfoW function
///
/// # Safety
/// It has to be a whole list that nobody has given back yet, or the rest of one, or null.
#[no_mangle]
pub unsafe extern "system" fn FreeAddrInfoW(first: GuestVa) {
    let mut next = first;
    while !next.is_null() {
        let its = next;
        next = takes(its.as_u64() as *const AddressInfo).next;
        // 0 only if the program is on its way out.
        if carrick_heap_back(its) == 0 {
            return;
        }
    }
}
/// The name that an address has, and the service that a port has. Only this machine for itself has a name. Any other address is said as a number, or it's an error if the program wants
/// a name.
///
/// Who calls it: libuv, for `dns.lookupService()` (`uv_getnameinfo` in `deps/uv/src/win/getnameinfo.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetNameInfoW function
///
/// # Safety
/// The address has to be there, or null. There has to be room for so many letters, or no place.
#[no_mangle]
pub unsafe extern "system" fn GetNameInfoW(
    address: *const u8,
    len: i32,
    name: *mut u16,
    name_room: u32,
    service: *mut u16,
    service_room: u32,
    flags: u32,
) -> Win32Error {
    let rooms = Rooms {
        name: (!name.is_null()).then_some(name_room),
        service: (!service.is_null()).then_some(service_room),
    };
    let its = whose(address, len).and_then(|its| {
        tells_names(its, flags, rooms, ours().letters(), |which, nth, letter| {
            let to = match which {
                WhichText::Name => name,
                WhichText::Service => service,
            };
            puts(to.add(nth), letter.into())
        })
    });
    let why = its.err().unwrap_or(Win32Error::NONE);
    *last_error() = why;
    why
}
unsafe fn whose(address: *const u8, len: i32) -> Result<(Address, u16), Win32Error> {
    if has_begun() == HasBegun::No {
        return Err(Win32Error::SOCKETS_NOT_BEGUN);
    }
    if address.is_null() {
        return Err(Win32Error::SOCKETS_FAULT);
    }
    let family = takes(address.cast::<u16>());
    Ok(match shape(family, len)? {
        Shape::V4 => Address::of_4(takes(address.cast::<SocketAddress4>())),
        Shape::V6 => Address::of_6(takes(address.cast::<SocketAddress6>())),
    })
}
/// The text without its zero.
unsafe fn units(from: *const u16) -> impl Iterator<Item = u16> {
    (0..)
        .map(move |nth| takes(from.add(nth)))
        .take_while(|its| *its != 0)
}
/// If nobody can read there, that's an exception of the program's.
#[expect(clippy::disallowed_methods, reason = "a program's address may be odd")]
unsafe fn takes<T: Copy>(from: *const T) -> T {
    from.read_unaligned()
}
/// A copy, for the program can write there at any time.
fn ours() -> MachineName {
    // SAFETY: each thread begins with its block, that names the process's, and that one what the program was told.
    unsafe {
        let process = (*block()).process_environment_block.as_u64() as *const Peb;
        let told = (*process).process_parameters.as_u64() as *const RtlUserProcessParameters;
        (*told).ours.name
    }
}
fn block() -> *mut Teb {
    let block: *mut Teb;
    // SAFETY: each thread begins with its block there.
    unsafe {
        core::arch::asm!("mov {}, gs:[0x30]", out(reg) block, options(pure, readonly, nostack, preserves_flags))
    }
    block
}
fn last_error() -> *mut Win32Error {
    // SAFETY: as above.
    unsafe { &raw mut (*block()).last_error }
}
/// The last error of a call for sockets. It's the same one that `GetLastError` says (`runtime_calls.json`).
///
/// Who calls it: libuv, after each such call.
///
/// Citations:
/// - Microsoft Learn: WSAGetLastError function
#[no_mangle]
pub extern "system" fn WSAGetLastError() -> Win32Error {
    // SAFETY: as above.
    unsafe { *last_error() }
}
/// A number in the order in which networks send its bytes: the highest first.
///
/// Who calls it: Node's program, before its first line. It names it by its number, and `ntohs` has the same code on Windows (`library_numbers.json`).
///
/// Citations:
/// - Microsoft Learn: htons function
#[no_mangle]
pub extern "system" fn htons(its: u16) -> u16 {
    its.swap_bytes()
}
/// Back again.
///
/// Who calls it: `runtime_calls.exe`, and it's the other half of `htons`.
///
/// Citations:
/// - Microsoft Learn: ntohs function
#[no_mangle]
pub extern "system" fn ntohs(its: u16) -> u16 {
    its.swap_bytes()
}
/// The same for a longer number.
///
/// Who calls it: as above.
///
/// Citations:
/// - Microsoft Learn: htonl function
#[no_mangle]
pub extern "system" fn htonl(its: u32) -> u32 {
    its.swap_bytes()
}
/// Back again.
///
/// Who calls it: as above.
///
/// Citations:
/// - Microsoft Learn: ntohl function
#[no_mangle]
pub extern "system" fn ntohl(its: u32) -> u32 {
    its.swap_bytes()
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // SAFETY: it only ends the program, as with a panic in `ntdll`.
    unsafe { carrick_ends_now(1) }
}
