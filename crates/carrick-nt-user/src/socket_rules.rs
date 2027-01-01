//! What sockets may do, and what each side of a connection hears (`socket_meets.json`, `socket_bytes.json`, `socket_ends.json`). **Nobody calls this yet.** A socket in our kernel will ask, in the hold in which it looks at what is there.
//!
//! These are decisions and nothing more: who waits, who wakes whom, where bytes lie and how many there may be is the core's. That's also how much of a send goes in. Whether the end of an operation brings a packet is decided where it is for pipes.
//! Linux has rules of its own for the same ports and connections, so the core says what is there, and this says what it means for a program of Windows.
//!
//! **Different on purpose:** a cancelled send will say how much of it is in. Windows says none, and bytes of it arrive all the same.
//!
//! What nobody has asked Windows isn't a case here, or its comment says so.
use carrick_nt_abi::{NtStatus, Win32Error};
use carrick_wire::wrong;

/// How the address of a socket that comes meets one that is there. Both have the same port. Two that have nothing in common don't meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meets {
    /// It's the very same one. Whether a socket for `::1` is for IPv4 too makes no difference.
    TheSame,
    /// One is for all addresses, and the other one has one of them.
    AllBesideOne,
    /// Both are for all addresses of IPv6, and only one of them for those of IPv4 too.
    AllBesideAll,
    /// One is for IPv4 and the other one for IPv6.
    AnotherFamily,
    /// The one that is there is a connection that came to a listener, so it has the listener's address. Our side lets everything stand beside one: once the listener has gone, a new socket can have the
    /// address.
    Accepted,
    /// The socket that had the address is closed. It makes no difference which side closed first, or whether it broke off. Linux may keep such an address for a while, so the core may still know of it.
    HasGone,
}
/// What a program has asked for before it binds a socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Nothing.
    Nothing,
    /// To have an address together with others: `SO_REUSEADDR`.
    Together,
    /// To have it alone: `SO_EXCLUSIVEADDRUSE`.
    Alone,
}
/// Whether our side lets the two stand beside each other. **The other side has to say yes too:** if its program is one of Linux, the rule of Linux answers for it, and a `bind` holds only with both.
///
/// The `wish` is that of the one who comes. Nobody has asked what a wish of the other one changes, or how one changes anything between two addresses that aren't the same.
pub fn stand_beside(how: Meets, wish: Wish) -> Result<(), Win32Error> {
    match how {
        Meets::TheSame if wish == Wish::Together && !wrong!(AWishHearsTheSame) => {
            Err(Win32Error::SOCKETS_ACCESS)
        }
        Meets::TheSame if !wrong!(TwoHaveOneAddress) => Err(Win32Error::SOCKETS_ADDRESS_IN_USE),
        Meets::AllBesideOne if wrong!(AllAddressesAreEachOfThem) => {
            Err(Win32Error::SOCKETS_ADDRESS_IN_USE)
        }
        Meets::Accepted if wrong!(AConnectionKeepsThePort) => {
            Err(Win32Error::SOCKETS_ADDRESS_IN_USE)
        }
        Meets::HasGone if wrong!(AClosedPortStaysTaken) => Err(Win32Error::SOCKETS_ADDRESS_IN_USE),
        Meets::TheSame
        | Meets::AllBesideOne
        | Meets::AllBesideAll
        | Meets::AnotherFamily
        | Meets::Accepted
        | Meets::HasGone => Ok(()),
    }
}
/// Whether an address is of the socket's own family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// It is.
    Own,
    /// The socket is for IPv4 and the address for IPv6, or the other way round.
    Another,
}

/// How far a socket has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// It has no address.
    New,
    /// It has an address, and nobody is at the other end.
    Bound,
    /// Others can come to it.
    Listens,
    /// `AcceptEx` has given it a connection, and the program hasn't said yet which listener it came from (`SO_UPDATE_ACCEPT_CONTEXT`).
    Accepted,
    /// `ConnectEx` has brought it there, and the program hasn't said yet that it knows (`SO_UPDATE_CONNECT_CONTEXT`).
    HasCome,
    /// It has a connection, and knows both addresses.
    Connected,
}
impl Stands {
    /// `bind`. Whether the address is free comes after this: [`stand_beside`].
    ///
    /// That a socket which listens or has a connection is refused too is Microsoft's page: "The socket is already bound to an address".
    pub fn binds(self, family: Family) -> Result<Stands, Win32Error> {
        match (self, family) {
            (Stands::New, Family::Another) => Err(Win32Error::SOCKETS_NO_FAMILY),
            (Stands::New, Family::Own) => Ok(Stands::Bound),
            (Stands::Bound, _) if wrong!(ASocketMoves) => Ok(Stands::Bound),
            _ => Err(Win32Error::SOCKETS_INVALID),
        }
    }
    /// `listen`. Once more is fine.
    ///
    /// The two errors are those of Microsoft's page: "not been bound", and "already connected".
    pub fn listens(self) -> Result<Stands, Win32Error> {
        match self {
            Stands::Bound | Stands::Listens => Ok(Stands::Listens),
            Stands::New => Err(Win32Error::SOCKETS_INVALID),
            Stands::Accepted | Stands::HasCome | Stands::Connected => {
                Err(Win32Error::SOCKETS_CONNECTED)
            }
        }
    }
    /// `ConnectEx`, before it goes anywhere. An address of another family is no reason for a no: it goes on, and [then ends](Ends::NoSuchAddress).
    ///
    /// Of a listener that is Microsoft's page: "an unbound or a listening socket".
    pub fn connects(self) -> Result<(), Win32Error> {
        match self {
            Stands::Bound => Ok(()),
            Stands::New if wrong!(AConnectNeedsNoAddress) => Ok(()),
            Stands::New | Stands::Listens => Err(Win32Error::SOCKETS_INVALID),
            Stands::Accepted | Stands::HasCome | Stands::Connected => {
                Err(Win32Error::SOCKETS_CONNECTED)
            }
        }
    }
    /// What becomes of a [bound](Stands::Bound) socket when its `ConnectEx` is over. After one that was cancelled it can connect again, also somewhere else.
    ///
    /// Nobody has asked for a second try after one that found nobody. It's the same here.
    pub fn after_a_connect(its: Result<(), Ends>) -> Stands {
        match its {
            Ok(()) => Stands::HasCome,
            Err(Ends::Cancelled) if wrong!(ACancelledConnectTakesTheAddress) => Stands::New,
            Err(_) => Stands::Bound,
        }
    }
    /// `AcceptEx` at this socket, and the one that gets the connection. If both are right it always goes on for now, also if somebody stands in the queue.
    ///
    /// Of one that is only bound that is Microsoft's page: "must not be bound or connected".
    pub fn accepts(self, into: Stands) -> Result<(), Win32Error> {
        let is_right = self == Stands::Listens || wrong!(EverySocketAccepts);
        let fits = into == Stands::New || wrong!(AnAcceptTakesAnySocket);
        if is_right && fits {
            Ok(())
        } else {
            Err(Win32Error::SOCKETS_INVALID)
        }
    }
    /// `getsockname`.
    pub fn knows_its_address(self) -> Result<(), Win32Error> {
        match self {
            Stands::Accepted if wrong!(AnAcceptKnowsItsAddress) => Ok(()),
            Stands::New | Stands::Accepted => Err(Win32Error::SOCKETS_INVALID),
            Stands::Bound | Stands::Listens | Stands::HasCome | Stands::Connected => Ok(()),
        }
    }
    /// `getpeername`.
    pub fn knows_the_other(self) -> Result<(), Win32Error> {
        match self {
            Stands::Connected => Ok(()),
            Stands::HasCome if wrong!(AConnectNeedsNoUpdate) => Ok(()),
            Stands::New | Stands::Bound | Stands::Listens | Stands::Accepted | Stands::HasCome => {
                Err(Win32Error::SOCKETS_NOT_CONNECTED)
            }
        }
    }
}

/// So many can stand in a queue at most. **The number is ours.** The server that we have asked had the same one, and Microsoft's page only says "a maximum reasonable value".
///
/// Bare: a count of connections.
pub const LONGEST_QUEUE: u32 = 200;
/// How many can stand in the queue of a listener that wants so many. At least one: nobody has asked for none or fewer.
///
/// Bare: counts of connections, as a program says it.
pub fn queue(wanted: i32) -> u32 {
    let longest = if wrong!(AQueueHasNoEnd) {
        u32::MAX
    } else {
        LONGEST_QUEUE
    };
    u32::try_from(wanted).unwrap_or(0).clamp(1, longest)
}
/// What a connect finds at an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finds {
    /// There is a listener, and its queue has room.
    Room,
    /// There is a listener, and as many stand in its queue as can. For a program of Windows that's the same as nobody. One of Linux may see something else there.
    AFullQueue,
    /// Nobody listens there.
    Nobody,
}
/// Whether it has a connection, which is at once, or why not. Nobody waits for room.
pub fn comes(finds: Finds) -> Result<(), Ends> {
    match finds {
        Finds::Room => Ok(()),
        Finds::AFullQueue if wrong!(AFullQueueHasRoom) => Ok(()),
        Finds::AFullQueue | Finds::Nobody => Err(Ends::NobodyLets),
    }
}

/// What goes on at a socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Going {
    /// It waits for bytes.
    Read,
    /// It waits only to hear that some are there: a read of 0 bytes.
    Hears,
    /// It waits for room.
    Send,
    /// It waits for somebody who comes.
    Accept,
    /// It's on its way.
    Connect,
}
/// Why something ends that went on at a socket, and didn't get what it waited for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    /// The other side broke off. An accept hears that too, if it gets somebody who broke off before.
    BrokenOff,
    /// The listener has gone in whose queue the connection stood.
    NobodyAccepted,
    /// Its own socket is closed with its last handle, or the one that an accept should give the connection to.
    ItsSocketGoes,
    /// Somebody has cancelled it, or its thread has ended and the socket has no port.
    Cancelled,
    /// Nobody listens there, or the queue is full.
    NobodyLets,
    /// A socket can't get to an address of another family.
    NoSuchAddress,
}
/// The status that the program's record gets. libuv reads that itself.
///
/// Nobody has asked what a read of 0 bytes hears if the other side breaks off. It's the same as for any read here.
pub fn status(of: Going, why: Ends) -> NtStatus {
    match (why, of) {
        (Ends::BrokenOff, Going::Send) if !wrong!(ABreakIsTheSameForAll) => {
            NtStatus::STATUS_REMOTE_DISCONNECT
        }
        (Ends::BrokenOff, _) => NtStatus::STATUS_CONNECTION_RESET,
        (Ends::NobodyAccepted, _) => NtStatus::STATUS_REMOTE_DISCONNECT,
        (Ends::ItsSocketGoes, Going::Read) if !wrong!(ACloseIsACancel) => {
            NtStatus::STATUS_CONNECTION_ABORTED
        }
        (Ends::ItsSocketGoes, Going::Hears) if wrong!(AReadOfNothingIsARead) => {
            NtStatus::STATUS_CONNECTION_ABORTED
        }
        (Ends::ItsSocketGoes, Going::Send | Going::Hears) if !wrong!(ACloseIsACancel) => {
            NtStatus::STATUS_LOCAL_DISCONNECT
        }
        (Ends::ItsSocketGoes | Ends::Cancelled, _) => NtStatus::STATUS_CANCELLED,
        (Ends::NobodyLets, _) => NtStatus::STATUS_CONNECTION_REFUSED,
        (Ends::NoSuchAddress, _) => NtStatus::STATUS_INVALID_ADDRESS_COMPONENT,
    }
}
/// What `WSAGetOverlappedResult` says of it, for as long as the program has the socket.
pub fn error(why: Ends) -> Win32Error {
    match why {
        Ends::BrokenOff | Ends::NobodyAccepted => Win32Error::SOCKETS_RESET,
        Ends::ItsSocketGoes | Ends::Cancelled => Win32Error::OPERATION_ABORTED,
        Ends::NobodyLets => Win32Error::SOCKETS_REFUSED,
        Ends::NoSuchAddress => Win32Error::SOCKETS_NO_ADDRESS,
    }
}
/// Whether the thread that began something ends it with its own end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    /// The socket has a port of completions.
    Has,
    /// It has none.
    HasNone,
}
/// A thread ends, and what it began at a socket goes on or ends.
pub fn outlives_its_thread(port: Port) -> Result<(), Ends> {
    match port {
        Port::Has => Ok(()),
        Port::HasNone if wrong!(AThreadLeavesItsReads) => Ok(()),
        Port::HasNone => Err(Ends::Cancelled),
    }
}

/// What one side hears of the other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// It sends nothing more, and still reads.
    HasShut,
    /// It has closed, and had nothing left to read or to send.
    HasClosed,
    /// It has broken off.
    BrokeOff,
}
/// Whether something is left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// There is something.
    Some,
    /// There is nothing.
    Nothing,
}
/// How a program wants a close to be: `SO_LINGER`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linger {
    /// Nobody has said anything.
    AsAlways,
    /// It waits 0 seconds.
    Zero,
}
/// How a socket goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goes {
    /// A program closes its last handle. If there is a copy, nothing happens before that is closed too.
    IsClosed,
    /// The last program that has it ends, by itself or because somebody ends it.
    WithItsProgram,
}
/// A socket goes. What does the other side hear? `waits` is what still goes on at this side, and `unread` what has come and nobody has read.
///
/// What was cancelled before doesn't wait any more. Bytes that are on their way arrive first if it's a close. **The end of a program is none:** it always breaks off, so what the program has sent and nobody
/// has read is lost.
pub fn closes(how: Goes, waits: Left, unread: Left, linger: Linger) -> News {
    let ends = how == Goes::WithItsProgram && !wrong!(AProgramsEndIsAClose);
    let breaks = waits == Left::Some && !wrong!(ACloseWaitsForNobody);
    let loses = unread == Left::Some && !wrong!(UnreadBytesAreNoBreak);
    if ends || breaks || loses || linger == Linger::Zero {
        News::BrokeOff
    } else {
        News::HasClosed
    }
}
/// What the other side of a connection has done, for as long as this one remembers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Theirs {
    IsThere,
    HasShut,
    HasClosed,
    /// It has closed, and bytes have gone there since.
    HasGone,
    BrokeOff,
}
/// Whether one direction is still open at this side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Open,
    Shut,
}
/// One side of a connection: what it has shut, and what it has heard of the other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
    theirs: Theirs,
    sends: Way,
    receives: Way,
}
/// What a read hears at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reads {
    /// The bytes that are there. One of 0 bytes only hears of them, and leaves them.
    Bytes,
    /// 0 bytes: nothing more will come.
    TheEnd,
    /// Nothing is there, and something may come. Without a record that's [`Win32Error::SOCKETS_WOULD_WAIT`].
    Waits,
}
/// What a send hears at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sends {
    /// There is room, and it goes in. How much of it does at once is the core's. 0 bytes wake nobody.
    Goes,
    /// There is no room. Without a record that's [`Win32Error::SOCKETS_WOULD_WAIT`].
    Waits,
}
/// Where bytes go that come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrive {
    /// To a read that waits, or they stay until somebody reads.
    Here,
    /// Nobody will ever read them. This side breaks off.
    Nowhere,
}
/// What the core says of one direction of a connection. The first thing that isn't `Open` stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// It goes on.
    Open,
    /// Nothing more goes this way.
    Ended,
    /// Something is lost.
    Broken,
}
impl Side {
    /// The side as the core shows it: what comes, and what goes. Of an end that has come the core doesn't say whether the other side has shut or closed, and [nobody hears that](hears) before sending.
    ///
    /// If the other side has shut first and broken off after that, the core says that what comes has ended and what goes is broken, as after a send to one that has closed. So a program hears
    /// 10053 then, and Windows says 10054. Nor does it remember that this side has shut its sending after a break. Nobody can see either before the library asks.
    pub fn of(comes: Heard, goes: Heard) -> Side {
        let theirs = match (comes, goes) {
            (Heard::Ended, Heard::Broken) if !wrong!(ABrokenEndIsOnlyTheEnd) => Theirs::HasGone,
            (Heard::Broken, _) | (Heard::Open, Heard::Broken) => Theirs::BrokeOff,
            (Heard::Ended, _) => Theirs::HasShut,
            (Heard::Open, Heard::Open | Heard::Ended) => Theirs::IsThere,
        };
        let sends = match goes {
            Heard::Ended => Way::Shut,
            Heard::Open | Heard::Broken => Way::Open,
        };
        Side {
            theirs,
            sends,
            receives: Way::Open,
        }
    }
    /// A new connection.
    pub const NEW: Side = Side {
        theirs: Theirs::IsThere,
        sends: Way::Open,
        receives: Way::Open,
    };
    /// A read begins, with a record or without. What has come and isn't read is `unread`.
    ///
    /// Nobody has asked for a read between the first send after the other side's close and the next one. It hears of the break, as later ones do.
    pub fn reads(self, unread: Left) -> Result<Reads, Win32Error> {
        match (self.theirs, unread) {
            _ if self.receives == Way::Shut => Err(Win32Error::SOCKETS_SHUT),
            (Theirs::BrokeOff, Left::Some) if wrong!(ABreakLeavesTheBytes) => Ok(Reads::Bytes),
            (Theirs::BrokeOff, _) => Err(Win32Error::SOCKETS_RESET),
            (Theirs::HasGone, _) => Err(Win32Error::SOCKETS_ABORTED),
            (_, Left::Some) => Ok(Reads::Bytes),
            (Theirs::IsThere, Left::Nothing) => Ok(Reads::Waits),
            (Theirs::HasShut | Theirs::HasClosed, Left::Nothing) => Ok(Reads::TheEnd),
        }
    }
    /// A send begins. `room` is what the core says. If others wait for some already, there is none.
    ///
    /// The first one after the other side's close goes well, and nobody will ever read it.
    pub fn sends(&mut self, room: Left) -> Result<Sends, Win32Error> {
        if self.sends == Way::Shut && !wrong!(WhoHasShutCanSend) {
            return Err(Win32Error::SOCKETS_SHUT);
        }
        match self.theirs {
            Theirs::BrokeOff => Err(Win32Error::SOCKETS_RESET),
            Theirs::HasGone if !wrong!(NobodyMissesABrokenEnd) => Err(Win32Error::SOCKETS_ABORTED),
            Theirs::HasClosed | Theirs::HasGone => {
                self.theirs = Theirs::HasGone;
                Ok(Sends::Goes)
            }
            Theirs::IsThere | Theirs::HasShut => Ok(match room {
                Left::Some => Sends::Goes,
                Left::Nothing => Sends::Waits,
            }),
        }
    }
    /// `shutdown` of the sending. It never fails, also if the other side has gone or if it's the second time.
    pub fn shuts_sending(&mut self) {
        self.sends = Way::Shut
    }
    /// `shutdown` of the receiving. A read that waits goes on, and gets what comes next.
    pub fn shuts_receiving(&mut self) {
        self.receives = Way::Shut
    }
    /// The other side has sent something, and `waits` is whether a read waits here.
    pub fn bytes_come(self, waits: Left) -> Arrive {
        match (self.receives, waits) {
            (Way::Shut, Left::Nothing) if !wrong!(BytesForNobodyStay) => Arrive::Nowhere,
            (Way::Open | Way::Shut, _) => Arrive::Here,
        }
    }
    /// News of the other side. After a break nothing else comes.
    pub fn is_told(&mut self, news: News) {
        self.theirs = match (self.theirs, news) {
            (Theirs::BrokeOff, _) | (_, News::BrokeOff) => Theirs::BrokeOff,
            (_, News::HasShut) => Theirs::HasShut,
            (_, News::HasClosed) => Theirs::HasClosed,
        }
    }
}
/// What something hears that waits at a side when the news comes there. `None` if it goes on.
///
/// A read hears [the end](Reads::TheEnd), and not an error, if the other side has only shut its sending or closed. There was nothing to read, or it wouldn't wait.
pub fn hears(news: News, of: Going) -> Option<Result<Reads, Ends>> {
    match (news, of) {
        (News::BrokeOff, _) => Some(Err(Ends::BrokenOff)),
        (News::HasShut | News::HasClosed, Going::Read | Going::Hears)
            if !wrong!(AnEndWakesNobody) =>
        {
            Some(Ok(Reads::TheEnd))
        }
        (News::HasShut | News::HasClosed, _) => None,
    }
}
