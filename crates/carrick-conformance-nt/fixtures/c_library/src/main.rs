//! Clean-room x86_64 Windows console fixture asking what an ordinary program in Rust or C asks of the C library before its `main`, and at its end.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies. It names the 24 functions that `docs/census/import-census.json` has for a Rust program,
//!   by the names that such a program uses, and has none of them in it. `ucrtbase.dll`, which has them, is a part of Windows.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Sources: Microsoft Learn, "Internal CRT globals and functions", and the page that each function has of its own. For five of them Microsoft has
//!   the name and no rules: `_configure_narrow_argv`, `_initialize_narrow_environment`, `_get_initial_narrow_environment`,
//!   `_register_thread_local_exe_atexit_callback`, and what `__p___argc` says before the first of them ran. This program is there to find out.
//!
//! Without a word it says what each function answers. With `args` it says how the rest of its line comes apart. Each other word is one way to end,
//! or one wrong value, because the program may end with it.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    CONTEXT, EXCEPTION_POINTERS, EXCEPTION_RECORD,
};
use windows_sys::Win32::System::Environment::{
    FreeEnvironmentStringsW, GetCommandLineA, GetEnvironmentStringsW,
};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetCurrentThreadId, Sleep, WaitForSingleObject, INFINITE,
};

type Nothing = unsafe extern "C" fn();
type Number = unsafe extern "C" fn() -> i32;
type AtTheEnd = unsafe extern "system" fn(*mut c_void, u32, *mut c_void);

#[link(name = "api-ms-win-crt-runtime-l1-1-0", kind = "raw-dylib")]
extern "C" {
    fn _initterm(first: *const Option<Nothing>, end: *const Option<Nothing>);
    fn _initterm_e(first: *const Option<Number>, end: *const Option<Number>) -> i32;
    fn _initialize_onexit_table(table: *mut c_void) -> i32;
    fn _register_onexit_function(table: *mut c_void, function: Option<Number>) -> i32;
    fn _crt_atexit(function: Option<Nothing>) -> i32;
    fn _register_thread_local_exe_atexit_callback(function: Option<AtTheEnd>);
    fn _configure_narrow_argv(mode: i32) -> i32;
    fn _initialize_narrow_environment() -> i32;
    fn _get_initial_narrow_environment() -> *const *const u8;
    fn __p___argc() -> *mut i32;
    fn __p___argv() -> *mut *const *const u8;
    fn _set_app_type(which: i32);
    fn _seh_filter_exe(code: u32, says: *const EXCEPTION_POINTERS) -> i32;
    fn exit(code: i32) -> !;
    fn _exit(code: i32) -> !;
    fn _cexit();
    fn _c_exit();
    fn terminate() -> !;
}
#[link(name = "api-ms-win-crt-heap-l1-1-0", kind = "raw-dylib")]
extern "C" {
    fn _set_new_mode(mode: i32) -> i32;
    fn free(block: *mut c_void);
}
#[link(name = "api-ms-win-crt-locale-l1-1-0", kind = "raw-dylib")]
extern "C" {
    fn _configthreadlocale(which: i32) -> i32;
}
#[link(name = "api-ms-win-crt-math-l1-1-0", kind = "raw-dylib")]
extern "C" {
    fn __setusermatherr(hears: Option<unsafe extern "C" fn(*mut c_void) -> i32>);
}
#[link(name = "api-ms-win-crt-stdio-l1-1-0", kind = "raw-dylib")]
extern "C" {
    fn __p__commode() -> *mut i32;
    fn _set_fmode(mode: i32) -> i32;
}

struct Line([u8; 512], usize);
impl Line {
    fn text(&mut self, text: &[u8]) -> &mut Line {
        for byte in text {
            if let Some(to) = self.0.get_mut(self.1) {
                *to = *byte;
                self.1 += 1
            }
        }
        self
    }
    fn number(&mut self, number: i32) -> &mut Line {
        if number < 0 {
            self.text(b"-");
        }
        self.digits(number.unsigned_abs())
    }
    fn digits(&mut self, number: u32) -> &mut Line {
        if number >= 10 {
            self.digits(number / 10);
        }
        self.text(&[b'0' + (number % 10) as u8])
    }
    fn hex(&mut self, number: u32) -> &mut Line {
        self.text(b"0x");
        for nth in (0..8).rev() {
            let digit = (number >> (4 * nth) & 15) as u8;
            self.text(&[if digit < 10 {
                b'0' + digit
            } else {
                b'a' + digit - 10
            }]);
        }
        self
    }
    fn yes(&mut self, is_so: bool) -> &mut Line {
        self.text(if is_so { b"yes" } else { b"no" })
    }
    /// A text that ends with 0, in brackets.
    unsafe fn its(&mut self, mut at: *const u8) -> &mut Line {
        if at.is_null() {
            return self.text(b"nothing");
        }
        self.text(b"[");
        while *at != 0 {
            self.text(&[*at]);
            at = at.add(1)
        }
        self.text(b"]")
    }
    unsafe fn ends(&mut self) {
        self.text(b"\r\n");
        let mut written = 0;
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        let len = self.1 as u32;
        WriteFile(out, self.0.as_ptr(), len, &mut written, null_mut());
    }
}
fn line(begins: &[u8]) -> Line {
    let mut line = Line([0; 512], 0);
    line.text(begins);
    line
}
unsafe fn say(text: &[u8]) {
    line(text).ends()
}
unsafe fn says(what: &[u8], number: i32) {
    line(what).text(b": ").number(number).ends()
}

static MAIN: AtomicU32 = AtomicU32::new(0);
unsafe fn on_which_thread() -> &'static [u8] {
    if GetCurrentThreadId() == MAIN.load(SeqCst) {
        b", on the main thread"
    } else {
        b", on another thread"
    }
}
macro_rules! speaks {
    ($($name:ident $text:literal),*) => { $(
        unsafe extern "C" fn $name() {
            line($text).text(on_which_thread()).ends()
        }
    )* };
}
speaks!(one b"  one", two b"  two", three b"  three", late b"  late");
unsafe extern "C" fn gives_0() -> i32 {
    say(b"  gives 0");
    0
}
unsafe extern "C" fn gives_5() -> i32 {
    say(b"  gives 5");
    5
}
unsafe extern "C" fn never() -> i32 {
    say(b"  one behind the 5");
    0
}
/// It asks for one more while the others are called.
unsafe extern "C" fn one_more() {
    say(b"  asks for one more");
    says(b"  it says", _crt_atexit(Some(late)))
}
unsafe extern "C" fn exits_again() {
    say(b"  calls exit(8)");
    exit(8)
}
unsafe extern "system" fn hears(first: *mut c_void, why: u32, last: *mut c_void) {
    let mut line = line(b"  the thread's own: ");
    line.text(if first.is_null() {
        b"nothing, "
    } else {
        b"something, "
    });
    line.number(why as i32).text(if last.is_null() {
        b", nothing"
    } else {
        b", something"
    });
    line.text(on_which_thread()).ends()
}

unsafe fn asks_for_the_starts() {
    let all = [None, Some(one as Nothing), None, Some(two), Some(one)];
    say(b"_initterm, five with two empty ones");
    _initterm(all.as_ptr(), all.as_ptr().add(5));
    say(b"_initterm, none");
    _initterm(all.as_ptr(), all.as_ptr());
    let all = [Some(gives_0 as Number), None, Some(gives_5), Some(never)];
    let first = all.as_ptr();
    says(b"_initterm_e with a 5", _initterm_e(first, first.add(4)));
    says(b"_initterm_e without it", _initterm_e(first, first.add(2)));
    says(b"_initterm_e, none", _initterm_e(first, first));
}
/// A program brings the place for the table, so it has to know how long that is. What stands in it is nobody's business.
unsafe fn asks_for_a_table() {
    const ROOM: usize = 128;
    let mut table = [0xa5a5_a5a5_a5a5_a5a5u64; ROOM / 8];
    let its = &raw mut table as *mut c_void;
    says(b"_initialize_onexit_table", _initialize_onexit_table(its));
    let bytes = || {
        let bytes = its as *const u8;
        let behind = (0..ROOM).rev().find(|at| *bytes.add(*at) != 0xa5);
        behind.map_or(0, |at| at as i32 + 1)
    };
    says(b"  so many bytes are its own", bytes());
    says(
        b"_register_onexit_function",
        _register_onexit_function(its, Some(gives_0)),
    );
    for _ in 0..99 {
        _register_onexit_function(its, Some(gives_0));
    }
    says(b"  after a hundred", bytes());
    says(b"  no function", _register_onexit_function(its, None));
    says(b"  once more from the start", _initialize_onexit_table(its));
    says(b"  no table to start", _initialize_onexit_table(null_mut()));
    let said = _register_onexit_function(null_mut(), Some(gives_0));
    says(b"  no table to add to", said);
}
unsafe fn arguments(what: &[u8]) {
    let (count, all) = (*__p___argc(), *__p___argv());
    line(what).text(b": ").number(count).ends();
    if all.is_null() {
        return say(b"  and there is no list");
    }
    // The first one is the program's own path, which another machine has elsewhere.
    line(b"  the first is there: ")
        .yes(!(*all).is_null())
        .ends();
    for nth in 1..=count as usize {
        line(b"  ")
            .number(nth as i32)
            .text(b" ")
            .its(*all.add(nth))
            .ends()
    }
}
unsafe fn asks_for_the_arguments() {
    arguments(b"before");
    for mode in [0, 1, 2] {
        let said = _configure_narrow_argv(mode);
        line(b"_configure_narrow_argv(")
            .number(mode)
            .text(b"): ")
            .number(said)
            .ends();
        arguments(b"  now")
    }
    let same = __p___argc() == __p___argc() && __p___argv() == __p___argv();
    line(b"  always at the same place: ").yes(same).ends()
}
unsafe fn asks_for_the_environment() {
    let before = _get_initial_narrow_environment();
    line(b"an environment before: ")
        .yes(!before.is_null())
        .ends();
    says(
        b"_initialize_narrow_environment",
        _initialize_narrow_environment(),
    );
    let all = _get_initial_narrow_environment();
    if all.is_null() {
        return say(b"  and there is none");
    }
    // Windows has some that begin with `=`, and what else is there is another machine's business.
    let wide = GetEnvironmentStringsW();
    let (mut at, mut there, mut hidden, mut same) = (wide.cast_const(), 0usize, 0, 0);
    let mut theirs = 0;
    while !(*all.add(theirs)).is_null() {
        theirs += 1
    }
    while *at != 0 {
        let len = (0..).take_while(|nth| *at.add(*nth) != 0).count();
        if *at == u16::from(b'=') {
            hidden += 1
        } else {
            if there < theirs {
                let text = *all.add(there);
                same += usize::from((0..=len).all(|nth| u16::from(*text.add(nth)) == *at.add(nth)))
            }
            there += 1
        }
        at = at.add(len + 1)
    }
    FreeEnvironmentStringsW(wide);
    line(b"  as many as Windows has, without those with a = in front: ")
        .yes(theirs == there)
        .ends();
    line(b"  all the same, in the same order: ")
        .yes(same == there)
        .ends();
    line(b"  with those in front it would be another number: ")
        .yes(hidden != 0)
        .ends();
    line(b"  the same place again: ")
        .yes(all == _get_initial_narrow_environment())
        .ends();
    says(
        b"_initialize_narrow_environment again",
        _initialize_narrow_environment(),
    );
    line(b"  the same place again: ")
        .yes(all == _get_initial_narrow_environment())
        .ends();
}
unsafe extern "system" fn asks_for_a_threads_own(_: *mut c_void) -> u32 {
    says(
        b"  _configthreadlocale(0) on another thread",
        _configthreadlocale(0),
    );
    0
}
unsafe extern "C" fn hears_of_mistakes(_: *mut c_void) -> i32 {
    say(b"nobody makes one here");
    0
}
unsafe fn asks_for_the_settings() {
    for which in [1, 2, 0, 1] {
        _set_app_type(which)
    }
    say(b"_set_app_type came back");
    for mode in [0, 1, 0, 0] {
        line(b"_set_new_mode(")
            .number(mode)
            .text(b"): ")
            .number(_set_new_mode(mode))
            .ends()
    }
    for which in [0, 1, 0, 0, 2, 0] {
        let said = _configthreadlocale(which);
        line(b"_configthreadlocale(")
            .number(which)
            .text(b"): ")
            .number(said)
            .ends()
    }
    _configthreadlocale(1);
    on_a_thread(asks_for_a_threads_own, null());
    _configthreadlocale(2);
    says(b"_commode", *__p__commode());
    *__p__commode() = 0x800;
    says(b"  after a program has written it", *__p__commode());
    *__p__commode() = 0;
    for mode in [0x4000, 0x8000, 0x4000] {
        line(b"_set_fmode(")
            .hex(mode as u32)
            .text(b"): ")
            .number(_set_fmode(mode))
            .ends()
    }
    __setusermatherr(Some(hears_of_mistakes));
    __setusermatherr(None);
    say(b"__setusermatherr came back");
    SetLastError(1234);
    // The compiler knows a function with this name, and would leave the call out.
    core::hint::black_box(free as unsafe extern "C" fn(*mut c_void))(null_mut());
    says(
        b"free of nothing, and then GetLastError",
        GetLastError() as i32,
    )
}
unsafe fn asks_for_the_filter() {
    let mut record: EXCEPTION_RECORD = zeroed();
    let mut context: CONTEXT = zeroed();
    let its = &raw mut record;
    let says = EXCEPTION_POINTERS {
        ExceptionRecord: its,
        ContextRecord: &mut context,
    };
    for code in [
        0xc000_0005u32, // an access that isn't allowed
        0xc000_001d,    // no such instruction
        0xc000_0096,    // one that only a kernel may use
        0xc000_008d,    // six ways to calculate wrongly
        0xc000_008e,
        0xc000_008f,
        0xc000_0090,
        0xc000_0091,
        0xc000_0092,
        0xc000_0093,
        0xc000_0094, // a whole number divided by 0
        0xc000_00fd, // the stack is over
        0x8000_0003, // int 3
        0xe06d_7363, // C++
        0xc000_0409,
        0x1234_5678,
        0,
    ] {
        (&raw mut (*its).ExceptionCode).write_volatile(code as i32);
        let said = _seh_filter_exe(code, &says);
        line(b"_seh_filter_exe(")
            .hex(code)
            .text(b"): ")
            .number(said)
            .ends()
    }
}
unsafe fn on_a_thread(what: unsafe extern "system" fn(*mut c_void) -> u32, with: *const c_void) {
    let thread = CreateThread(null(), 0, Some(what), with, 0, null_mut());
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
}
unsafe extern "system" fn calls_exit(_: *mut c_void) -> u32 {
    exit(7)
}
/// What is to be called at the end. The thread's own comes in the middle, to see whether the order counts.
unsafe fn asks_for_an_end() {
    says(b"_crt_atexit", _crt_atexit(Some(one)));
    _register_thread_local_exe_atexit_callback(Some(hears));
    says(b"_crt_atexit", _crt_atexit(Some(two)));
    says(b"the same again", _crt_atexit(Some(one)))
}

/// The program's line behind its name. No name here has a space in it.
unsafe fn word() -> *const u8 {
    let mut at = GetCommandLineA();
    let mut quoted = false;
    while *at != 0 && (quoted || *at != b' ') {
        quoted ^= *at == b'"';
        at = at.add(1);
    }
    while *at == b' ' {
        at = at.add(1)
    }
    at
}
unsafe fn is(word: *const u8, text: &[u8]) -> bool {
    let len = (0..)
        .take_while(|nth| !matches!(*word.add(*nth), 0 | b' '))
        .count();
    len == text.len() && (0..len).all(|nth| *word.add(nth) == text[nth])
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        MAIN.store(GetCurrentThreadId(), SeqCst);
        let word = word();
        if is(word, b"") {
            asks_for_the_starts();
            asks_for_a_table();
            asks_for_the_arguments();
            asks_for_the_environment();
            asks_for_the_settings();
            asks_for_the_filter();
            ExitProcess(0)
        }
        if is(word, b"args") {
            line(b"").its(word).ends();
            _configure_narrow_argv(1);
            arguments(b"so many");
            ExitProcess(0)
        }
        // One wrong value, and Windows may end the program for it.
        let wrong = [
            (
                &b"argv-3"[..],
                _configure_narrow_argv as unsafe extern "C" fn(i32) -> i32,
                3,
            ),
            (b"new-mode-2", _set_new_mode, 2),
            (b"locale-3", _configthreadlocale, 3),
            (b"fmode-1", _set_fmode, 1),
        ];
        for (its, asks, value) in wrong {
            if is(word, its) {
                says(b"it came back with", asks(value));
                ExitProcess(0)
            }
        }
        if is(word, b"terminate") {
            asks_for_an_end();
            terminate()
        }
        if is(word, b"exit") {
            asks_for_an_end();
            exit(7)
        }
        if is(word, b"exit-minus-1") {
            exit(-1)
        }
        if is(word, b"exit-now") {
            asks_for_an_end();
            _exit(7)
        }
        if is(word, b"exit-process") {
            asks_for_an_end();
            ExitProcess(7)
        }
        if is(word, b"exit-on-a-thread") {
            asks_for_an_end();
            on_a_thread(calls_exit, null());
            Sleep(INFINITE)
        }
        if is(word, b"exit-twice") {
            _crt_atexit(Some(one));
            _crt_atexit(Some(exits_again));
            _crt_atexit(Some(two));
            exit(7)
        }
        if is(word, b"one-more") {
            _crt_atexit(Some(one));
            _crt_atexit(Some(one_more));
            _crt_atexit(Some(two));
            exit(7)
        }
        if is(word, b"many") {
            // More than any table has place for at first.
            let mut said = 0;
            for _ in 0..100 {
                said |= _crt_atexit(Some(counts))
            }
            says(b"a hundred times _crt_atexit", said);
            _crt_atexit(Some(one));
            _cexit();
            says(b"called", COUNT.load(SeqCst) as i32);
            ExitProcess(0)
        }
        if is(word, b"cexit") {
            asks_for_an_end();
            say(b"_cexit");
            _cexit();
            say(b"_cexit came back, and once more");
            _cexit();
            says(b"_crt_atexit after it", _crt_atexit(Some(three)));
            exit(7)
        }
        if is(word, b"c_exit") {
            asks_for_an_end();
            say(b"_c_exit");
            _c_exit();
            say(b"_c_exit came back");
            exit(7)
        }
        if is(word, b"callback-twice") {
            _register_thread_local_exe_atexit_callback(Some(hears));
            say(b"once is all right");
            _register_thread_local_exe_atexit_callback(Some(hears));
            say(b"and twice");
            exit(7)
        }
        say(b"it doesn't know this word");
        ExitProcess(97)
    }
}
static COUNT: AtomicU32 = AtomicU32::new(0);
unsafe extern "C" fn counts() {
    COUNT.fetch_add(1, SeqCst);
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}
