//! Each thread's list of its own data (`gs:[0x58]`), and that data for libraries that come late. Who changes what, and when, is in `carrick_nt_user::late::data`, with a model of every order. Here is
//! the memory.
//!
//! **A list has its words from the thread's first step on, one for each file that a program can have.** So it never moves, and the program's own code reads it without a call.
//!
//! **Order:** the turn, then the lock here, then our kernel.
use crate::{
    heap::{carrick_heap_back, carrick_heap_take},
    own_data::copies,
    threads::{block, our_parameters},
    told::Kernel,
};
use carrick_nt_abi::GuestVa;
use carrick_nt_user::{
    late::data::{a_file_comes, a_file_goes, a_thread_comes, a_thread_goes, Chain, Number},
    LateData, Shared64, SmallLock, Word,
};

/// One thread's list, in the program's memory.
#[repr(C)]
pub(crate) struct List {
    /// The program finds these by itself.
    pub(crate) words: [Shared64; Number::ALL],
    /// Which list hangs behind this one.
    behind: Shared64,
    /// What the thread runs, and with what. Whoever makes it writes that down here.
    pub(crate) runs: GuestVa,
    pub(crate) argument: GuestVa,
}
/// A library with data: what that begins with, in its own memory, and how long it is.
#[derive(Clone, Copy)]
pub(crate) struct First {
    pub(crate) at: GuestVa,
    /// Bare: a count of bytes.
    pub(crate) copied: u64,
    pub(crate) data: LateData,
}
/// The words of a [`First`], and before them whether there is one.
type Given = [Shared64; 5];
static GIVEN: [Given; Number::ALL] = [const { [const { Shared64::new(0) }; 5] }; Number::ALL];
/// The first list in the chain.
static FIRST: Shared64 = Shared64::new(0);
static LOCK: SmallLock<Shared64> = SmallLock::new(Shared64::new(0));

/// Whoever has the lock.
struct Lists;
impl Lists {
    fn with<T>(does: impl FnOnce(&mut Lists) -> T) -> T {
        LOCK.takes_alone(&Kernel);
        let its = does(&mut Lists);
        LOCK.gives_alone(&Kernel);
        its
    }
}
#[derive(Clone, Copy)]
struct Its(&'static List);
impl PartialEq for Its {
    fn eq(&self, other: &Its) -> bool {
        core::ptr::eq(self.0, other.0)
    }
}
impl Its {
    fn at(at: u64) -> Option<Its> {
        // SAFETY: a list that hangs here was made here, and goes only after it has been taken out.
        unsafe { (at as *const List).as_ref() }.map(Its)
    }
    fn place(self) -> u64 {
        core::ptr::from_ref(self.0) as u64
    }
}
impl Chain for Lists {
    type List = Its;
    type File = First;
    type Block = GuestVa;
    fn first_late(&self) -> usize {
        // SAFETY: nobody changes it.
        unsafe { (*our_parameters()).above_stacks.files as usize }
    }
    fn given(&self, number: Number) -> Option<First> {
        let [is_given, at, copied, len, says] = GIVEN.get(number.place())?;
        (is_given.now() != 0).then_some(())?;
        Some(First {
            at: GuestVa::new(at.now()),
            copied: copied.now(),
            data: LateData::new(len.now(), says.now() as u32)?,
        })
    }
    fn gives(&mut self, number: Number, to: Option<First>) {
        let Some(its) = GIVEN.get(number.place()) else {
            return;
        };
        let words = to.map_or([0; 5], |to| {
            let (len, says) = to.data.words();
            [1, to.at.as_u64(), to.copied, len, says.into()]
        });
        for (its, word) in its.iter().zip(words) {
            its.is(word)
        }
    }
    fn behind(&self, list: Option<Its>) -> Option<Its> {
        let place = list.map_or(&FIRST, |its| &its.0.behind);
        Its::at(place.now())
    }
    fn joins(&mut self, before: Option<Its>, behind: Option<Its>) {
        let place = before.map_or(&FIRST, |its| &its.0.behind);
        place.is(behind.map_or(0, Its::place))
    }
    fn makes(&mut self, its: First) -> Option<GuestVa> {
        let block = carrick_heap_take(its.data.room(), 1);
        let at = its.data.begins(block).filter(|_| !block.is_null())?;
        // SAFETY: the block is new, and has room for its own address and all of the data. The library's first bytes are there: its number is given, or it's just being loaded.
        unsafe {
            word_before(at).write(block);
            copies(its.at, at, its.copied)
        }
        Some(at)
    }
    fn gives_back(&mut self, data: GuestVa) {
        // SAFETY: `makes` has written it.
        carrick_heap_back(unsafe { *word_before(data) });
    }
    fn word(&self, list: Its, number: Number) -> Option<GuestVa> {
        let its = list.0.words.get(number.place())?;
        Some(GuestVa::new(its.now())).filter(|its| !its.is_null())
    }
    fn stores(&mut self, list: Its, number: Number, block: Option<GuestVa>) {
        if let Some(its) = list.0.words.get(number.place()) {
            its.is(block.unwrap_or(GuestVa::NULL).as_u64())
        }
    }
}
/// Where the data's block says where it begins.
fn word_before(data: GuestVa) -> *mut GuestVa {
    (data.as_u64() as *mut GuestVa).wrapping_sub(1)
}

/// The list of a thread that will come, with its data for each library that has come late. `None` if there is no memory for all of it.
pub(crate) fn new(runs: GuestVa, argument: GuestVa) -> Option<GuestVa> {
    let at = carrick_heap_take(size_of::<List>() as u64, 1);
    if at.is_null() {
        return None;
    }
    let to = at.as_u64() as *mut List;
    // SAFETY: the block is new, and all zeros. That is a list with nothing in it.
    let its = unsafe {
        (*to).runs = runs;
        (*to).argument = argument;
        Its(&*to)
    };
    if Lists::with(|all| a_thread_comes(all, its)) {
        return Some(at);
    }
    carrick_heap_back(at);
    None
}
/// Its thread never came, or has run its last code that could read it.
pub(crate) fn goes(list: GuestVa) {
    let Some(its) = Its::at(list.as_u64()) else {
        return;
    };
    Lists::with(|all| a_thread_goes(all, its));
    carrick_heap_back(list);
}
/// This thread has come to its end, and has the turn. Whatever still runs on it finds no list.
///
/// A thread that somebody has made without our `CreateThread` never had one.
pub(crate) fn mine_goes() {
    // SAFETY: the block is there, and nobody else touches this word.
    let list = unsafe { core::mem::replace(&mut (*block()).thread_local, GuestVa::NULL) };
    goes(list)
}
/// A library that has come late has its data now, in each thread. `None` if there is no memory for all of it. Then nobody has any.
pub(crate) fn file_comes(its: First) -> Option<Number> {
    Lists::with(|all| a_file_comes(all, its))
}
/// Nobody has it any more, and the number is free. Only after this may the library's own memory go.
pub(crate) fn file_goes(number: Number) {
    Lists::with(|all| a_file_goes(all, number))
}
