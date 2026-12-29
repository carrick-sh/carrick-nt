//! Clean-room x86_64 Windows console fixture asking what a frame's handler hears of its own word when its frame is left a second time. The word is
//! `ScopeIndex` in `DISPATCHER_CONTEXT`: a handler writes there how far it has come. If an exception comes out of one of its parts, the frame is left once more,
//! and the handler has to go on behind that part.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output says what the program saw and never whether that is right: the recording from Windows is the answer.
//!
//! There are three frames with the same handler. Number 1 takes every exception, 2 and 3 are inside of it, and 3 calls what raises the first one.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    RaiseException, RtlUnwindEx, CONTEXT, DISPATCHER_CONTEXT, EXCEPTION_RECORD,
};
use windows_sys::Win32::System::Threading::ExitProcess;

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
    fn new() -> Self {
        Line {
            bytes: [0; 256],
            len: 0,
        }
    }

    unsafe fn say(mut self) {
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

macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line::new();
        let _ = write!(line, $($text)*);
        line.say();
    }};
}

macro_rules! frame {
    ($name:literal, $number:literal, $calls:literal, $lands:literal) => {
        global_asm!(
            concat!(".globl ", $name),
            concat!(".seh_proc ", $name),
            concat!($name, ":"),
            "sub rsp, 0x28",
            ".seh_stackalloc 0x28",
            ".seh_endprologue",
            concat!("call ", $calls),
            "nop",
            concat!(".globl ", $lands),
            concat!($lands, ":"),
            "add rsp, 0x28",
            "ret",
            ".seh_handler heard, @except, @unwind",
            ".seh_handlerdata",
            concat!(".long ", $number),
            ".text",
            ".seh_endproc",
        );
    };
}
frame!("frame_1", 1, "frame_2", "lands_1");
frame!("frame_2", 2, "frame_3", "lands_2");
frame!("frame_3", 3, "raises_first", "lands_3");
extern "system" {
    fn frame_1();
    fn lands_1();
}
#[no_mangle]
unsafe extern "system" fn raises_first() {
    RaiseException(FIRST, 0, 0, null());
}
const FIRST: u32 = 0xe000_0001;
/// The next exceptions have the numbers after that one.
static NEXT: AtomicU32 = AtomicU32::new(0);
/// "EXCEPTION_UNWINDING" and "EXCEPTION_EXIT_UNWIND" in the public header.
const LEFT: u32 = 0x2 | 0x4;

/// What a handler does in one pass, for as long as it has something left.
struct Plan {
    /// Which frames write into the word, each a number of its own: bit 2 for frame 2, and so on.
    writes: u32,
    /// Which frame raises another exception, and how often.
    raises: u32,
    times: AtomicU32,
}
impl Plan {
    const fn new(writes: u32, raises: u32, times: u32) -> Plan {
        Plan {
            writes,
            raises,
            times: AtomicU32::new(times),
        }
    }
    unsafe fn goes(&self, who: u32, told: *mut DISPATCHER_CONTEXT) {
        if self.writes & 1 << who != 0 {
            (*told).ScopeIndex += 10 + who;
            say!("    it writes {}", (*told).ScopeIndex);
        }
        if self.raises == who && self.times.load(SeqCst) > 0 {
            self.times.fetch_sub(1, SeqCst);
            say!("    it raises another");
            RaiseException(NEXT.fetch_add(1, SeqCst), 0, 0, null());
        }
    }
}
struct Question {
    text: &'static str,
    /// When a frame is asked whether it takes the exception, and when it's left.
    asked: Plan,
    left: Plan,
}
const ALL: u32 = 1 << 1 | 1 << 2 | 1 << 3;
const NOTHING: Plan = Plan::new(0, 0, 0);
static QUESTIONS: [Question; 7] = [
    Question {
        text: "each frame writes when it's asked, and again when it's left",
        asked: Plan::new(ALL, 0, 0),
        left: Plan::new(ALL, 0, 0),
    },
    Question {
        text: "an exception comes out of frame 2 as it's left",
        asked: NOTHING,
        left: Plan::new(1 << 2, 2, 1),
    },
    Question {
        text: "  three times",
        asked: NOTHING,
        left: Plan::new(1 << 2, 2, 3),
    },
    Question {
        text: "  and every frame writes",
        asked: NOTHING,
        left: Plan::new(ALL, 2, 1),
    },
    Question {
        text: "  and nobody writes",
        asked: NOTHING,
        left: Plan::new(0, 2, 1),
    },
    Question {
        text: "it comes out of frame 3",
        asked: NOTHING,
        left: Plan::new(ALL, 3, 2),
    },
    Question {
        text: "it comes out of frame 2 as that is asked",
        asked: Plan::new(ALL, 2, 1),
        left: Plan::new(ALL, 0, 0),
    },
];
static NOW: AtomicU32 = AtomicU32::new(0);

#[no_mangle]
unsafe extern "system" fn heard(
    record: *mut EXCEPTION_RECORD,
    frame: *mut c_void,
    _context: *mut CONTEXT,
    told: *mut DISPATCHER_CONTEXT,
) -> u32 {
    let who = *((*told).HandlerData as *const u32);
    let (code, flags) = ((*record).ExceptionCode as u32, (*record).ExceptionFlags);
    let is_left = flags & LEFT != 0;
    say!(
        "  frame {} hears {:#010x} flags {:#x}, its word is {}",
        who,
        code,
        flags,
        (*told).ScopeIndex
    );
    let question = &QUESTIONS[NOW.load(SeqCst) as usize];
    if is_left {
        question.left.goes(who, told);
    } else {
        question.asked.goes(who, told);
        if who == 1 {
            say!("  frame 1 takes it");
            RtlUnwindEx(
                frame,
                lands_1 as *const c_void,
                record,
                null(),
                (*told).ContextRecord,
                (*told).HistoryTable,
            );
        }
    }
    // "ExceptionContinueSearch".
    1
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        for (nth, question) in QUESTIONS.iter().enumerate() {
            say!("{}", question.text);
            NOW.store(nth as u32, SeqCst);
            NEXT.store(FIRST + 1, SeqCst);
            frame_1();
            say!("  it goes on in frame 1");
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}
