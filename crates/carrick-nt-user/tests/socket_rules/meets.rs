//! `socket_meets.json`: who may be bound beside whom, who listens and who comes, and what an accept and a connect hear.
use super::Recording;
use carrick_nt_abi::Win32Error;
use carrick_nt_user::socket_rules::{
    Ends, Family, Finds, Going, LONGEST_QUEUE, Left, Meets, News, Reads, Sends, Side, Stands, Wish,
    comes, error, queue, stand_beside, status,
};
use carrick_nt_user::{HasBegun, why_no_socket};

/// A call that only says yes or no.
fn says(its: Result<Stands, Win32Error>) -> String {
    match its {
        Ok(_) => "true error 0".to_owned(),
        Err(why) => format!("false error {}", why.as_u32()),
    }
}
/// A call with a record: it goes on, or it never began.
fn begins(its: Result<(), Win32Error>) -> String {
    match its {
        Ok(()) => "0 error 997, it goes on".to_owned(),
        Err(why) => format!("0 error {}, status 0x103", why.as_u32()),
    }
}
/// What the record says when it's over.
fn over(of: Going, its: Result<u32, Ends>) -> String {
    match its {
        Ok(count) => format!("in the end 1 error 0 count {count}, status 0x0"),
        Err(why) => {
            let (error, status) = (error(why).as_u32(), status(of, why).as_u32());
            format!("in the end 0 error {error} count 0, status {status:#x}")
        }
    }
}
fn came(finds: Finds) -> String {
    over(Going::Connect, comes(finds).map(|()| 0))
}
/// Both of a socket's addresses, or why it doesn't know them.
fn knows(stands: Stands, own: &str) -> String {
    let its = |knows: Result<(), Win32Error>, address: &str| match knows {
        Ok(()) => format!("0 error 0 {address} with its port true"),
        Err(why) => format!("-1 error {}", why.as_u32()),
    };
    // The other one is on the same machine, and so it has the same address.
    let [own, other] = [
        its(stands.knows_its_address(), own),
        its(stands.knows_the_other(), own),
    ];
    format!("its own address {own}; the other's {other}")
}
/// What is said of one that is alone. It has `length` bytes of address.
fn has(stands: Stands, address: &str, length: usize) -> String {
    match stands.knows_its_address() {
        Ok(()) => format!("0 error 0, {address} length {length}, it has a port true"),
        Err(why) => format!("-1 error {}", why.as_u32()),
    }
}
fn bound() -> Stands {
    Stands::New.binds(Family::Own).expect("it's new")
}
fn listens() -> Stands {
    bound().listens().expect("it has an address")
}
const V4: &str = "127.0.0.1";
const V6: &str = "::1";
const OPTION: &str = "is an option, or what it does";
const UPDATE: (&str, &str) = ("its update", OPTION);
const WISH: (&str, &str) = ("the wish to ask only once", OPTION);
const BESIDE: (&str, &str) = (
    "the addresses beside the accept",
    "is how an address is written",
);
const CLOSED: &str = "only says that a close goes well";

#[test]
fn sockets_meet_as_on_windows() {
    let receipt = include_str!("../../../../tests/oracle/receipts/socket_meets.json");
    let mut all = Recording::new(receipt);
    all.leaves_out(
        &["`AcceptEx` by its number", "`ConnectEx` by its number"],
        "is how a program finds the function",
    );
    listeners(&mut all);
    somebody_comes(&mut all);
    queues(&mut all);
    somebody_goes(&mut all);
    refused(&mut all);
    beside(&mut all);
    all.ends()
}
fn listeners(all: &mut Recording) {
    for (address, length) in [(V4, 16), (V6, 28)] {
        for who in ["Node", "Go"] {
            let mut others = vec![("it gets a port", OPTION), ("its two flags", OPTION)];
            if who == "Node" {
                others.extend([("it never waits", OPTION), ("nobody inherits it", OPTION)])
            }
            if address == V6 {
                others.push(("it's for both families", OPTION))
            }
            let other = listens().knows_the_other().expect_err("it has no other");
            all.says(
                &others,
                &[
                    format!("a listener on {address}, as {who} does it"),
                    format!(
                        "  before it's bound, its own address: {}",
                        has(Stands::New, address, length)
                    ),
                    format!("  it's bound: {}", says(Stands::New.binds(Family::Own))),
                    format!("  it listens: {}", says(bound().listens())),
                    format!("  its own address: {}", has(listens(), address, length)),
                    format!("  the other's address: -1 error {}", other.as_u32()),
                ],
            )
        }
        all.leaves_out(
            &["the protocol's record"],
            "is what a program hears of a protocol",
        )
    }
    for address in [V6, "::ffff:127.0.0.1"] {
        all.says(
            &[("a socket for IPv6 only", OPTION)],
            &[
                format!(
                    "  bound to {address}: {}",
                    says(Stands::New.binds(Family::Own))
                ),
                format!("  its own address: {}", has(bound(), address, 28)),
            ],
        )
    }
}
fn somebody_comes(all: &mut Recording) {
    let accepts = || begins(listens().accepts(Stands::New));
    let accepted = || over(Going::Accept, Ok(0));
    for (address, any) in [(V4, "0.0.0.0"), (V6, "::")] {
        for who in ["Node", "Go"] {
            all.says(
                &[
                    (
                        "it: a packet after a second",
                        "is what each one says that goes on",
                    ),
                    UPDATE,
                    BESIDE,
                    ("the accepted one's options", OPTION),
                ],
                &[
                    format!("on {address}, as {who} does it"),
                    format!("  an accept, and nobody is there: {}", accepts()),
                    format!(
                        "  somebody is bound to any address: {}",
                        knows(bound(), any)
                    ),
                    format!("    and comes: {}", came(Finds::Room)),
                    format!("  the accept: {}", accepted()),
                    format!("  the accepted one: {}", knows(Stands::Accepted, address)),
                    format!("    then: {}", knows(Stands::Connected, address)),
                    format!("  the one that came: {}", knows(Stands::HasCome, address)),
                    format!("    then: {}", knows(Stands::Connected, address)),
                ],
            )
        }
    }
    for who in ["Node", "Go"] {
        let then = format!("    then: {}", knows(Stands::Connected, V4));
        all.says(
            &[UPDATE],
            &[
                format!("on {V4}, as {who} does it, and the other way round"),
                format!(
                    "  somebody comes, and nobody has called accept: {}",
                    came(Finds::Room)
                ),
                then.clone(),
                format!(
                    "  an accept, and somebody stands in the queue: {}",
                    accepts()
                ),
                format!("    it: {}", accepted()),
                then,
            ],
        )
    }
    all.says(
        &[BESIDE],
        &[
            "a listener for both families, and somebody comes with IPv4".to_owned(),
            format!("  somebody comes: {}", came(Finds::Room)),
            format!("    it: {}", knows(Stands::Connected, V4)),
            format!(
                "  the accepted one: {}",
                knows(Stands::Connected, "::ffff:127.0.0.1")
            ),
        ],
    );
    all.leaves_out(
        &[
            "three came one after the other, and three accepts get number 1 2 3",
            "three accepts wait, and the first one that comes gets accept number 3",
            "three accepts wait, and the second one that comes gets accept number 2",
        ],
        "says who is next, and the core keeps those who wait",
    );
    let number = (
        "the other's address: 0 error 0, it is number",
        "says who is next",
    );
    // The other side has closed and nothing more, so the connection is accepted, and a read hears the end.
    let mut side = Side::NEW;
    side.is_told(News::HasClosed);
    assert_eq!(side.reads(Left::Nothing), Ok(Reads::TheEnd));
    all.says(
        &[UPDATE, number],
        &[
            "somebody comes and goes, broken off false, and another one comes".to_owned(),
            format!("  an accept: {}", accepted()),
            format!("    it reads: {}", over(Going::Read, Ok(0))),
        ],
    );
    all.says(
        &[UPDATE, number],
        &[
            "somebody comes and goes, broken off true, and another one comes".to_owned(),
            format!("  an accept: {}", over(Going::Accept, Err(Ends::BrokenOff))),
        ],
    )
}
fn queues(all: &mut Recording) {
    for (wanted, called) in [
        (1, "1"),
        (4, "4"),
        (511, "511, Node's number"),
        (i32::MAX, "as many as there can be, Go's number"),
    ] {
        let finds = |stand: u32| {
            if stand < queue(wanted) {
                Finds::Room
            } else {
                Finds::AFullQueue
            }
        };
        let mut stand = 0;
        // No queue on Windows was longer than this.
        while stand < 1_000 && comes(finds(stand)).is_ok() {
            stand += 1
        }
        let hears = comes(finds(stand)).map_err(|why| error(why).as_u32());
        let hears = hears.expect_err("the queue has no end");
        let mut ours = vec![
            format!("a queue for {called}: {stand} can come, and the next one hears {hears}"),
            format!("  one more: {}", came(finds(stand))),
        ];
        let again = (
            "one is accepted, and one more comes",
            "has no room yet on Windows, if the queue was as long as can be",
        );
        let others = if queue(wanted) == LONGEST_QUEUE {
            vec![again]
        } else {
            ours.push(format!("  {}: {}", again.0, came(finds(stand - 1))));
            Vec::new()
        };
        ours.push(format!("  and another one: {}", came(finds(stand))));
        all.says(&others, &ours)
    }
    let nobody = format!("  somebody comes: {}", came(Finds::Nobody));
    all.says(
        &[],
        &[
            format!("nobody listens on {V4}, without a wish"),
            format!("  somebody comes: {}", begins(bound().connects())),
            nobody.clone(),
        ],
    );
    for address in [V4, V6] {
        for who in ["Node", "Go"] {
            let head = format!("nobody listens on {address}, as {who} does it");
            all.says(&[WISH], &[head, nobody.clone()])
        }
    }
}
fn somebody_goes(all: &mut Recording) {
    let accepts = || begins(listens().accepts(Stands::New));
    let next = format!(
        "  the next one that comes is accepted: {}",
        knows(Stands::Connected, V4)
    );
    let listener = ("the listener is closed", CLOSED);
    let its_socket = ("the socket for it is closed", CLOSED);
    let goes = status(Going::Accept, Ends::ItsSocketGoes).as_u32();
    let goes = format!("    an accept: in the end the status {goes:#x}");
    all.says(
        &[listener, its_socket],
        &[
            "an accept waits, and somebody closes a socket".to_owned(),
            format!("  an accept: {}", accepts()),
            format!(
                "    the accept: {}",
                over(Going::Accept, Err(Ends::ItsSocketGoes))
            ),
            next.clone(),
            format!("  another accept: {}", accepts()),
            format!("  another accept: {}", accepts()),
            goes.clone(),
            goes,
        ],
    );
    let mut side = Side::NEW;
    let waits = side
        .reads(Left::Nothing)
        .map(|its| assert_eq!(its, Reads::Waits));
    let waits = format!("  one that nobody has accepted reads: {}", begins(waits));
    let hears = over(Going::Read, Err(Ends::NobodyAccepted));
    let hears = format!("  closed, and that read: {hears}");
    let beside = stand_beside(Meets::Accepted, Wish::Nothing).map(|()| Stands::Bound);
    assert_eq!(side.sends(Left::Some), Ok(Sends::Goes));
    assert_eq!(side.reads(Left::Some), Ok(Reads::Bytes));
    all.says(
        &[],
        &[
            "the listener goes, one is accepted, two aren't".to_owned(),
            waits.clone(),
            waits,
            hears.clone(),
            hears,
            format!("  the first of them: {}", knows(Stands::Connected, V4)),
            format!(
                "  the accepted one's other side sends 1 byte: {}",
                over(Going::Send, Ok(1))
            ),
            format!("    the accepted one reads: {}", over(Going::Read, Ok(1))),
            format!("  a new socket for the same port: {}", says(beside)),
            format!("  somebody comes to that port: {}", came(Finds::Nobody)),
        ],
    );
    all.says(
        &[
            (
                "it's cancelled",
                "says whether there was something to cancel",
            ),
            listener,
            its_socket,
        ],
        &[
            format!("an accept, and nobody is there: {}", accepts()),
            format!(
                "  the accept: {}",
                over(Going::Accept, Err(Ends::Cancelled))
            ),
            next,
        ],
    );
    all.leaves_out(
        &[
            "a listener with the flags 0",
            "a listener with the flags 1",
            "a listener with the flags 2",
            "a listener with the flags 3",
        ],
        "is about packets, and that is decided where it is for pipes",
    )
}
fn refused(all: &mut Recording) {
    use Stands::{Connected, New};
    let mut is = |what: &str, its: String| all.says(&[], &[format!("{what}: {its}")]);
    let none = Err(why_no_socket(HasBegun::Yes));
    is("an accept where no socket is", begins(none));
    is(
        "an accept at a socket without an address",
        begins(New.accepts(New)),
    );
    is(
        "a socket without an address connects",
        begins(New.connects()),
    );
    is(
        "a socket for IPv4 is bound to ::1",
        says(New.binds(Family::Another)),
    );
    is(
        "an accept at a socket that doesn't listen",
        begins(bound().accepts(New)),
    );
    for (what, its, of, why) in [
        (
            "a socket for IPv4 connects to ::1",
            bound().connects(),
            Going::Connect,
            Ends::NoSuchAddress,
        ),
        (
            "an accept with a byte too little for each address",
            listens().accepts(New),
            Going::Accept,
            Ends::Cancelled,
        ),
    ] {
        let end = format!("    it's cancelled: {}", over(of, Err(why)));
        all.says(&[], &[format!("{what}: {}", begins(its)), end])
    }
    let mut is = |what: &str, its: String| all.says(&[], &[format!("{what}: {its}")]);
    is(
        "a connected socket connects again",
        begins(Connected.connects()),
    );
    is(
        "an accept with a connected socket",
        begins(listens().accepts(Connected)),
    );
    all.leaves_out(
        &["a packet for any of them after a second"],
        "is about packets",
    )
}
/// An address, whether it means all of them, and how the recording calls it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct At {
    is_v6: bool,
    is_any: bool,
    only_v6: bool,
}
impl At {
    const fn new(is_v6: bool, is_any: bool, only_v6: bool) -> At {
        At {
            is_v6,
            is_any,
            only_v6,
        }
    }
    fn meets(self, other: At) -> Meets {
        if self.is_v6 != other.is_v6 {
            Meets::AnotherFamily
        } else if self.is_any != other.is_any {
            Meets::AllBesideOne
        } else if self.is_any && self.only_v6 != other.only_v6 {
            Meets::AllBesideAll
        } else {
            Meets::TheSame
        }
    }
}
/// The core will say how the two meet. Here the test does.
fn beside(all: &mut Recording) {
    let second = [
        ("127.0.0.1", At::new(false, false, false)),
        ("0.0.0.0", At::new(false, true, false)),
        ("::1", At::new(true, false, false)),
        ("::1 only IPv6", At::new(true, false, true)),
        ("::", At::new(true, true, false)),
        (":: only IPv6", At::new(true, true, true)),
    ];
    let names: Vec<&str> = second.iter().map(|(name, _)| *name).collect();
    let mut ours = vec![format!(
        "two sockets with one port, the second one is bound to: {}",
        names.join(", ")
    )];
    for (name, first) in second {
        // A listener for all addresses wasn't asked about.
        let listens = if first.is_any {
            [false].as_slice()
        } else {
            &[false, true]
        };
        for listens in listens {
            let its = second.map(|(_, second)| {
                let why = stand_beside(first.meets(second), Wish::Nothing).err();
                why.map_or(0, Win32Error::as_u32).to_string()
            });
            let its = its.join(" ");
            ours.push(format!(
                "  the first is bound to {name}, it listens {listens}: {its}"
            ))
        }
    }
    all.says(&[], &ours);
    let again = listens().listens().map_err(|why| why.as_u32());
    assert_eq!(again, Ok(Stands::Listens));
    all.says(
        &[],
        &[
            format!(
                "one socket is bound a second time: {}",
                says(bound().binds(Family::Own))
            ),
            "  it listens a second time: 0 error 0".to_owned(),
        ],
    )
}
