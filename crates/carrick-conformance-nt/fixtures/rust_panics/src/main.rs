//! A Rust program with its whole standard library that panics in many ways. Rust finds its way back with two functions of `vcruntime140.dll`,
//! `_CxxThrowException` and `__CxxFrameHandler3`, and this program asks what these two do.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - No proprietary Microsoft SDK or MSVC runtime dependencies: `start.rs` has what the kit would add, and `build.rs` makes empty files.
//! - It names functions of `vcruntime140.dll` and has none of them in it. That library comes with Microsoft's redistributable, and the machine that
//!   records needs it.
//! - Depends on `windows-sys` (MIT-licensed metadata) and on Rust's own library (MIT or Apache-2.0).
//!
//! The program says what it saw, in order, and never whether that is right.
//!
//! Without a word it asks everything that it can survive, and ends with 7. With one it ends in another way, and the exit code is the answer:
//! `nobody-takes-it`, `drop-panics`, `cant-unwind`. With `which-library` it says only which `vcruntime140.dll` it runs with.
//! With `current-exception` it asks that library's `__current_exception` and `__current_exception_context` on the way of a panic. No page says what these
//! two do, so it looks at what comes back as an address that may be wrong.

mod start;

use std::cell::RefCell;
use std::panic::{catch_unwind, panic_any, resume_unwind, AssertUnwindSafe};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::thread;
use windows_sys::core::{s, w, PCSTR};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, ReadProcessMemory, EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Says its name when it goes, and whether that is because of a panic.
struct Says(&'static str);
impl Drop for Says {
    fn drop(&mut self) {
        println!("  {} goes, panicking: {}", self.0, thread::panicking());
    }
}
/// What a panic had with it.
fn payload(what: &(dyn std::any::Any + Send)) -> String {
    match (what.downcast_ref::<&str>(), what.downcast_ref::<String>()) {
        (Some(text), _) => format!("a text, {text}"),
        (_, Some(text)) => format!("a string, {text}"),
        _ => match what.downcast_ref::<[u64; 5]>() {
            Some(five) => format!("five numbers, {five:?}"),
            None => "something else".into(),
        },
    }
}
fn asks(question: &str, what: impl FnOnce()) {
    println!("{question}");
    match catch_unwind(AssertUnwindSafe(what)) {
        Ok(()) => println!("  it came back"),
        Err(its) => println!("  caught {}", payload(&*its)),
    }
}

#[inline(never)]
fn deep(left: u32, seen: &AtomicU32) -> u32 {
    struct Counts<'a>(&'a AtomicU32);
    impl Drop for Counts<'_> {
        fn drop(&mut self) {
            self.0.fetch_add(1, SeqCst);
        }
    }
    let its = Counts(seen);
    if left == 0 {
        panic!("at the bottom")
    }
    deep(left - 1, seen) + its.0.load(SeqCst)
}
/// Enough of its own that it touches several pages.
#[inline(never)]
fn with_much_on_its_stack(nth: usize) -> u8 {
    let mut much = [0u8; 20_000];
    much[nth % 20_000] = 1;
    let _says = Says("much");
    std::hint::black_box(&mut much);
    if nth == 3 {
        panic!("with much on the stack")
    }
    much[nth]
}
/// Catches one panic and goes on with another, while the first one's frames are still there.
struct Catches;
impl Drop for Catches {
    fn drop(&mut self) {
        let caught = catch_unwind(|| {
            let _inner = Says("the inner one");
            panic!("a second one")
        });
        println!(
            "  while it goes: {}, panicking: {}",
            caught.is_err(),
            thread::panicking()
        );
    }
}

thread_local! {
    static OWN: RefCell<Option<Says>> = const { RefCell::new(None) };
}

fn frames() {
    asks("nothing happens", || ());
    asks("a text", || panic!("one"));
    asks("a string", || panic!("{} {}", "two", 2));
    asks("five numbers", || panic_any([1u64, 2, 3, 4, 5]));
    asks("three go", || {
        let _one = Says("one");
        let _two = Says("two");
        let three = Says("three");
        drop(three);
        let _four = Says("four");
        panic!("and then")
    });
    asks("a loop", || {
        for name in ["first", "second", "third"] {
            let _its = Says(name);
            if name == "second" {
                panic!("in the second")
            }
        }
    });
    let nothing: Vec<u32> = Vec::new();
    asks("an index", || {
        println!("{}", nothing[std::env::args().count()])
    });
    let seen = AtomicU32::new(0);
    asks("300 deep", || println!("{}", deep(300, &seen)));
    println!("  {} went", seen.load(SeqCst));
    asks("much on the stack", || {
        println!("{}", with_much_on_its_stack(3))
    });
}
fn again() {
    asks("caught, and another one", || {
        let its = catch_unwind(|| {
            let _one = Says("one");
            panic!("the first")
        });
        let _two = Says("two");
        panic!("after {}", payload(&*its.expect_err("it panics")))
    });
    asks("caught, and the same one goes on", || {
        let its = catch_unwind(|| panic_any([9u64; 5]));
        let _two = Says("two");
        resume_unwind(its.expect_err("it panics"))
    });
    asks("caught while another one is on its way", || {
        let _outer = Says("the outer one");
        let _catches = Catches;
        panic!("the first")
    });
    let mut sum = 0;
    for nth in 0..1000u64 {
        let its = catch_unwind(|| panic_any(nth));
        sum += its
            .expect_err("it panics")
            .downcast::<u64>()
            .map_or(0, |its| *its);
    }
    println!("a thousand: {sum}");
}
fn threads() {
    let ended = thread::spawn(|| {
        OWN.with(|own| *own.borrow_mut() = Some(Says("a thread's own")));
        let _one = Says("one");
        panic!("in a thread")
    });
    println!(
        "a thread: {}",
        ended
            .join()
            .map_or_else(|its| payload(&*its), |()| "well".into())
    );
    let ended: Vec<_> = (0..4u64)
        .map(|nth| {
            thread::spawn(move || {
                (0..100)
                    .filter(|n| catch_unwind(|| panic_any(n + nth)).is_err())
                    .count()
            })
        })
        .collect();
    let counts: Vec<_> = ended
        .into_iter()
        .map(|its| its.join().unwrap_or(0))
        .collect();
    println!("four threads at once: {counts:?}");
}

static LISTENS: AtomicBool = AtomicBool::new(false);
/// How the panic looks to Windows. Its addresses are said by where they lie.
unsafe extern "system" fn hears(what: *mut EXCEPTION_POINTERS) -> i32 {
    if LISTENS.load(SeqCst) {
        let its = &*(*what).ExceptionRecord;
        let told = its.ExceptionInformation;
        println!(
            "  Windows hears {:#x} flags {:#x} with {}: {:#x}, something {}, a table {}, the program {}",
            its.ExceptionCode as u32,
            its.ExceptionFlags,
            its.NumberParameters,
            told[0],
            told[1] != 0,
            told[2] > told[3] && told[2] - told[3] < 1 << 24,
            *(told[3] as *const u8) == b'M',
        );
    }
    0
}

/// The version that a library's file has in its record of the version (`VS_FIXEDFILEINFO`), behind a number that nothing else has. It looks for that
/// where the public file format says that a library's resources are.
unsafe fn version_of(library: *const u8) -> Option<[u16; 4]> {
    let word = |at: usize| library.add(at).cast::<u32>().read_unaligned();
    let heads = word(0x3c) as usize;
    // The third pair in the list of directories, which begins behind 24 and 112 bytes.
    let resources = heads + 24 + 112 + 2 * 8;
    let (begins, len) = (word(resources) as usize, word(resources + 4) as usize);
    let at = (begins..begins + len)
        .step_by(4)
        .find(|at| word(*at) == 0xfeef_04bd)?;
    let (high, low) = (word(at + 8), word(at + 12));
    Some([high, high << 16, low, low << 16].map(|its| (its >> 16) as u16))
}

/// Eight bytes from there, if there's anything.
unsafe fn read(at: u64) -> Option<u64> {
    let mut there = 0u64;
    let to = (&raw mut there).cast();
    let nobody = std::ptr::null_mut();
    let done = ReadProcessMemory(GetCurrentProcess(), at as *const _, to, 8, nobody);
    (done != 0).then_some(there)
}
/// What both say. They are found by their names, so the program starts without them too.
fn current(when: &str) {
    let says = |name: PCSTR| unsafe {
        let library = GetModuleHandleW(w!("vcruntime140.dll"));
        let Some(its) = GetProcAddress(library, name) else {
            return "isn't there";
        };
        let its: extern "C" fn() -> u64 = std::mem::transmute(its);
        match its() {
            0 => "null",
            place => match read(place) {
                None => "unreadable",
                Some(0) => "a place with 0",
                // Any record of an exception begins with its code, and this is the one of a panic.
                Some(there) => match read(there) {
                    Some(first) if first as u32 == 0xe06d_7363 => "a place with a panic's record",
                    Some(_) => "a place with an address",
                    None => "a place with something else",
                },
            },
        }
    };
    let (one, two) = (
        says(s!("__current_exception")),
        says(s!("__current_exception_context")),
    );
    println!("  {when}: {one}, {two}");
}
struct Asks(&'static str);
impl Drop for Asks {
    fn drop(&mut self) {
        current(self.0)
    }
}
fn the_current_one() {
    struct AndCatches;
    impl Drop for AndCatches {
        fn drop(&mut self) {
            asks("a second one meanwhile", || {
                let _its = Asks("on its way");
                panic!("the second")
            });
            current("the first is still on its way");
        }
    }
    current("before all");
    asks("a panic", || {
        let _its = Asks("on its way");
        panic!("the first")
    });
    current("afterwards");
    asks("a panic", || {
        let _its = AndCatches;
        panic!("the first")
    });
    current("afterwards");
    let other = thread::spawn(|| {
        current("on another thread");
        asks("a panic there", || {
            let _its = Asks("on its way");
            panic!("the first")
        });
        current("afterwards");
    });
    println!("  it came back: {}", other.join().is_ok());
}

fn main() -> ExitCode {
    // The words of a panic go elsewhere, with the place where it was.
    std::panic::set_hook(Box::new(|_| ()));
    match std::env::args().nth(1).as_deref() {
        None => (),
        Some("nobody-takes-it") => {
            let _one = Says("one");
            panic!("nobody takes it")
        }
        Some("drop-panics") => asks("a second one leaves while the first is on its way", || {
            struct Panics;
            impl Drop for Panics {
                fn drop(&mut self) {
                    panic!("the second")
                }
            }
            let _one = Says("one");
            let _panics = Panics;
            panic!("the first")
        }),
        Some("cant-unwind") => {
            extern "C" fn ends_here() {
                let _one = Says("one");
                panic!("it can't leave")
            }
            asks("through a function of C", || ends_here())
        }
        Some("which-library") => {
            let library = unsafe { GetModuleHandleW(w!("vcruntime140.dll")) };
            match unsafe { version_of(library.cast()) } {
                Some([one, two, three, four]) => {
                    println!("vcruntime140.dll {one}.{two}.{three}.{four}")
                }
                None => println!("it doesn't say its version"),
            }
            return ExitCode::SUCCESS;
        }
        Some("current-exception") => {
            the_current_one();
            return ExitCode::SUCCESS;
        }
        Some(_) => return ExitCode::from(2),
    }
    unsafe { AddVectoredExceptionHandler(1, Some(hears)) };
    LISTENS.store(true, SeqCst);
    asks("how it looks", || {
        let _one = Says("one");
        panic!("one")
    });
    LISTENS.store(false, SeqCst);
    frames();
    again();
    threads();
    ExitCode::from(7)
}
