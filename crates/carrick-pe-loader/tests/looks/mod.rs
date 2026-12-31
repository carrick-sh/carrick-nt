//! Which bytes of a file the reader may look at. The reader itself shows that: the file lies in memory that nobody may read. Whoever touches a
//! page all the same is stopped by the CPU, the page is noted, and from then on it can be read. Whoever writes there ends.
use carrick_wire::wrong;
use std::{
    io, ptr, slice,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
        Mutex, Once,
    },
};

const PAGES: usize = 1 << 12;
static TOUCHED: [AtomicBool; PAGES] = [const { AtomicBool::new(false) }; PAGES];
/// Where the file lies, how long that is, and how long a page. A length of 0 says that there is none.
static AT: AtomicUsize = AtomicUsize::new(0);
static LEN: AtomicUsize = AtomicUsize::new(0);
static PAGE: AtomicUsize = AtomicUsize::new(0);
/// One file at a time.
static TURN: Mutex<()> = Mutex::new(());

/// Runs on the thread that has touched a page.
extern "C" fn touched(signal: libc::c_int, what: *mut libc::siginfo_t, _: *mut libc::c_void) {
    // SAFETY: the system gives it, and both signals have an address.
    let at = unsafe { (*what).si_addr() }.addr();
    let (from, len, page) = (AT.load(SeqCst), LEN.load(SeqCst), PAGE.load(SeqCst));
    if let Some(offset) = at.checked_sub(from).filter(|offset| *offset < len) {
        let nth = offset / page;
        let was_noted = TOUCHED[nth].swap(true, SeqCst);
        let start = ptr::with_exposed_provenance_mut(from + nth * page);
        // It can be read once it's noted, so then this was a write. Letting it run again would never end.
        // SAFETY: it's a page of our own mapping.
        if !was_noted && unsafe { libc::mprotect(start, page, libc::PROT_READ) } == 0 {
            return;
        }
    }
    // It isn't a look at the file. The instruction runs again, and then it ends the test as it would have without us.
    // SAFETY: that is what the signal does without a handler.
    unsafe { libc::signal(signal, libc::SIG_DFL) };
}
fn succeeds(done: libc::c_int) {
    assert_eq!(done, 0, "{}", io::Error::last_os_error());
}
fn hears_of_faults() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: all zero is a good beginning for this one, and the handler has the form that `SA_SIGINFO` wants.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = touched as *const () as usize;
            action.sa_flags = libc::SA_SIGINFO;
            for signal in [libc::SIGSEGV, libc::SIGBUS] {
                succeeds(libc::sigaction(signal, &action, ptr::null_mut()));
            }
        }
    })
}

/// How far the file moves from one read to the next. Every power of two is right: a smaller one leaves out a few more bytes and takes longer.
const STEP: usize = 64;

/// All bytes that `reads` looks at, and some beside them.
///
/// The CPU only tells the page. So the file is read many times, and begins somewhere else in a page each time. A byte that is looked at lies in
/// a page that was touched every time, so none is missing. One that nobody looks at can be here too, if it lies between two others that are
/// less than a page apart.
///
/// `reads` has to stay with one thread. If two touch the same page at once, both are stopped, and the second one looks like a write then. That
/// would end a good test.
pub fn looked_at(file: &[u8], mut reads: impl FnMut(&[u8])) -> Vec<usize> {
    let _turn = TURN.lock().expect("nobody has failed before");
    hears_of_faults();
    // SAFETY: this only asks for a number.
    let page = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).expect("a page");
    let mut looked: Vec<_> = (0..file.len()).collect();
    for before in (0..page).step_by(STEP) {
        reads_at(file, before, page, &mut reads);
        let last = TOUCHED.iter().rposition(|one| one.load(SeqCst));
        let forgets = |nth| wrong!(TheLastPageIsForgotten) && Some(nth) == last;
        looked.retain(|at| {
            let nth = (before + at) / page;
            TOUCHED[nth].load(SeqCst) && !forgets(nth)
        })
    }
    looked
}
/// The file begins so many bytes behind the beginning of a page.
fn reads_at(file: &[u8], before: usize, page: usize, reads: &mut impl FnMut(&[u8])) {
    let len = (before + file.len()).next_multiple_of(page);
    assert!(len / page <= PAGES, "a file of {} bytes", file.len());
    TOUCHED.iter().for_each(|one| one.store(false, SeqCst));
    // SAFETY: new memory, which nobody else knows, with room for all of the file. It's copied before nobody may read there any more. The slice
    // ends before the memory goes.
    unsafe {
        let write = libc::PROT_READ | libc::PROT_WRITE;
        let kind = libc::MAP_PRIVATE | libc::MAP_ANON;
        let at = libc::mmap(ptr::null_mut(), len, write, kind, -1, 0);
        assert_ne!(at, libc::MAP_FAILED, "{}", io::Error::last_os_error());
        let its: *mut u8 = at.cast::<u8>().add(before);
        ptr::copy_nonoverlapping(file.as_ptr(), its, file.len());
        PAGE.store(page, SeqCst);
        AT.store(at.expose_provenance(), SeqCst);
        LEN.store(len, SeqCst);
        succeeds(libc::mprotect(at, len, libc::PROT_NONE));
        reads(slice::from_raw_parts(its, file.len()));
        LEN.store(0, SeqCst);
        succeeds(libc::munmap(at, len));
    }
}

/// How a process of its own ends in which `reads` gets the file: the signal.
pub fn ends_with(file: &[u8], mut reads: impl FnMut(&[u8])) -> libc::c_int {
    hears_of_faults();
    // SAFETY: this only asks for a number.
    let page = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).expect("a page");
    // SAFETY: the new process has one thread, and takes no lock that another thread may have had. If it would go on for ever, it ends with
    // another signal after two seconds of its own.
    unsafe {
        let child = libc::fork();
        assert!(child >= 0, "{}", io::Error::last_os_error());
        if child == 0 {
            let limit = libc::rlimit {
                rlim_cur: 2,
                rlim_max: 4,
            };
            if libc::setrlimit(libc::RLIMIT_CPU, &limit) == 0 {
                reads_at(file, 0, page, &mut reads);
            }
            libc::_exit(1)
        }
        let mut how = 0;
        assert_eq!(libc::waitpid(child, &mut how, 0), child);
        assert!(libc::WIFSIGNALED(how), "it goes on");
        libc::WTERMSIG(how)
    }
}
