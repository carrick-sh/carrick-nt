//! The one call that an end of a pipe is busy with, and what decides how it ends.
//!
//! **Whoever has the end's turn has its call here,** and nobody else begins one meanwhile. The call asks here before each step, and it ends in the
//! hold that says how. What it says is what everybody hears: the program that called, whoever cancels it, and whoever closes the handle.
//!
//! **A write is over once no more than the pipe's size is left to read,** counted up to its last byte. So these count bytes. The core's pipe counts
//! pages, and has so many that a full one has more bytes in it than the size.
//!
//! `model.rs` takes this file through every order of a few calls.
use crate::threads::ThreadNr;
use carrick_nt_abi::NtHandle;
use carrick_wire::wrong;

/// A place in all that ever goes through a pipe.
///
/// Bare: a count of bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Place(u64);
impl Place {
    const START: Place = Place(0);
    /// Bare: a count of bytes.
    fn after(self, bytes: u64) -> Place {
        Place(self.0.saturating_add(bytes))
    }
    /// Bare: a count of bytes.
    fn before(self, bytes: u64) -> Place {
        Place(self.0.saturating_sub(bytes))
    }
}
/// Which call. No two of an end's calls have the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Number(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Mark {
    None,
    Cancelled,
}
/// By which handle a call comes, or which one is closed. Another program may well have the same number, and for the same end: a new program gets its maker's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct By {
    pub(crate) program: ThreadNr,
    pub(crate) handle: NtHandle,
}
impl By {
    fn is(self, other: By) -> bool {
        self.handle == other.handle && self.has(other.program)
    }
    fn has(self, program: ThreadNr) -> bool {
        self.program == program || wrong!(AHandleIsOfAnyProgram)
    }
}
/// `W` is the thread, and `E` is where whoever waits for the call's end hears of it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Call<W, E> {
    number: Number,
    who: W,
    by: By,
    mark: Mark,
    heard_by: Option<E>,
}
/// How a call has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum How {
    Done,
    Cancelled,
    /// Nobody has the other end any more.
    OthersGone,
    /// Its thread is killed, or its memory isn't there.
    CutOff,
}
/// What came of a wish to cancel a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cancels<W, E> {
    /// There is nothing to cancel.
    Nothing,
    /// The thread has to hear of it, and says there how its call ended.
    Asked(W, E),
}

/// One end, and its call.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Calls<W, E> {
    now: Option<Call<W, E>>,
    next: Number,
}
impl<W: Clone, E: Clone> Calls<W, E> {
    pub(crate) const fn new() -> Self {
        Calls {
            now: None,
            next: Number(0),
        }
    }
    /// The end's turn is this thread's, and here is its call.
    pub(crate) fn begins(&mut self, who: W, by: By) {
        let number = self.next;
        self.next = Number(number.0.saturating_add(1));
        self.now = Some(Call {
            number,
            who,
            by,
            mark: Mark::None,
            heard_by: None,
        });
    }
    pub(crate) fn is_cancelled(&self) -> bool {
        (self.now.as_ref()).is_some_and(|call| call.mark == Mark::Cancelled)
    }
    /// Which one there is, if this is its thread. Whoever only waits for the turn has none.
    pub(crate) fn number_of(&self, is_who: impl Fn(&W) -> bool) -> Option<Number> {
        let its = self.now.as_ref();
        let its = its.filter(|call| is_who(&call.who) || wrong!(ASignpostIsBelieved))?;
        Some(its.number)
    }
    /// Marks it if it's still this one, and says so. Nobody waits for its end.
    pub(crate) fn is_marked(&mut self, number: Number) -> bool {
        match &mut self.now {
            Some(call) if call.number == number => {
                call.mark = Mark::Cancelled;
                true
            }
            Some(_) | None => false,
        }
    }
    /// Which one there is, if it is one of this program. Nobody cancels another program's.
    pub(crate) fn number(&self, program: ThreadNr) -> Option<Number> {
        let its = self.now.as_ref().filter(|call| call.by.has(program))?;
        Some(its.number)
    }
    /// If it's still this one. `place` is the caller's, and nobody uses it if somebody else waits for the same end already.
    pub(crate) fn cancels(&mut self, number: Number, place: E) -> Cancels<W, E> {
        match &mut self.now {
            Some(call) if call.number == number || wrong!(ACancelIsForAnybody) => {
                call.mark = Mark::Cancelled;
                if wrong!(OnlyTheLastCancellerHears) {
                    call.heard_by = None
                }
                let place = call.heard_by.get_or_insert(place).clone();
                Cancels::Asked(call.who.clone(), place)
            }
            Some(_) | None => Cancels::Nothing,
        }
    }
    /// Somebody closes this handle. If the call came by it, whoever closes waits for the call's end.
    pub(crate) fn closes(&mut self, by: By, place: E) -> Option<E> {
        let call = self.now.as_mut().filter(|call| call.by.is(by))?;
        if wrong!(ACloseWaitsForNobody) {
            return None;
        }
        Some(call.heard_by.get_or_insert(place).clone())
    }
    /// It's over. Whoever waits for that hears it there.
    pub(crate) fn ends(&mut self) -> Option<E> {
        self.now.take()?.heard_by
    }
}

/// Bytes of writes that failed. They stay in the pipe, and on Windows they don't.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Left {
    /// Bare: a count of bytes.
    bytes: u64,
    until: Place,
}
/// How far a write has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum In {
    Some,
    /// And there is no page for the rest just now.
    NoRoom,
    All,
}
/// What a write does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Next<E> {
    /// It puts more into the pipe, and may sleep until there is a page.
    Puts,
    /// The same without a sleep.
    PutsAtOnce,
    /// Until [`Writes::is_over`] or a cancel.
    Waits,
    /// It counts what is in the pipe, and says that to [`Writes::has_counted`].
    Counts,
    Over(How, Option<E>),
}
/// What a flush does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NextOfAFlush<E> {
    /// It counts what is in the pipe, and comes back with that.
    Counts,
    /// Until [`Writes::is_over`] or a cancel.
    Waits,
    Over(How, Option<E>),
}
/// Whether the writing end's call is a flush. It's a write of nothing that waits until the pipe is empty.
///
/// **It may be over late, and never early:** a server that flushes and then goes would lose bytes. So it doesn't go by our numbers, which leave out a write that goes on just now
/// or has gone with its program. It counts what is there after each read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Flush {
    No,
    /// Somebody may have read since the last count, or nobody has counted yet.
    HasNews,
    HasCounted,
}
/// The writing end.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Writes<W, E> {
    pub(crate) calls: Calls<W, E>,
    /// Bare: a count of bytes.
    size: u64,
    /// So far all writes have come that are over.
    put: Place,
    read: Place,
    left: Left,
    nobody_reads: bool,
    /// As the call has said last.
    how_far: In,
    /// Once so far is read, this write is over. It never changes during a call: once it's reached, it stays so.
    over_at: Place,
    /// Somebody has read, and nobody knows how much. The next step of a call counts what is left.
    is_unsure: bool,
    flush: Flush,
}
impl<W: Clone, E: Clone> Writes<W, E> {
    /// Bare: a count of bytes.
    pub(crate) const fn new(size: u64) -> Self {
        Writes {
            calls: Calls::new(),
            size,
            put: Place::START,
            read: Place::START,
            left: Left {
                bytes: 0,
                until: Place::START,
            },
            nobody_reads: false,
            how_far: In::Some,
            over_at: Place::START,
            is_unsure: false,
            flush: Flush::No,
        }
    }
    /// Says no if nobody reads any more. Then there is no call.
    ///
    /// Bare: `len` counts bytes.
    pub(crate) fn begins(&mut self, who: W, by: By, len: u64) -> bool {
        if self.nobody_reads {
            return false;
        }
        let over_at = self.put.after(len).before(self.size);
        // What a failed write has left counts for nobody. If some of it may lie
        // right before this place or behind it, this write is over as if all of it did. So it may be over early, and never late.
        self.over_at = if over_at <= self.left.until && !wrong!(LeftoversCount) {
            over_at.before(self.left.bytes)
        } else {
            over_at
        };
        self.how_far = In::Some;
        self.calls.begins(who, by);
        true
    }
    /// The same for a flush. It begins also if nobody reads any more, because all may be read.
    pub(crate) fn begins_to_flush(&mut self, who: W, by: By) {
        self.flush = Flush::HasNews;
        self.calls.begins(who, by)
    }
    /// What the flush does next. If it's over, it has ended in this hold.
    ///
    /// Bare: `left` is how many bytes are in the pipe, if it has counted since its last step.
    pub(crate) fn flushes_on(&mut self, left: Option<u64>) -> NextOfAFlush<E> {
        let how = match left {
            None => {
                self.flush = Flush::HasCounted;
                return NextOfAFlush::Counts;
            }
            Some(0) => How::Done,
            Some(left) if left <= self.size && wrong!(AFlushGoesByTheSize) => How::Done,
            Some(_) if self.read >= self.put && wrong!(AFlushGoesByOurNumbers) => How::Done,
            // Somebody has read since. That may have been the rest, and then neither a cancel nor the other side's end counts.
            Some(_) if self.flush == Flush::HasNews && !wrong!(ALateReadIsNoNews) => {
                self.flush = Flush::HasCounted;
                return NextOfAFlush::Counts;
            }
            Some(_) if self.calls.is_cancelled() => How::Cancelled,
            Some(_) if self.nobody_reads => How::OthersGone,
            Some(_) => return NextOfAFlush::Waits,
        };
        NextOfAFlush::Over(how, self.ends(how, 0))
    }
    fn has_news(&mut self) {
        if self.flush == Flush::HasCounted && !wrong!(AReadTellsNoFlush) {
            self.flush = Flush::HasNews
        }
    }
    /// So many have been read.
    ///
    /// Bare: a count of bytes.
    pub(crate) fn are_read(&mut self, bytes: u64) {
        if !wrong!(AReadTellsNoWrite) {
            self.read = self.read.after(bytes)
        }
        self.has_news()
    }
    /// An operation that no call waits for has put so many into the pipe. If a write that waits has begun before this is said, that one may be over early, and
    /// never late.
    ///
    /// Bare: a count of bytes.
    pub(crate) fn are_put(&mut self, bytes: u64) {
        self.put = self.put.after(bytes)
    }
    /// A read has gone with its program before anybody was told of its end, and it may have taken some bytes along.
    pub(crate) fn may_be_read(&mut self) {
        self.is_unsure = true;
        self.has_news()
    }
    /// Whether a write that waits has to count.
    pub(crate) fn is_unsure(&self) -> bool {
        self.is_unsure && self.flush == Flush::No
    }
    /// So many are in the pipe, of all that has ever been put there. A write that has gone without a word isn't in our numbers. Then this says too little for as long as its
    /// bytes are there, and once the pipe is empty it's right.
    ///
    /// Bare: both count bytes, and `put` is what this call has put into the pipe.
    pub(crate) fn has_counted(&mut self, put: u64, left: u64) {
        self.read = self.read.max(self.put.after(put).before(left))
    }
    pub(crate) fn nobody_reads(&mut self) {
        self.nobody_reads = true
    }
    /// For a call that waits with all its bytes in the pipe. A flush has to count once more by then.
    pub(crate) fn is_over(&self) -> bool {
        let is_read = match self.flush {
            Flush::No => self.read >= self.over_at,
            Flush::HasNews => true,
            Flush::HasCounted => false,
        };
        is_read || self.nobody_reads
    }
    /// What the call does next. If it's over, it has ended in this hold.
    ///
    /// Bare: `put` counts the bytes that it has put into the pipe.
    pub(crate) fn goes_on(&mut self, how_far: In, put: u64) -> Next<E> {
        self.how_far = how_far;
        if core::mem::take(&mut self.is_unsure) {
            return Next::Counts;
        }
        let reached = self.read >= self.over_at;
        let how = match how_far {
            In::All if reached => How::Done,
            In::Some | In::NoRoom if reached && self.nobody_reads => How::Done,
            In::Some if reached && wrong!(TheRestIsLeftOut) => How::Done,
            // The rest first, because it says that all are written.
            In::Some if reached && self.calls.is_cancelled() => return Next::PutsAtOnce,
            In::Some | In::NoRoom | In::All if self.calls.is_cancelled() => How::Cancelled,
            In::Some | In::NoRoom | In::All if self.nobody_reads => How::OthersGone,
            In::Some | In::NoRoom => return Next::Puts,
            In::All => return Next::Waits,
        };
        Next::Over(how, self.ends(how, put))
    }
    /// The call will end by itself, whatever a cancel says. A flush isn't sure of that before it has counted, but if nobody reads any more.
    fn ends_anyway(&self) -> bool {
        let is_over = self.flush == Flush::No && self.how_far == In::All && self.is_over();
        (self.nobody_reads || is_over) && !wrong!(ACancelWaitsForWhatIsOver)
    }
    /// Somebody wants to cancel what this thread does here. Says whether that has a mark now, and then the thread has to hear of it. Nobody waits for its end.
    pub(crate) fn is_cancelled_for(&mut self, is_who: impl Fn(&W) -> bool) -> bool {
        match self.calls.number_of(is_who) {
            Some(number) if !self.ends_anyway() => self.calls.is_marked(number),
            Some(_) | None => false,
        }
    }
    /// This program wants to cancel what is written now, and that is one of its own calls. A call that will end by itself isn't cancelled, also if its thread is suspended.
    pub(crate) fn cancels(&mut self, program: ThreadNr, place: E) -> Cancels<W, E> {
        let ends_anyway = self.ends_anyway();
        match self.calls.number(program) {
            Some(number) if !ends_anyway || self.calls.is_cancelled() => {
                self.calls.cancels(number, place)
            }
            Some(_) | None => Cancels::Nothing,
        }
    }
    /// It ends as `how`, with so many bytes in the pipe.
    ///
    /// Bare: a count of bytes.
    pub(crate) fn ends(&mut self, how: How, put: u64) -> Option<E> {
        self.put = self.put.after(put);
        self.flush = Flush::No;
        match how {
            How::Cancelled | How::CutOff if put > 0 => {
                let before = if self.read < self.left.until {
                    self.left.bytes
                } else {
                    0
                };
                self.left = Left {
                    bytes: before
                        .saturating_add(put)
                        .min(self.put.0.saturating_sub(self.read.0)),
                    until: self.put,
                }
            }
            How::Done | How::OthersGone | How::Cancelled | How::CutOff => {}
        }
        self.calls.ends()
    }
}
