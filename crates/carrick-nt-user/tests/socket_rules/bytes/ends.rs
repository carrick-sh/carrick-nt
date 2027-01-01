//! `socket_ends.json`: a connect that is cancelled, a program that ends, a close with something that waits and a copy of the handle, and who can have a port after that.
use super::*;
use carrick_nt_user::socket_rules::{Family, Finds, Meets, Stands, Wish, comes, stand_beside};

const PACKETS: (&str, &str) = (
    "another packet",
    "is about packets, and that is decided where it is for pipes",
);
const UPDATE: (&str, &str) = ("its update", "is an option, or what it does");

#[test]
fn sockets_end_as_on_windows() {
    let receipt = include_str!("../../../../../tests/oracle/receipts/socket_ends.json");
    let mut all = Recording::new(receipt);
    connects(&mut all);
    programs(&mut all);
    closes_beside_a_copy(&mut all);
    ports(&mut all);
    all.ends()
}

/// A socket that is bound, and the connect that it has begun.
struct Connects {
    stands: Stands,
    w: Pair,
}
impl Connects {
    fn new() -> Connects {
        let stands = Stands::New.binds(Family::Own).expect("it's new");
        let w = Pair::new();
        Connects { stands, w }
    }
    fn begins(&mut self) -> String {
        match self.stands.connects() {
            Ok(()) => {
                self.w.begins(This, Going::Connect, 0, Done::GoesOn);
                WAITS.to_owned()
            }
            Err(why) => self.w.refused(why),
        }
    }
    fn is_over(&mut self, its: Result<(), Ends>) -> String {
        let last = self.w.ops.last_mut().expect("it has begun");
        last.done = match its {
            Ok(()) => Done::Count(0),
            Err(why) => Done::Failed(why),
        };
        self.stands = Stands::after_a_connect(its);
        self.w.last()
    }
    fn is_cancelled(&mut self) -> String {
        let its = self.w.ends(This, Ends::Cancelled);
        self.stands = Stands::after_a_connect(Err(Ends::Cancelled));
        its
    }
}
fn connects(all: &mut Recording) {
    let mut c = Connects::new();
    let mut s = vec![format!(
        "it connects, and nobody listens there: {}",
        c.begins()
    )];
    let waits = c.w.waiting(This, Going::Connect).is_some();
    s.push(format!("  a while later it waits: {waits}"));
    s.push(format!("  in the end: {}", c.is_over(comes(Finds::Nobody))));
    all.says(&[], &s);
    for flags in [3, 0] {
        let mut s = vec![format!("with the flags {flags}")];
        for how in ["it's cancelled by its record", "all are cancelled"] {
            let mut c = Connects::new();
            s.push(format!(
                "  it connects, and nobody listens there: {}",
                c.begins()
            ));
            s.push(format!("    {how}: {}", c.is_cancelled()));
            s.push(format!("      it: {}", c.w.last()));
            s.push(format!("    and again: {}", c.is_cancelled()));
            s.push(format!(
                "    the same socket once more, and nobody listens: {}",
                c.begins()
            ));
            s.push(format!("      it's cancelled: {}", c.is_cancelled()));
            s.push(format!("      it: {}", c.w.last()));
            s.push(format!(
                "    the same socket, and somebody listens: {}",
                c.begins()
            ));
            s.push(format!("      it: {}", c.is_over(comes(Finds::Room))));
            assert_eq!(c.stands, Stands::HasCome);
            let mut w = c.w;
            s.push(format!(
                "      5 bytes go there: {}",
                w.send(This, b"hello")
            ));
            s.push(format!("        they are read: {}", w.plain_read(Other)));
            s.push(format!(
                "    its close: {}",
                w.closes(This, Linger::AsAlways)
            ))
        }
        let mut c = Connects::new();
        s.push(format!(
            "  it connects, and nobody listens there: {}",
            c.begins()
        ));
        s.push(format!(
            "    its socket is closed: {}",
            c.w.closes(This, Linger::AsAlways)
        ));
        s.push(format!("      it: {}", c.w.last()));
        s.push(format!(
            "    its own port, without a wish: {}",
            binds(Meets::HasGone, Wish::Nothing)
        ));
        all.says(&[PACKETS, UPDATE], &s)
    }
}

/// What is at the child's side of the connection as it ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum There {
    AReadWaits,
    Nothing,
    Unread,
    Sent,
}
fn programs(all: &mut Recording) {
    for (there, head) in [
        (There::AReadWaits, "a child's read waits"),
        (
            There::Nothing,
            "nothing of a child waits, and nothing is unread",
        ),
        (There::Unread, "a child has 5 bytes unread"),
        (
            There::Sent,
            "a child has sent 5 bytes, and nobody has read them",
        ),
    ] {
        for how in ["the child ends by itself", "the child is ended"] {
            all.plays(|w| {
                let mut s = vec![head.to_owned()];
                match there {
                    There::AReadWaits => assert_eq!(w.read(Other, 10), WAITS),
                    There::Nothing => {}
                    There::Unread => s.push(format!("  they are sent: {}", w.send(This, b"hello"))),
                    There::Sent => assert_eq!(w.send(Other, b"hello"), "1 error 0 count 5"),
                }
                let reads = there != There::Sent;
                if reads {
                    s.push(format!("  the other side reads: {}", w.read(This, 10)))
                }
                let read = w.ops.len() - 1;
                s.push(format!("  {how}"));
                w.goes(Other, Goes::WithItsProgram, Linger::AsAlways);
                if reads {
                    s.push(format!("    that read: {}", w.told(read)))
                }
                for _ in 0..2 {
                    says_then(w, &mut s, "    one more read", |w| w.read(This, 10))
                }
                for _ in 0..2 {
                    says_then(w, &mut s, "    a send", |w| w.send(This, b"hello"))
                }
                s
            })
        }
    }
}
/// What a call says, and what its record says after it.
fn says_then(
    w: &mut Pair,
    s: &mut Vec<String>,
    what: &str,
    does: impl FnOnce(&mut Pair) -> String,
) {
    let indent = " ".repeat(what.len() - what.trim_start().len());
    s.push(format!("{what}: {}", does(w)));
    s.push(format!("{indent}  then: {}", w.last()))
}

/// What becomes of a copy of the handle.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Copy {
    None,
    Stays,
    IsClosedToo,
}
const COPIES: [(Copy, &str); 3] = [
    (Copy::None, "without a copy"),
    (Copy::Stays, "with a copy that stays"),
    (Copy::IsClosedToo, "with a copy that is closed too"),
];
impl Pair {
    /// The first handle is closed. If the socket has another one, no rule is asked.
    fn closes_beside(&mut self, copy: Copy) -> String {
        if copy == Copy::None {
            return self.closes(This, Linger::AsAlways);
        }
        for op in self.ops.iter_mut().filter(|op| op.who == This) {
            op.handle_gone = true
        }
        "1 error 0".to_owned()
    }
}
fn closes_beside_a_copy(all: &mut Recording) {
    all.plays(|w| {
        let mut s = vec!["nothing waits".to_owned()];
        s.push(format!("  the other side reads: {}", w.read(Other, 10)));
        s.push(format!(
            "  its socket is closed: {}",
            w.closes_beside(Copy::None)
        ));
        s.push(format!("    the other side's read: {}", w.told(0)));
        says_then(w, &mut s, "  a send of the other side", |w| {
            w.send(Other, b"hello")
        });
        s
    });
    all.plays(|w| {
        let mut s = vec!["a long send, and nobody reads".to_owned()];
        assert_eq!(w.send(This, &[b'l'; LONG]), "1 error 0 count all");
        s.push("  it's over at once".to_owned());
        s.push(format!(
            "  its socket is closed: {}",
            w.closes_beside(Copy::None)
        ));
        s.push(format!("    the send: {}", w.told(0)));
        reads_the_rest(w, &mut s);
        s
    });
    for (copy, called) in COPIES {
        all.plays(|w| a_send_waits(w, copy, called))
    }
    for (copy, called) in COPIES {
        all.plays(|w| a_read_of_nothing_waits(w, copy, called))
    }
}
/// The other side reads all that has come, and then goes on.
fn reads_the_rest(w: &mut Pair, s: &mut Vec<String>) {
    let (read, then) = w.reads_all(Other);
    let what = if read == 0 { "nothing" } else { "all" };
    s.push(format!("  the other side reads: {what}, {then}"));
    says_then(w, s, "  one more read of it", |w| w.read(Other, 10));
    says_then(w, s, "  a send of it", |w| w.send(Other, b"hello"))
}
fn a_send_waits(w: &mut Pair, copy: Copy, called: &str) -> Vec<String> {
    let mut s = vec![format!("a send waits, and its socket is closed, {called}")];
    let long = w.is_full(This);
    s.push("  a long send: it waits, and nobody reads".to_owned());
    s.push(format!("  its socket is closed: {}", w.closes_beside(copy)));
    s.push(format!("    the send: {}", w.told(long)));
    if copy == Copy::IsClosedToo {
        s.push(format!(
            "  the copy is closed: {}",
            w.closes(This, Linger::AsAlways)
        ));
        s.push(format!("    the send: {}", w.told(long)))
    }
    reads_the_rest(w, &mut s);
    s.push(format!("    the send: {}", w.told(long)));
    if copy == Copy::Stays {
        says_then(w, &mut s, "  the copy sends", |w| w.send(This, b"hello"));
        // What the other side has sent lies there unread.
        s.push(format!(
            "  the copy is closed: {}",
            w.closes(This, Linger::AsAlways)
        ));
        says_then(w, &mut s, "  the other side reads", |w| w.read(Other, 10));
        says_then(w, &mut s, "  and again", |w| w.read(Other, 10))
    }
    s
}
fn a_read_of_nothing_waits(w: &mut Pair, copy: Copy, called: &str) -> Vec<String> {
    let mut s = vec![format!(
        "a read of 0 bytes waits, and its socket is closed, {called}"
    )];
    s.push(format!("  the other side reads: {}", w.read(Other, 10)));
    s.push(format!("  a read of 0 bytes: {}", w.read(This, 0)));
    let (theirs, its) = (0, 1);
    let both = |w: &Pair, s: &mut Vec<String>| {
        s.push(format!("    the read of 0 bytes: {}", w.told(its)));
        s.push(format!("    the other side's read: {}", w.told(theirs)))
    };
    s.push(format!("  its socket is closed: {}", w.closes_beside(copy)));
    both(w, &mut s);
    if copy == Copy::IsClosedToo {
        s.push(format!(
            "  the copy is closed: {}",
            w.closes(This, Linger::AsAlways)
        ));
        both(w, &mut s)
    }
    says_then(w, &mut s, "  the other side sends", |w| {
        w.send(Other, b"hello")
    });
    s.push(format!("    the read of 0 bytes: {}", w.told(its)));
    if copy == Copy::Stays {
        s.push(format!("  the copy reads: {}", w.plain_read(This)));
        s.push(format!(
            "  the copy is closed: {}",
            w.closes(This, Linger::AsAlways)
        ));
        s.push(format!("    the other side's read: {}", w.told(theirs)))
    }
    says_then(w, &mut s, "  one more read of the other side", |w| {
        w.read(Other, 10)
    });
    s
}

const WISHES: [(Wish, &str); 3] = [
    (Wish::Nothing, "without a wish"),
    (Wish::Together, "with `SO_REUSEADDR`"),
    (Wish::Alone, "with `SO_EXCLUSIVEADDRUSE`"),
];
/// A new socket wants a port, and listens if it gets that.
fn binds(beside: Meets, wish: Wish) -> String {
    match stand_beside(beside, wish) {
        Ok(()) => "bound 0, listens 0".to_owned(),
        Err(why) => format!("bound {}, listens 777", why.as_u32()),
    }
}
fn ports(all: &mut Recording) {
    for head in [
        "another socket has the port, and doesn't listen",
        "and now it listens",
    ] {
        let mut s = vec![head.to_owned()];
        for (wish, called) in WISHES {
            let its = binds(Meets::TheSame, wish);
            s.push(format!("  a second one, {called}: {its}"))
        }
        all.says(&[], &s)
    }
    let mut s = vec!["two are connected, and the listener is closed".to_owned()];
    for (wish, called) in WISHES {
        for (whose, beside) in [
            ("one that came", Meets::TheSame),
            ("listener", Meets::Accepted),
        ] {
            let its = binds(beside, wish);
            s.push(format!("  the port of the {whose}, {called}: {its}"))
        }
    }
    all.says(&[], &s);
    for how in [
        "the one that came closes first, and then the other one closes",
        "the accepted one closes first, and then the other one closes",
        "the one that came breaks it off, and then the other one closes",
    ] {
        let mut s = vec![how.to_owned()];
        for (wish, called) in WISHES {
            for when in ["at once", "a second later"] {
                for whose in ["one that came", "listener"] {
                    let its = binds(Meets::HasGone, wish);
                    s.push(format!(
                        "  the port of the {whose}, {when}, {called}: {its}"
                    ))
                }
            }
        }
        all.says(&[], &s)
    }
}
