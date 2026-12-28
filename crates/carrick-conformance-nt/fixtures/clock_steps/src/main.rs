//! Clean-room x86_64 Windows console fixture that measures how often the clock moves in the page that
//! every program can read, and how far each time.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!   The address of the page is the one that Go's runtime (BSD license) reads, and its fields are on
//!   Microsoft Learn under `KUSER_SHARED_DATA`.
//!
//! **What it prints is a measurement and no recording:** the times differ in each run and on each
//! machine. A person runs it and reads it. It takes about a minute.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, Ordering::SeqCst};
use windows_sys::core::{s, w};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows_sys::Win32::System::Threading::{CreateThread, ExitProcess, Sleep};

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
macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line { bytes: [0; 256], len: 0 };
        let _ = write!(line, $($text)*);
        let _ = line.write_str("\r\n");
        let mut written = 0u32;
        WriteFile(
            GetStdHandle(STD_OUTPUT_HANDLE),
            line.bytes.as_ptr(),
            line.len as u32,
            &mut written,
            null_mut(),
        );
    }};
}

const PAGE: usize = 0x7ffe_0000;
/// Low half, high half, and the high half again.
unsafe fn halves(at: usize) -> u64 {
    let half = |offset: usize| ((PAGE + at + offset) as *const u32).read_volatile();
    loop {
        let (high, low, again) = (half(4), half(0), half(8));
        if high == again {
            return u64::from(high) << 32 | u64::from(low);
        }
    }
}
unsafe fn since_the_start() -> u64 {
    halves(8)
}
unsafe fn wall() -> u64 {
    halves(0x14)
}
unsafe fn ticks() -> u64 {
    halves(0x320)
}
/// By a counter that has nothing to do with the page, in microseconds.
unsafe fn now() -> u64 {
    let (mut count, mut frequency) = (0, 1);
    QueryPerformanceCounter(&mut count);
    QueryPerformanceFrequency(&mut frequency);
    (count as u128 * 1_000_000 / frequency as u128) as u64
}

const MOST: usize = 1 << 15;
/// Too long for the stack. Only the first thread uses them.
static mut BETWEEN: [u32; MOST] = [0; MOST];
static mut GROWS: [u32; MOST] = [0; MOST];

/// The sort of `core` needs a library of C. This one is Shell's.
fn sort(all: &mut [u32]) {
    let mut gap = all.len() / 2;
    while gap > 0 {
        for from in gap..all.len() {
            let mut at = from;
            while at >= gap && all[at - gap] > all[at] {
                all.swap(at - gap, at);
                at -= gap;
            }
        }
        gap /= 2;
    }
}
/// For three seconds: how long it is from one change to the next, and by how much the value grows.
unsafe fn measures(which: &str, unit: &str, read: unsafe fn() -> u64) {
    let (between, grows) = (&mut *(&raw mut BETWEEN), &mut *(&raw mut GROWS));
    let mut count = 0;
    let end = now() + 3_000_000;
    let mut value = read();
    // The first change only says when to begin.
    let mut since = None;
    while count < MOST {
        let new = read();
        if new != value {
            let at = now();
            if let Some(since) = since {
                between[count] = (at - since) as u32;
                grows[count] = new.wrapping_sub(value) as u32;
                count += 1;
            }
            (value, since) = (new, Some(at));
            if at > end {
                break;
            }
        } else if now() > end + 1_000_000 {
            break;
        }
    }
    if count == 0 {
        say!("  {}: it never moved", which);
        return;
    }
    let (between, grows) = (&mut between[..count], &mut grows[..count]);
    sort(between);
    sort(grows);
    let of = |all: &[u32]| {
        (
            all[0],
            all[count / 2],
            all[count * 99 / 100],
            all[count - 1],
        )
    };
    let (least, usual, high, most) = of(between);
    say!(
        "  {}: {} changes. Between two, in microseconds: least {} usual {} one in 100 {} most {}",
        which,
        count,
        least,
        usual,
        high,
        most
    );
    let (least, usual, high, most) = of(grows);
    say!(
        "    it grows by, in {}: least {} usual {} one in 100 {} most {}",
        unit,
        least,
        usual,
        high,
        most
    );
}
/// How old the page is when a sleep ends, by the page itself.
unsafe fn sleeps() {
    let (mut short, mut least) = (0, u64::MAX);
    for _ in 0..200 {
        let before = since_the_start();
        Sleep(5);
        let slept = since_the_start() - before;
        short += u32::from(slept < 50_000);
        least = least.min(slept);
    }
    say!(
        "  Sleep(5), 200 times: {} seem shorter by the page, the shortest is {} of 100 ns",
        short,
        least
    );
}
unsafe fn all(when: &str) {
    say!("{}", when);
    measures("time since the start", "100 ns", since_the_start);
    measures("wall time", "100 ns", wall);
    measures("ticks", "ticks", ticks);
    sleeps();
}

static BUSY: AtomicBool = AtomicBool::new(true);
unsafe extern "system" fn computes(_: *mut c_void) -> u32 {
    while BUSY.load(SeqCst) {
        core::hint::spin_loop()
    }
    0
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let mut info: SYSTEM_INFO = zeroed();
        GetSystemInfo(&mut info);
        let step = (PAGE as *const u32).add(1).read_volatile();
        say!(
            "CPUs: {}, TickCountMultiplier: {:#x}",
            info.dwNumberOfProcessors,
            step
        );
        all("alone");
        for _ in 0..info.dwNumberOfProcessors {
            CreateThread(null(), 0, Some(computes), null(), 0, null_mut());
        }
        all("with a busy thread for each CPU");
        BUSY.store(false, SeqCst);

        // Not every Windows has this library.
        let library = LoadLibraryW(w!("winmm.dll"));
        let begins = if library.is_null() {
            None
        } else {
            GetProcAddress(library, s!("timeBeginPeriod"))
        };
        if let Some(begins) = begins {
            let begins: unsafe extern "system" fn(u32) -> u32 = core::mem::transmute(begins);
            say!("timeBeginPeriod(1): {}", begins(1));
            all("with a period of 1 ms");
        } else {
            say!("there is no timeBeginPeriod");
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}
