//! Reads and writes that go on after their call: who tells a program that one is over, and who finds it to cancel it.
//!
//! **Whoever finds an end tells it, and there are only two of them:** the call itself, as long as it makes its own first try, and the core's hidden thread. They
//! never have the same one, so nobody has to agree on anything. If the call has found it, it writes down what it has to say, and nobody else ever writes there.
//! Otherwise it says that the operation goes on, and that may be over by then.
//!
//! **Whatever the end needs is there before anything begins,** also a place at the port. So a full port refuses the call, and never the end. What nobody
//! needs goes back with the record.
//!
//! **An operation is in the list of its side before it begins, and out of it before its event and its packet.** A program may use its record again as soon as it
//! hears of either.
//!
//! The rules are written once, for any memory and any lock. `model` runs them with loom's.
use crate::{pipe_names::Entries, threads::ThreadNr};
use carrick_kernel::operations::{Failed, HowItEnds, Why};
use carrick_nt_abi::NtStatus;
use carrick_wire::{InARow, check, must, wrong};

#[cfg(test)]
mod model;
pub(crate) mod ours;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Does {
    Reads,
    Writes,
    /// `ConnectNamedPipe`: a read of 0 bytes at a server's door, where nobody ever writes. It's over as soon as nobody can any more, because somebody has come.
    Meets,
    /// A read of news of a folder, at a door like that one. What comes of it only the folder's watch knows.
    Watches,
}
/// Where the program has its `OVERLAPPED`. It names the operation for the program, which may give two of them the same one.
///
/// Bare: an address, as a program says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Record(pub(crate) u64);
/// Whether a call that is over at once brings a packet too (`SetFileCompletionNotificationModes`). After a call that goes on one always comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AYes {
    BringsAPacket,
    BringsNone,
}
/// What the program finds in its status block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Answer {
    pub(crate) status: NtStatus,
    /// Bare: a count of bytes.
    pub(crate) bytes: usize,
}
impl Answer {
    /// All but the failures is in `pipe_operations.json`. Windows holds the pages of an operation that goes on, so there they can't be gone.
    fn of(does: Does, how: HowItEnds) -> Answer {
        let status = match (how.why, does) {
            (Why::Done, _) => {
                let (status, bytes) = (NtStatus::STATUS_SUCCESS, how.bytes);
                return Answer { status, bytes };
            }
            (Why::NobodyIsThere, Does::Meets | Does::Watches) => NtStatus::STATUS_SUCCESS,
            (Why::NobodyIsThere, _)
            | (Why::TheLastHandleHasGone, Does::Reads | Does::Meets | Does::Watches) => {
                NtStatus::STATUS_PIPE_BROKEN
            }
            (Why::Cancelled, _) | (Why::TheLastHandleHasGone, Does::Writes) => {
                NtStatus::STATUS_CANCELLED
            }
            (Why::Failed(Failed::Fault), _) => NtStatus::STATUS_ACCESS_VIOLATION,
            (Why::Failed(Failed::NoMemory), _) => NtStatus::STATUS_INSUFFICIENT_RESOURCES,
        };
        // Also if a part of a write is in. And whoever comes brings no bytes.
        Answer { status, bytes: 0 }
    }
}
/// What the call says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Said {
    /// It's over, and all is there. The block has it, and the event is set.
    Yes,
    /// It's over, and nobody else says so: no event, and no packet.
    No(NtStatus),
    /// It goes on, or it's over already and has been told.
    GoesOn,
}
impl Said {
    /// Of an end in the call's own first try. Whoever has cancelled it there, or closed the last handle, may wait for the packet. So that one is told like
    /// any other.
    fn of(does: Does, how: HowItEnds) -> Said {
        match (how.why, does) {
            // `ReadDirectoryChangesW` says yes to both, and the program looks into its record (`folder_changes.json`).
            (_, Does::Watches) => Said::GoesOn,
            (Why::Done, _) => Said::Yes,
            (Why::Cancelled, _) if wrong!(ACancelledCallTellsNobody) => {
                Said::No(NtStatus::STATUS_CANCELLED)
            }
            (Why::Cancelled | Why::TheLastHandleHasGone, _) => Said::GoesOn,
            (Why::NobodyIsThere, Does::Writes) => Said::No(NtStatus::STATUS_PIPE_CLOSING),
            // They came before this call could wait for them.
            (Why::NobodyIsThere, Does::Meets) => Said::No(NtStatus::STATUS_PIPE_CONNECTED),
            (Why::NobodyIsThere, Does::Reads) | (Why::Failed(_), _) => {
                Said::No(Answer::of(does, how).status)
            }
        }
    }
}

/// Where an operation stands in its side's list. No other one there ever has the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Nth(u64);
impl Nth {
    const FIRST: Nth = Nth(0);
}
impl InARow for Nth {
    fn after(self) -> Option<Nth> {
        self.0.checked_add(1).map(Nth)
    }
}
type ByNumber = (ThreadNr, Nth);
type ByRecord = (ThreadNr, Record, Nth);
/// Whose memory it is.
pub(crate) trait Kinds: Sized {
    /// Where the answer goes.
    type Block;
    type Event;
    /// A promised place at a port. It goes back if it's dropped.
    type Place;
    /// By this the core knows an operation, and where it is.
    type Operation: Copy;
    type Numbers: Entries<ByNumber, Self::Operation>;
    type Records: Entries<ByRecord, Self::Operation>;
    /// The lock around a [`Begun`]. All operations of a side have the same one.
    type List;
    /// The lock around a [`Has`].
    type Has;
}
type NumberRoom<K> = <<K as Kinds>::Numbers as Entries<ByNumber, <K as Kinds>::Operation>>::Room;
type RecordRoom<K> = <<K as Kinds>::Records as Entries<ByRecord, <K as Kinds>::Operation>>::Room;
/// For one more operation in a list.
pub(crate) struct Room<K: Kinds> {
    pub(crate) number: NumberRoom<K>,
    pub(crate) record: RecordRoom<K>,
}
/// What is out of a list, and goes behind the hold.
type Out<K> = (
    Option<(NumberRoom<K>, <K as Kinds>::Operation)>,
    Option<(RecordRoom<K>, <K as Kinds>::Operation)>,
);
#[derive(Clone, Copy, Debug)]
struct Stands {
    program: ThreadNr,
    record: Record,
    nth: Nth,
}
/// The operations of one side that go on, those of every program.
pub(crate) struct Begun<K: Kinds> {
    by_number: K::Numbers,
    by_record: K::Records,
    next: Nth,
}
impl<K: Kinds> Default for Begun<K> {
    fn default() -> Self {
        Begun {
            by_number: K::Numbers::default(),
            by_record: K::Records::default(),
            next: Nth::FIRST,
        }
    }
}
/// Each of these is a part of one hold.
impl<K: Kinds> Begun<K> {
    fn comes(
        &mut self,
        room: Room<K>,
        (program, record): (ThreadNr, Record),
        its: K::Operation,
    ) -> Stands {
        if wrong!(ASecondOneTakesItsRecord)
            && let Some((first, _)) = self.finds(program, Some(record), Nth::FIRST)
        {
            drop(self.by_record.take(&(program, record, first)))
        }
        let nth = self.next;
        self.next = must(nth.after(), "nobody lives so long");
        self.by_number.put(room.number, (program, nth), its);
        self.by_record.put(room.record, (program, record, nth), its);
        Stands {
            program,
            record,
            nth,
        }
    }
    fn leaves(&mut self, its: Stands) -> Out<K> {
        let Stands {
            program,
            record,
            nth,
        } = its;
        let by_number = self.by_number.take(&(program, nth));
        check(by_number.is_some(), "an operation leaves its list twice");
        (by_number, self.by_record.take(&(program, record, nth)))
    }
    /// The first one of this program from there on, or the first one that has this record.
    fn finds(
        &mut self,
        program: ThreadNr,
        record: Option<Record>,
        from: Nth,
    ) -> Option<(Nth, K::Operation)> {
        let Some(record) = record else {
            let key = *self.by_number.starting_at(&(program, from))?;
            let is_its = key.0 == program;
            let its = is_its.then(|| self.by_number.find(&key).copied());
            return Some((key.1, its??));
        };
        let key = *self.by_record.starting_at(&(program, record, from))?;
        let is_its = (key.0, key.1) == (program, record);
        let its = is_its.then(|| self.by_record.find(&key).copied());
        Some((key.2, its??))
    }
}

/// All that an end needs.
pub(crate) struct Rest<K: Kinds> {
    pub(crate) block: K::Block,
    pub(crate) event: Option<K::Event>,
    /// `None` if no packet comes: the side has no port, or the program has said so with the event's lowest bit.
    pub(crate) place: Option<K::Place>,
    /// As the side was when the call began.
    pub(crate) a_yes: AYes,
}
/// What changes while an operation goes on. Whoever is second at any of it finds nothing.
pub(crate) struct Has<K: Kinds> {
    /// Until it's told.
    rest: Option<Rest<K>>,
    stands: Option<Stands>,
    /// Only the thread of the call writes and reads this.
    said: Option<Said>,
    /// An end that waits for its call.
    #[cfg(carrick_planted)]
    left: Option<(HowItEnds, Option<Answer>)>,
    #[cfg(carrick_planted)]
    call_is_back: bool,
}
impl<K: Kinds> Has<K> {
    pub(crate) fn is_told(&self) -> bool {
        self.rest.is_none()
    }
    pub(crate) fn new(rest: Rest<K>) -> Has<K> {
        Has {
            rest: Some(rest),
            stands: None,
            said: None,
            #[cfg(carrick_planted)]
            left: None,
            #[cfg(carrick_planted)]
            call_is_back: false,
        }
    }
}
/// One operation, for whoever finds its end.
pub(crate) struct Told<K: Kinds> {
    pub(crate) does: Does,
    /// The thread whose call it is, and its program.
    pub(crate) by: ThreadNr,
    pub(crate) program: ThreadNr,
    pub(crate) record: Record,
    pub(crate) list: K::List,
    pub(crate) has: K::Has,
}

/// The two locks. Nobody has both at once.
pub(crate) trait Holds<K: Kinds> {
    fn list<R>(&mut self, list: &K::List, run: impl FnOnce(&mut Begun<K>) -> R) -> R;
    fn has<R>(&mut self, its: &K::Has, run: impl FnOnce(&mut Has<K>) -> R) -> R;
}
/// Whoever can tell a program something.
pub(crate) trait Tells<K: Kinds>: Holds<K> {
    /// Whether this is the thread whose call it was, still in that call.
    fn is_its_call(&self, by: ThreadNr) -> bool;
    /// The block may have gone. Then nothing happens, here and in [`status`](Self::status).
    ///
    /// Bare: a count of bytes.
    fn count(&mut self, block: &K::Block, bytes: usize);
    /// Whoever sees it finds the count that was written before.
    fn status(&mut self, block: &K::Block, status: NtStatus);
    fn sets(&mut self, event: &K::Event);
    /// `Err` if nobody takes packets there any more.
    fn brings(&mut self, place: K::Place, record: Record, answer: Answer) -> Result<(), K::Place>;
}
/// The call.
pub(crate) trait Calls<K: Kinds>: Tells<K> {
    /// What the core begins with.
    type New;
    type Refused;
    /// The block is there, and says "pending".
    fn pends(&mut self, block: &K::Block) -> Result<(), Self::Refused>;
    fn resets(&mut self, event: &K::Event);
    fn begins(&mut self, new: Self::New) -> Result<(), Self::Refused>;
}
/// Whoever cancels.
pub(crate) trait Cancels<K: Kinds>: Holds<K> {
    /// The thread has to go.
    type Ends;
    /// Whether it still went on. It's told all the same, and maybe that it's done.
    fn cancels(&mut self, its: K::Operation) -> bool;
    /// Others get a turn.
    fn pauses(&mut self) -> Result<(), Self::Ends>;
}

/// The call, from here to its answer. `new` is the core's part of it, and has this very record of ours.
pub(crate) fn begins<K: Kinds, C: Calls<K>>(
    call: &mut C,
    told: &Told<K>,
    room: Room<K>,
    its: K::Operation,
    new: C::New,
) -> Result<Said, C::Refused> {
    // What it needs lies in its place meanwhile, but nobody else knows it yet.
    let rest = call.has(&told.has, |has| has.rest.take());
    let rest = must(rest, "an operation begins once");
    call.pends(&rest.block)?;
    if let Some(event) = &rest.event {
        call.resets(event)
    }
    let stands = call.list(&told.list, |all| {
        all.comes(room, (told.program, told.record), its)
    });
    call.has(&told.has, |has| {
        has.rest = Some(rest);
        has.stands = Some(stands)
    });
    // From here on it may be over at any time, and somebody else tells it. Nothing is written into the block here any more.
    if let Err(why) = call.begins(new) {
        leaves(call, told);
        return Err(why);
    }
    #[cfg(carrick_planted)]
    if let Some((how, answer)) = call.has(&told.has, |has| {
        has.call_is_back = true;
        has.left.take()
    }) {
        tells(call, told, (how, answer), By::Another)
    }
    let said = call.has(&told.has, |has| has.said.take());
    Ok(said.unwrap_or(Said::GoesOn))
}
fn leaves<K: Kinds>(by: &mut impl Holds<K>, told: &Told<K>) {
    let stands = by.has(&told.has, |has| has.stands.take());
    if let Some(stands) = stands {
        drop(by.list(&told.list, |all| all.leaves(stands)))
    }
}
/// Nobody needs the record any more. It hasn't been told if its program has gone, and then it leaves the list here.
pub(crate) fn goes<K: Kinds>(by: &mut impl Holds<K>, told: &Told<K>) {
    if !wrong!(AnOperationStaysInItsList) {
        leaves(by, told)
    }
}
/// Who has found an end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    ItsCall,
    Another,
}
/// The operation is over. Whoever has found that comes here, once, and has no lock. `answer` is there if the core can't know what has come of it.
pub(crate) fn ends<K: Kinds>(
    by: &mut impl Tells<K>,
    told: &Told<K>,
    how: HowItEnds,
    answer: Option<Answer>,
) {
    let who = if by.is_its_call(told.by) {
        By::ItsCall
    } else {
        By::Another
    };
    tells(by, told, (how, answer), who)
}
fn tells<K: Kinds>(
    by: &mut impl Tells<K>,
    told: &Told<K>,
    (how, answer): (HowItEnds, Option<Answer>),
    who: By,
) {
    #[cfg(carrick_planted)]
    let its = (how, answer);
    let said = Said::of(told.does, how);
    let answer = answer.unwrap_or_else(|| Answer::of(told.does, how));
    let rest = by.has(&told.has, |has| {
        #[cfg(carrick_planted)]
        if wrong!(AnEndWaitsForItsCall) && who == By::Another && !has.call_is_back {
            has.left = Some(its);
            return None;
        }
        if who == By::ItsCall || wrong!(ACallTellsItOnceMore) {
            has.said = Some(said)
        }
        has.rest.take()
    });
    #[cfg(carrick_planted)]
    if wrong!(AnEndWaitsForItsCall) && rest.is_none() {
        return;
    }
    let Rest {
        block,
        event,
        place,
        a_yes,
    } = must(rest, "an operation ends twice");
    if who == By::ItsCall && matches!(said, Said::No(_)) {
        leaves(by, told);
        if wrong!(ANoKeepsItsPlace) {
            #[expect(clippy::mem_forget, reason = "that's the mistake")]
            return core::mem::forget(place);
        }
        if let Some(place) = place
            && wrong!(ANoBringsAPacket)
        {
            comes(by, place, told.record, answer)
        }
        return;
    }
    if wrong!(AnEventComesWithoutItsStatus) && event.is_some() {
        by.count(&block, answer.bytes)
    } else if wrong!(TheStatusComesBeforeTheCount) {
        by.status(&block, answer.status);
        by.count(&block, answer.bytes)
    } else {
        by.count(&block, answer.bytes);
        by.status(&block, answer.status)
    }
    if !wrong!(AnOperationLeavesAfterItsEvent) {
        leaves(by, told)
    }
    if let Some(event) = &event {
        by.sets(event)
    }
    let is_told = match (who, a_yes) {
        (_, AYes::BringsAPacket) => false,
        (By::ItsCall, AYes::BringsNone) => {
            said == Said::Yes && !wrong!(AYesBringsAPacketAllTheSame)
        }
        (By::Another, AYes::BringsNone) => wrong!(NoPacketComesAfterTheCall),
    };
    if let Some(place) = place.filter(|_| !is_told) {
        comes(by, place, told.record, answer)
    }
    if wrong!(AnOperationLeavesAfterItsEvent) {
        leaves(by, told)
    }
}
/// If the port has gone meanwhile, nobody gets the packet, and its place goes back.
fn comes<K: Kinds>(by: &mut impl Tells<K>, place: K::Place, record: Record, answer: Answer) {
    let Err(place) = by.brings(place, record, answer) else {
        return;
    };
    if wrong!(AClosedPortKeepsAPlace) {
        #[expect(clippy::mem_forget, reason = "that's the mistake")]
        core::mem::forget(place)
    } else {
        drop(place)
    }
}

/// So many operations are cancelled before others get a turn.
///
/// Bare: a count.
const IN_ONE_STRETCH: u32 = if cfg!(test) { 1 } else { 64 };
/// `CancelIoEx`: all of a program's operations at this side, or all with this record. Says whether there was one. It doesn't wait for their ends.
///
/// **It goes no further than to the newest one that is there as it begins.** So it comes to its end, also if another thread goes on beginning new ones.
pub(crate) fn cancels<K: Kinds, C: Cancels<K>>(
    who: &mut C,
    list: &K::List,
    program: ThreadNr,
    record: Option<Record>,
) -> Result<bool, C::Ends> {
    let newer = who.list(list, |all| all.next);
    let (mut from, mut is_one, mut done) = (Nth::FIRST, false, 0u32);
    loop {
        let next = who.list(list, |all| all.finds(program, record, from));
        let next = next.filter(|(nth, _)| *nth < newer || wrong!(ACancelGoesOnToTheNewest));
        let Some((nth, its)) = next else {
            return Ok(is_one);
        };
        is_one |= who.cancels(its);
        from = must(nth.after(), "nobody lives so long");
        done = done.wrapping_add(1);
        if done.is_multiple_of(IN_ONE_STRETCH) {
            who.pauses()?
        }
    }
}
