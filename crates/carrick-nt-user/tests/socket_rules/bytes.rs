//! `socket_bytes.json`: two sides of a connection, played by the rules alone.
use super::Recording;
use carrick_nt_abi::Win32Error;
use carrick_nt_user::socket_rules::{
    Arrive, Ends, Goes, Going, Left, Linger, News, Port, Reads, Sends, Side, closes, error, hears,
    outlives_its_thread, status,
};

mod ends;

/// The test plays the core, and takes each send whole as long as a side holds less than this. The number is its own, and so is the rule.
const LIMIT: usize = 1 << 16;
/// After so many sends of that size a side has to be full.
const MANY: usize = 16;
const TAKES_ALL: &str = "nobody reads, and every send is taken";
#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    This,
    Other,
}
use Who::{Other, This};
impl Who {
    fn beside(self) -> Who {
        match self {
            This => Other,
            Other => This,
        }
    }
}
/// How the end of something is told.
enum Done {
    GoesOn,
    Count(usize),
    Failed(Ends),
}
struct Op {
    who: Who,
    of: Going,
    /// What a send has, and how much a read has room for.
    bytes: Vec<u8>,
    room: usize,
    done: Done,
    waited: bool,
    /// The handle by which the program asks isn't there any more.
    handle_gone: bool,
    got: Vec<u8>,
}
/// A connection, and what goes on there.
struct Pair {
    sides: [Side; 2],
    /// What has come to each side, and isn't read.
    come: [Vec<u8>; 2],
    closed: [bool; 2],
    ops: Vec<Op>,
    /// The last call was refused, so there is nothing to look at.
    never_began: bool,
}
fn shown(bytes: &[u8]) -> String {
    let mut all = vec![b'-'; 10];
    all[..bytes.len()].copy_from_slice(bytes);
    String::from_utf8(all).expect("letters")
}
fn left(there: bool) -> Left {
    if there { Left::Some } else { Left::Nothing }
}
fn number(its: usize) -> String {
    if its == LONG {
        "all".to_owned()
    } else {
        its.to_string()
    }
}
/// A long send: the rules don't know how long, and the test says "all".
const LONG: usize = 1 << 20;
const WAITS: &str = "0 error 997 count 777";
impl Pair {
    fn new() -> Pair {
        Pair {
            sides: [Side::NEW; 2],
            come: [Vec::new(), Vec::new()],
            closed: [false; 2],
            ops: Vec::new(),
            never_began: false,
        }
    }
    fn side(&mut self, who: Who) -> &mut Side {
        &mut self.sides[who as usize]
    }
    fn waiting(&self, who: Who, of: Going) -> Option<usize> {
        let mut all = self.ops.iter();
        all.position(|op| op.who == who && op.of == of && matches!(op.done, Done::GoesOn))
    }
    fn reading(&self, who: Who) -> Option<usize> {
        let reads = self.waiting(who, Going::Read);
        reads.or(self.waiting(who, Going::Hears))
    }
    fn any_waits(&self, who: Who) -> Left {
        let reads = self.reading(who);
        left(reads.or(self.waiting(who, Going::Send)).is_some())
    }
    fn begins(&mut self, who: Who, of: Going, room: usize, done: Done) -> usize {
        self.never_began = false;
        self.ops.push(Op {
            who,
            of,
            bytes: Vec::new(),
            room,
            waited: matches!(done, Done::GoesOn),
            done,
            handle_gone: false,
            got: Vec::new(),
        });
        self.ops.len() - 1
    }
    fn refused(&mut self, why: Win32Error) -> String {
        self.never_began = true;
        format!("0 error {} count 777", why.as_u32())
    }
    /// A read with a record. What it got is in [`Pair::it_has`].
    fn read(&mut self, who: Who, room: usize) -> String {
        let unread = left(!self.come[who as usize].is_empty());
        let of = if room == 0 { Going::Hears } else { Going::Read };
        match self.side(who).reads(unread) {
            Err(why) => self.refused(why),
            Ok(Reads::Waits) => {
                self.begins(who, of, room, Done::GoesOn);
                WAITS.to_owned()
            }
            Ok(Reads::TheEnd) => {
                self.begins(who, of, room, Done::Count(0));
                "1 error 0 count 0".to_owned()
            }
            Ok(Reads::Bytes) => {
                let got = self.takes(who, room);
                let len = got.len();
                let nth = self.begins(who, of, room, Done::Count(len));
                self.ops[nth].got = got;
                format!("1 error 0 count {len}")
            }
        }
    }
    fn takes(&mut self, who: Who, room: usize) -> Vec<u8> {
        let come = &mut self.come[who as usize];
        let len = room.min(come.len());
        let got = come.drain(..len).collect();
        self.flows(who.beside());
        got
    }
    /// A read without a record: of 10 bytes.
    fn plain_read(&mut self, who: Who) -> String {
        let unread = left(!self.come[who as usize].is_empty());
        match self.side(who).reads(unread) {
            Err(why) => format!("0 error {}", why.as_u32()),
            Ok(Reads::Waits) => {
                format!("0 error {}", Win32Error::SOCKETS_WOULD_WAIT.as_u32())
            }
            Ok(Reads::TheEnd) => format!("1 error 0 count 0, it has `{}`", shown(&[])),
            Ok(Reads::Bytes) => {
                let got = self.takes(who, 10);
                format!("1 error 0 count {}, it has `{}`", got.len(), shown(&got))
            }
        }
    }
    fn room_for(&self, who: Who) -> Left {
        let held = self.come[who.beside() as usize].len();
        left(held < LIMIT)
    }
    fn sends(&mut self, who: Who) -> Result<Sends, Win32Error> {
        let room = match self.waiting(who, Going::Send) {
            Some(_) => Left::Nothing,
            None => self.room_for(who),
        };
        self.side(who).sends(room)
    }
    fn send(&mut self, who: Who, bytes: &[u8]) -> String {
        match self.sends(who) {
            Err(why) => self.refused(why),
            Ok(Sends::Goes) => {
                self.begins(who, Going::Send, 0, Done::Count(bytes.len()));
                self.arrives(who.beside(), bytes);
                format!("1 error 0 count {}", number(bytes.len()))
            }
            Ok(Sends::Waits) => {
                let nth = self.begins(who, Going::Send, 0, Done::GoesOn);
                self.ops[nth].bytes = bytes.to_vec();
                WAITS.to_owned()
            }
        }
    }
    /// `None` if it would wait.
    fn plain_send(&mut self, who: Who, bytes: &[u8]) -> Option<usize> {
        match self.sends(who).expect("the connection is there") {
            Sends::Goes => {
                self.arrives(who.beside(), bytes);
                Some(bytes.len())
            }
            Sends::Waits => None,
        }
    }
    fn arrives(&mut self, at: Who, bytes: &[u8]) {
        if bytes.is_empty() || self.closed[at as usize] {
            return;
        }
        let read = self.reading(at);
        match self.side(at).bytes_come(left(read.is_some())) {
            Arrive::Nowhere => self.hears(at.beside(), News::BrokeOff),
            Arrive::Here => {
                self.come[at as usize].extend(bytes);
                if let Some(nth) = read {
                    let room = self.ops[nth].room;
                    let got = self.takes(at, room);
                    self.ops[nth].done = Done::Count(got.len());
                    self.ops[nth].got = got;
                }
            }
        }
    }
    /// There may be room for what waits at this side.
    fn flows(&mut self, who: Who) {
        while let Some(nth) = self.waiting(who, Going::Send)
            && self.room_for(who) == Left::Some
        {
            let bytes = std::mem::take(&mut self.ops[nth].bytes);
            self.ops[nth].done = Done::Count(bytes.len());
            self.arrives(who.beside(), &bytes)
        }
    }
    fn hears(&mut self, who: Who, news: News) {
        self.side(who).is_told(news);
        for op in self.ops.iter_mut().filter(|op| op.who == who) {
            if !matches!(op.done, Done::GoesOn) {
                continue;
            }
            match hears(news, op.of) {
                None => {}
                Some(Ok(_)) => op.done = Done::Count(0),
                Some(Err(why)) => op.done = Done::Failed(why),
            }
        }
    }
    fn shuts_sending(&mut self, who: Who) -> String {
        self.side(who).shuts_sending();
        if !self.closed[who.beside() as usize] {
            self.hears(who.beside(), News::HasShut)
        }
        "1 error 0".to_owned()
    }
    fn ends(&mut self, who: Who, why: Ends) -> String {
        let mut some = false;
        for op in self.ops.iter_mut().filter(|op| op.who == who) {
            if matches!(op.done, Done::GoesOn) {
                op.done = Done::Failed(why);
                some = true
            }
        }
        if some { "1 error 777" } else { "0 error 1168" }.to_owned()
    }
    /// The last handle goes.
    fn closes(&mut self, who: Who, linger: Linger) -> String {
        self.goes(who, Goes::IsClosed, linger)
    }
    fn goes(&mut self, who: Who, how: Goes, linger: Linger) -> String {
        let unread = left(!self.come[who as usize].is_empty());
        let news = closes(how, self.any_waits(who), unread, linger);
        self.ends(who, Ends::ItsSocketGoes);
        for op in self.ops.iter_mut().filter(|op| op.who == who) {
            op.handle_gone = true
        }
        self.closed[who as usize] = true;
        self.hears(who.beside(), news);
        "1 error 0".to_owned()
    }
    /// What the program hears of one that it has begun.
    fn told(&self, nth: usize) -> String {
        let op = &self.ops[nth];
        let (status, count, says) = match op.done {
            Done::GoesOn => (0x103, 0, "0 error 996 count 777".to_owned()),
            Done::Count(its) => (0, its, format!("1 error 0 count {}", number(its))),
            Done::Failed(why) => {
                let says = format!("0 error {} count 0", error(why).as_u32());
                (status(op.of, why).as_u32(), 0, says)
            }
        };
        let is_told = op.waited && !matches!(op.done, Done::GoesOn);
        let says = if op.handle_gone {
            "0 error 10038 count 777".to_owned()
        } else {
            says
        };
        format!(
            "told {is_told}, {says}, status {status:#x} {}",
            number(count)
        )
    }
    /// The one that was begun last.
    fn last(&self) -> String {
        if self.never_began {
            "it never began".to_owned()
        } else {
            self.told(self.ops.len() - 1)
        }
    }
    fn it_has(&self, nth: usize) -> String {
        format!("it has `{}`", shown(&self.ops[nth].got))
    }
    /// Sends until one waits, and then a long one that does.
    fn is_full(&mut self, who: Who) -> usize {
        let is_full = (0..MANY).any(|_| self.plain_send(who, &[b'f'; LIMIT]).is_none());
        assert!(is_full, "{TAKES_ALL}");
        assert_eq!(self.send(who, &[b'l'; LONG]), WAITS, "the long one");
        self.ops.len() - 1
    }
    /// All that comes until nothing more does, and what is said then.
    fn reads_all(&mut self, who: Who) -> (usize, String) {
        let mut all = 0;
        loop {
            let unread = left(!self.come[who as usize].is_empty());
            match self.side(who).reads(unread) {
                Ok(Reads::Bytes) => all += self.takes(who, usize::MAX).len(),
                Ok(Reads::TheEnd) => return (all, "then the end".to_owned()),
                Ok(Reads::Waits) => return (all, "then nothing more".to_owned()),
                Err(why) => return (all, format!("then error {}", why.as_u32())),
            }
        }
    }
}

/// The next part, as the rules play it.
trait Plays {
    fn plays(&mut self, ours: impl FnOnce(&mut Pair) -> Vec<String>);
    fn plays_but(&mut self, others: &[(&str, &str)], ours: impl FnOnce(&mut Pair) -> Vec<String>);
}
impl Plays for Recording {
    fn plays(&mut self, ours: impl FnOnce(&mut Pair) -> Vec<String>) {
        self.plays_but(&[], ours)
    }
    fn plays_but(&mut self, others: &[(&str, &str)], ours: impl FnOnce(&mut Pair) -> Vec<String>) {
        self.says(others, &ours(&mut Pair::new()))
    }
}
/// What is there of a side whose own read and sends don't go any more.
fn all_refused(w: &mut Pair, s: &mut Vec<String>) {
    for (what, room) in [("the next read", 10), ("a read of 0 bytes", 0)] {
        s.push(format!("    {what}: {}", w.read(This, room)));
        s.push(format!("      then: {}", w.last()))
    }
    s.push(format!(
        "    a read without a record: {}",
        w.plain_read(This)
    ));
    for what in ["a send", "the next send"] {
        s.push(format!("    {what}: {}", w.send(This, b"hello")));
        s.push(format!("      then: {}", w.last()))
    }
    s.push(format!("    a read after that: {}", w.read(This, 10)));
    s.push(format!("      then: {}", w.last()));
    s.push(format!(
        "    a shutdown of the sending: {}",
        w.shuts_sending(This)
    ))
}
/// Windows takes bytes out of a cancelled send all the same, and says that it took none.
const LATE: &str =
    "is about a cancelled send: on Windows its bytes arrive, and here none of them do";

#[test]
fn a_connection_goes_as_on_windows() {
    let receipt = include_str!("../../../../tests/oracle/receipts/socket_bytes.json");
    let mut all = Recording::new(receipt);
    reads_and_sends(&mut all);
    long_sends(&mut all);
    the_other_side_goes(&mut all);
    its_own_side_goes(&mut all);
    somebody_cancels(&mut all);
    handles_and_threads(&mut all);
    children(&mut all);
    all.ends()
}
fn reads_and_sends(all: &mut Recording) {
    all.plays(|w| {
        let mut s = vec![format!("3 bytes come: {}", w.send(Other, b"abc"))];
        s.push(format!(
            "  a read of 10 bytes, and 3 are there: {}",
            w.read(This, 10)
        ));
        s.push(format!("    then: {}", w.last()));
        s.push(format!("    {}", w.it_has(1)));
        s
    });
    all.plays(|w| {
        let mut s = vec![format!("5 bytes come: {}", w.send(Other, b"hello"))];
        s.push(format!(
            "  a read of 0 bytes, and 5 are there: {}",
            w.read(This, 0)
        ));
        s.push(format!("    then: {}", w.last()));
        s.push(format!(
            "    a read without a record: {}",
            w.plain_read(This)
        ));
        s.push(format!(
            "    and again, and nothing is there: {}",
            w.plain_read(This)
        ));
        s
    });
    all.plays(|w| {
        let mut s = vec![format!("10 bytes come: {}", w.send(Other, b"abcdefghij"))];
        s.push(format!("  a read of 4 bytes: {}", w.read(This, 4)));
        s.push(format!("    {}", w.it_has(1)));
        s.push(format!(
            "    a read without a record: {}",
            w.plain_read(This)
        ));
        s
    });
    for room in [10, 0] {
        all.plays(|w| {
            let head = format!("a read of {room} bytes, and nothing is there");
            let mut s = vec![format!("{head}: {}", w.read(This, room))];
            s.push(format!("  a while later: {}", w.told(0)));
            for (len, bytes) in [(0, b"".as_slice()), (5, b"hello")] {
                s.push(format!("  {len} bytes come: {}", w.send(Other, bytes)));
                s.push(format!("    the read: {}", w.told(0)))
            }
            if room != 0 {
                s.push(format!("    {}", w.it_has(0)))
            }
            s.push(format!(
                "    a read without a record: {}",
                w.plain_read(This)
            ));
            s
        })
    }
    all.plays(|w| {
        let mut s = vec![format!("a send of 1 byte: {}", w.send(This, b"x"))];
        s.push(format!("  then: {}", w.last()));
        s.push(format!("  the other side reads: {}", w.plain_read(Other)));
        s
    });
    all.plays(|w| {
        let s = format!("a send of 0 bytes: {}", w.send(This, b""));
        vec![s, format!("  then: {}", w.last())]
    });
    all.plays(|w| {
        let head = "a send of 2, 0 and 3 bytes in one call";
        let mut s = vec![format!("{head}: {}", w.send(This, b"abcde"))];
        s.push(format!("  then: {}", w.last()));
        s.push(format!("  the other side reads: {}", w.plain_read(Other)));
        s
    })
}
fn long_sends(all: &mut Recording) {
    for (len, others) in [
        (
            LIMIT,
            [(
                "a while later: told true",
                "has found room by itself: nobody has read",
            )]
            .as_slice(),
        ),
        (LONG, &[]),
    ] {
        all.plays_but(others, |w| {
            let bytes = vec![b'f'; len];
            let mut took = Vec::new();
            while let Some(its) = w.plain_send(This, &bytes) {
                took.push(its);
                assert!(took.len() < MANY, "{TAKES_ALL}")
            }
            let part = took.iter().any(|its| *its != len);
            let first = if took[0] == len { "all" } else { "a part" };
            let waits = Win32Error::SOCKETS_WOULD_WAIT.as_u32();
            let sum: usize = took.iter().sum();
            let mut s = vec![
                format!(
                    "sends of {len} bytes without a record, and nobody reads: the first takes {first}, one took only a part {part}, then error {waits}"
                ),
                format!(
                    "  together they took at least 65536 {}, less than 16777216 {}",
                    sum >= 65536,
                    sum < 16777216
                ),
            ];
            s.push(format!("  a send of 1 byte with a record: {}", w.send(This, b"x")));
            s.push(format!("    a while later: {}", w.told(0)));
            let (read, then) = w.reads_all(Other);
            assert_eq!(read, sum + 1, "what was sent");
            s.push(format!("  the other side reads: all, {then}"));
            s.push("    in their order true".to_owned());
            s.push(format!("    the send: {}", w.told(0)));
            let one = w.plain_send(This, b"x").expect("there is room");
            s.push(format!("  a send of 1 byte without a record: 1 error 0 count {one}"));
            s
        })
    }
    all.plays(|w| {
        let head = format!("a send of {LONG} bytes with a record, and nobody reads");
        let mut s = vec![format!("{head}: {}", w.send(This, &[b'l'; LONG]))];
        s.push(format!("  a while later: {}", w.told(0)));
        let (read, then) = w.reads_all(Other);
        assert_eq!(read, LONG, "what was sent");
        s.push(format!("  the other side reads: all, {then}"));
        s.push(format!("    the send: {}", w.told(0)));
        s
    });
    all.plays(|w| {
        let long = w.is_full(This);
        let mut s = vec!["one long send after the other: it waits, and nobody reads".to_owned()];
        s.push(format!(
            "  5 bytes more behind it: {}",
            w.send(This, b"hello")
        ));
        s.push(format!("    a while later: {}", w.told(long + 1)));
        s.push(format!("    the long one: {}", w.told(long)));
        let (_, then) = w.reads_all(Other);
        s.push(format!("  the other side reads: all, {then}"));
        s.push("    in their order true".to_owned());
        s.push(format!("    the long one: {}", w.told(long)));
        s.push(format!("    the one behind it: {}", w.told(long + 1)));
        s
    })
}
fn the_other_side_goes(all: &mut Recording) {
    all.plays(|w| {
        let mut s = vec![format!("a read waits: {}", w.read(This, 10))];
        s.push(format!(
            "  the other side shuts its sending: {}",
            w.shuts_sending(Other)
        ));
        s.push(format!("    the read: {}", w.told(0)));
        for (what, room) in [("the next read", 10), ("a read of 0 bytes", 0)] {
            s.push(format!("    {what}: {}", w.read(This, room)));
            s.push(format!("      then: {}", w.last()))
        }
        s.push(format!(
            "    a read without a record: {}",
            w.plain_read(This)
        ));
        s.push(format!(
            "  5 bytes go the other way: {}",
            w.send(This, b"hello")
        ));
        s.push(format!("    they are read: {}", w.plain_read(Other)));
        s.push(format!(
            "  the one that shut it sends: {}",
            w.send(Other, b"hello")
        ));
        s.push(format!("  it shuts it again: {}", w.shuts_sending(Other)));
        s.push(format!("  its read waits: {}", w.read(Other, 10)));
        let read = w.ops.len() - 1;
        s.push(format!(
            "  this side does the same: {}",
            w.shuts_sending(This)
        ));
        s.push(format!("    the read: {}", w.told(read)));
        s
    });
    all.plays(|w| {
        let mut s = vec![format!("a read of 0 bytes waits: {}", w.read(This, 0))];
        s.push(format!(
            "  the other side shuts its sending: {}",
            w.shuts_sending(Other)
        ));
        s.push(format!("    the read: {}", w.told(0)));
        s.push(format!(
            "    a read without a record: {}",
            w.plain_read(This)
        ));
        s
    });
    all.plays(|w| {
        let mut s = vec![format!("5 bytes come: {}", w.send(Other, b"hello"))];
        s.push(format!(
            "  the other side shuts its sending: {}",
            w.shuts_sending(Other)
        ));
        s.push(format!(
            "  and closes: {}",
            w.closes(Other, Linger::AsAlways)
        ));
        s.push(format!("  a read: {}", w.read(This, 10)));
        s.push(format!("    then: {}", w.last()));
        s.push(format!("    {}", w.it_has(1)));
        s.push(format!("  the next read: {}", w.read(This, 10)));
        s.push(format!("    then: {}", w.last()));
        s
    });
    all.plays(|w| {
        let mut s = vec![format!("a read waits: {}", w.read(This, 10))];
        w.side(This).shuts_receiving();
        s.push("  its own side shuts its receiving: 1 error 0".to_owned());
        s.push(format!("    the read: {}", w.told(0)));
        s.push(format!("    the next read: {}", w.read(This, 10)));
        s.push(format!("      then: {}", w.last()));
        let never = w.last();
        s.push(format!(
            "  the other side sends: {}",
            w.send(Other, b"hello")
        ));
        s.push(format!("    the first read: {}", w.told(0)));
        s.push(format!("    the second read: {never}"));
        s.push(format!("  and once more: {}", w.send(Other, b"hello")));
        s.push(format!("  the other side reads: {}", w.read(Other, 10)));
        s.push(format!("    then: {}", w.last()));
        s
    });
    for (unread, linger, how) in [
        (false, Linger::AsAlways, "  the other side closes"),
        (
            true,
            Linger::AsAlways,
            "  the other side closes, and has 5 bytes unread",
        ),
        (
            false,
            Linger::Zero,
            "  the other side closes with the linger {1, 0}",
        ),
    ] {
        all.plays(|w| {
            let mut s = vec![format!("a read waits: {}", w.read(This, 10))];
            if unread {
                s.push(format!(
                    "  5 bytes go to the other side: {}",
                    w.send(This, b"hello")
                ))
            }
            s.push(how.to_owned());
            s.push(format!("    its close: {}", w.closes(Other, linger)));
            s.push(format!("    the read: {}", w.told(0)));
            all_refused(w, &mut s);
            s
        })
    }
    all.plays(|w| {
        let head = "5 bytes come, and nobody reads";
        let mut s = vec![format!("{head}: {}", w.send(Other, b"hello"))];
        let closes = w.closes(Other, Linger::Zero);
        s.push(format!(
            "  the other side closes with the linger {{1, 0}}: {closes}"
        ));
        for what in ["a read", "the next read"] {
            s.push(format!("  {what}: {}", w.read(This, 10)));
            s.push(format!("    then: {}", w.last()))
        }
        s
    });
    all.plays(|w| {
        let mut s = vec![format!("a read waits: {}", w.read(This, 10))];
        let long = w.is_full(This);
        s.push("  and a long send: it waits, and nobody reads".to_owned());
        s.push(format!(
            "  the other side closes: {}",
            w.closes(Other, Linger::AsAlways)
        ));
        s.push(format!("    the read: {}", w.told(0)));
        s.push(format!("    the send: {}", w.told(long)));
        s.push(format!("    the next send: {}", w.send(This, b"hello")));
        s.push(format!("      then: {}", w.last()));
        s
    })
}
fn its_own_side_goes(all: &mut Recording) {
    for (how, cancels, linger) in [
        ("  its socket is closed", false, Linger::AsAlways),
        (
            "  both are cancelled first, as libuv does it",
            true,
            Linger::AsAlways,
        ),
        (
            "  its socket is closed with the linger {1, 0}",
            false,
            Linger::Zero,
        ),
    ] {
        all.plays(|w| {
            let mut s = vec![format!("a read waits: {}", w.read(This, 10))];
            let long = w.is_full(This);
            s.push("  and a long send: it waits, and nobody reads".to_owned());
            s.push(how.to_owned());
            if cancels {
                let both = w.ends(This, Ends::Cancelled);
                s.push(format!("    the read is cancelled: {both}"));
                s.push(format!("    and all sends: {both}"))
            }
            s.push(format!("    its close: {}", w.closes(This, linger)));
            s.push(format!("    the read: {}", w.told(0)));
            s.push(format!("    the send: {}", w.told(long)));
            let (read, then) = w.reads_all(Other);
            // What the cancelled send had isn't among them here. The line says the same.
            let what = if read == 0 { "nothing" } else { "all" };
            s.push(format!("  the other side reads: {what}, {then}"));
            s
        })
    }
}
fn somebody_cancels(all: &mut Recording) {
    all.plays(|w| {
        vec![
            format!(
                "nothing waits, and all are cancelled: {}",
                w.ends(This, Ends::Cancelled)
            ),
            // It says yes whatever there is.
            "  `CancelIo`: 1 error 777".to_owned(),
        ]
    });
    for (head, room) in [("a read waits", 10), ("a read of 0 bytes waits", 0)] {
        all.plays(|w| {
            let mut s = vec![format!("{head}: {}", w.read(This, room))];
            s.push(format!(
                "  by its record: {}",
                w.ends(This, Ends::Cancelled)
            ));
            s.push(format!("    the read: {}", w.told(0)));
            s.push(format!("  and again: {}", w.ends(This, Ends::Cancelled)));
            s.push(format!("  5 bytes come: {}", w.send(Other, b"hello")));
            let next = w.read(This, 10);
            let has = w.it_has(w.ops.len() - 1);
            s.push(format!("    the next read: {next}, {has}"));
            s
        })
    }
    all.plays(|w| {
        let mut s = vec![format!("a read waits: {}", w.read(This, 10))];
        s.push(format!("  5 bytes come: {}", w.send(Other, b"hello")));
        s.push(format!("    the read: {}", w.told(0)));
        s.push(format!(
            "  and then it's cancelled: {}",
            w.ends(This, Ends::Cancelled)
        ));
        s.push(format!("    {}", w.it_has(0)));
        s
    });
    all.plays(|w| {
        let head = "a read waits, and another thread cancels it";
        let mut s = vec![format!("{head}: {}", w.read(This, 10))];
        s.push(format!("  that thread: {}", w.ends(This, Ends::Cancelled)));
        s.push(format!("    the read: {}", w.told(0)));
        s
    });
    let late = (
        "and as much of the long send as its record says: false",
        LATE,
    );
    const MORE: &str = "says how much a side holds: on Windows there was room for one more, and how much that is the core will say";
    let more = [
        ("a send of 5 bytes after it", MORE),
        ("the send after it: told false", MORE),
    ];
    for (read_first, others) in [(false, [late].as_slice()), (true, &more)] {
        all.plays_but(others, |w| {
            let long = w.is_full(This);
            let mut s = vec!["a long send: it waits, and nobody reads".to_owned()];
            if read_first {
                w.read(Other, 10);
                s.push(format!("  10 bytes of it are read: {}", w.told(long)))
            }
            s.push(format!(
                "  by its record: {}",
                w.ends(This, Ends::Cancelled)
            ));
            s.push(format!("    the send: {}", w.told(long)));
            s.push(format!(
                "  a send of 5 bytes after it: {}",
                w.send(This, b"hello")
            ));
            let after = w.ops.len() - 1;
            let (read, then) = w.reads_all(Other);
            let taken = LIMIT - if read_first { 10 } else { 0 };
            let of_the_long = read - taken - 5;
            let says = if read_first { LONG } else { 0 };
            assert_eq!(then, "then nothing more");
            s.push("  the other side reads what was taken: true".to_owned());
            let agrees = of_the_long == says;
            s.push(format!(
                "    and as much of the long send as its record says: {agrees}"
            ));
            assert!(agrees, "a record says what has arrived");
            s.push("    and the 5 bytes behind it: true, then 10035".to_owned());
            s.push(format!("  the send after it: {}", w.told(after)));
            s.push(format!(
                "  5 bytes go the other way: {}",
                w.send(Other, b"hello")
            ));
            s.push(format!("    they are read: {}", w.read(This, 10)));
            s.push(format!("      then: {}", w.last()));
            s
        })
    }
    for how in ["`CancelIo`", "`CancelIoEx` for all"] {
        all.plays_but(
            &[(
                "the other side reads as much as the records say: false",
                LATE,
            )],
            |w| {
                let mut s = vec![format!("a read waits: {}", w.read(This, 10))];
                let long = w.is_full(This);
                s.push("  and a long send: it waits, and nobody reads".to_owned());
                s.push(format!(
                    "  and 5 bytes behind it: {}",
                    w.send(This, b"hello")
                ));
                s.push(format!("  {how}: {}", w.ends(This, Ends::Cancelled)));
                s.push(format!("    the read: {}", w.told(0)));
                s.push(format!("    the long send: {}", w.told(long)));
                s.push(format!("    the one behind it: {}", w.told(long + 1)));
                let (read, _) = w.reads_all(Other);
                let same = read == LIMIT;
                s.push(format!(
                    "  the other side reads as much as the records say: {same}, then 10035"
                ));
                s
            },
        )
    }
}
fn handles_and_threads(all: &mut Recording) {
    for how in ["DuplicateHandle", "WSADuplicateSocketW"] {
        all.leaves_out(
            &["a second port for a socket that has one"],
            "which port a handle has is decided where the port is",
        );
        let port = ("a second port for the copy", "is about the port");
        all.plays_but(&[port], |w| {
            let mut s = vec![format!("a copy by `{how}`")];
            s.push(format!("  a read by the copy: {}", w.read(This, 10)));
            s.push(format!("    5 bytes come: {}", w.send(Other, b"hello")));
            s.push(format!("    the read: {}", w.told(0)));
            s.push(format!("  5 bytes come: {}", w.send(Other, b"hello")));
            s.push(format!("  a read by the copy: {}", w.read(This, 10)));
            s.push(format!("    then: {}", w.last()));
            s.push(format!("  the other side reads: {}", w.read(Other, 10)));
            let theirs = w.ops.len() - 1;
            s.push(format!(
                "  a read by the first one waits: {}",
                w.read(This, 10)
            ));
            let first = theirs + 1;
            // Only the handle goes. The socket has another one, so no rule is asked.
            w.ops[first].handle_gone = true;
            s.push("  the first one is closed: 1 error 0".to_owned());
            s.push(format!("    its read: {}", w.told(first)));
            s.push(format!("    the other side's read: {}", w.told(theirs)));
            s.push(format!("  5 bytes come: {}", w.send(Other, b"hello")));
            s.push(format!("    the first one's read: {}", w.told(first)));
            s.push(format!("  a read by the copy: {}", w.read(This, 10)));
            let last = w.ops.len() - 1;
            s.push(format!("    then: {}", w.told(last)));
            s.push(format!(
                "  the copy is closed too: {}",
                w.closes(This, Linger::AsAlways)
            ));
            s.push(format!("    its read: {}", w.told(last)));
            s.push(format!("    the other side's read: {}", w.told(theirs)));
            s
        })
    }
    for (port, is) in [(Port::Has, true), (Port::HasNone, false)] {
        all.plays(|w| {
            let mut s = vec![format!(
                "a thread begins what follows, and the socket has a port: {is}"
            )];
            s.push(format!("  a read: {}", w.read(This, 10)));
            s.push(format!("    5 bytes come: {}", w.send(Other, b"hello")));
            s.push(format!(
                "    the read is over, and then the thread ends: {}",
                w.told(0)
            ));
            s.push(format!("  a read waits: {}", w.read(This, 10)));
            let read = w.ops.len() - 1;
            let long = w.is_full(This);
            s.push("  and a long send, and the thread ends".to_owned());
            if let Err(why) = outlives_its_thread(port) {
                w.ends(This, why);
            }
            s.push(format!("    the read: {}", w.told(read)));
            s.push(format!("    the send: {}", w.told(long)));
            s.push(format!("  5 bytes come: {}", w.send(Other, b"hello")));
            s.push(format!("    the read: {}", w.told(read)));
            let (_, then) = w.reads_all(Other);
            s.push(format!("  the other side reads: all, {then}"));
            s.push(format!("    the send: {}", w.told(long)));
            s
        })
    }
    all.leaves_out(
        &[
            "with the flags 0",
            "with the flags 1",
            "with the flags 2",
            "with the flags 3",
        ],
        "whether a packet comes is decided where it is for pipes",
    )
}
/// A program ends, and its socket with it. It makes no difference whether it ends by itself.
fn children(all: &mut Recording) {
    for how in ["it ends by itself", "it's ended"] {
        all.plays(|w| {
            let head = "a child sends 5 bytes, and a read of its own waits".to_owned();
            let mut s = vec![head];
            w.send(Other, b"hello");
            w.read(Other, 10);
            s.push(format!("  they are read: {}", w.plain_read(This)));
            s.push(format!("  the next read waits: {}", w.read(This, 10)));
            let read = w.ops.len() - 1;
            s.push(format!("  {how}"));
            w.goes(Other, Goes::WithItsProgram, Linger::AsAlways);
            s.push(format!("    the read: {}", w.told(read)));
            after_a_break(w, &mut s);
            s
        })
    }
    for (how, others) in [
        ("it ends by itself", [].as_slice()),
        (
            "it's ended",
            &[(
                "the other side reads something false",
                "says the same in other words",
            )],
        ),
    ] {
        all.plays_but(others, |w| {
            let gets = w.send(This, b"hello");
            let mut s = vec![format!(
                "a child gets 5 bytes and doesn't read them: {gets}"
            )];
            w.is_full(Other);
            s.push("  one long send of it after the other, until one waits".to_owned());
            s.push(format!("  {how}"));
            w.goes(Other, Goes::WithItsProgram, Linger::AsAlways);
            let (read, then) = w.reads_all(This);
            assert_eq!(read, 0, "what it had sent is lost");
            if others.is_empty() {
                s.push(format!("    the other side reads: nothing, {then}"))
            }
            after_a_break(w, &mut s);
            s
        })
    }
}
fn after_a_break(w: &mut Pair, s: &mut Vec<String>) {
    s.push(format!("    one more read: {}", w.read(This, 10)));
    s.push(format!("      then: {}", w.last()));
    s.push(format!("    a send: {}", w.send(This, b"hello")));
    s.push(format!("      then: {}", w.last()))
}
