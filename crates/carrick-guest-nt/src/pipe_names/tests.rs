//! The list with the core's own memory and pipes. `model` has what two threads can do at once.
extern crate std;
use super::{
    ours::{PipeName, comes_to, new_server},
    *,
};
use crate::{
    fake::{Processes, S, Shared},
    mutexes::Session,
    nt::Nt,
    pipes::{AllPipes, Size},
};
use carrick_kernel::{Cx, Kinds as OfKernel};
use carrick_ladder::alone::alone;
use carrick_mem::{Ref, TakeError};
use carrick_sync::{At, Top};
use carrick_wire::StartError;
use std::vec::Vec;

struct Piped(Nt<S>);
const ASKS: Asks = Asks {
    most: Most::Any,
    direction: Direction::Both,
    is_first: false,
};
fn name(cx: &mut Cx<'_, S>, text: &str) -> PipeName<S> {
    let its = PipeName::of(&mut cx.at, text.encode_utf16());
    its.expect("there is memory").expect("it's short")
}
fn makes_one(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Ref<Session<S>>,
    text: &str,
) -> (Ref<Server<S>>, bool) {
    let name = name(cx, text);
    let size = Size::of(65_536).expect("it isn't too large");
    let made = new_server(cx, all, session, name, ASKS, [size; 2]);
    made.unwrap_or_else(|_| panic!("there is memory"))
}
fn comes_by(cx: &mut Cx<'_, S>, session: &Session<S>, text: &str) -> Result<Ref<Side<S>>, NotCome> {
    let name = name(cx, text);
    let came = comes_to(&mut cx.at, session, &name, Wants::Both, || {
        Ok::<_, NotCome>(())
    });
    came.map(|(side, ())| side)
}
/// What nobody has any more goes when its CPU gets to that: at the latest before a program goes on. So here is such a place.
fn all_goes(cx: &mut Cx<'_, S>) {
    assert!(cx.breathe().is_ok(), "nobody kills it")
}
fn has_come(cx: &mut Cx<'_, S>, server: &Server<S>) -> bool {
    server.door.look(&mut cx.at).others_gone
}
fn is_over(cx: &mut Cx<'_, S>, side: &Side<S>) -> bool {
    let writes = side.writes.as_ref().expect("it may write");
    writes.is_broken(&mut cx.at)
}
impl Shared for Piped {
    fn new(kinds: &OfKernel<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Piped(Nt::new(kinds, at)?))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        let all = &self.0.pipes;
        let session = Session::new(&self.0, &mut cx.at)?;

        let (server, was_there) = makes_one(cx, all, &session, "A pipe \u{e4}");
        assert!(!was_there, "nobody else has the name");
        assert!(!has_come(cx, &server), "somebody comes before anybody has");
        let came = comes_by(cx, &session, "a PIPE \u{c4}");
        let side = came.unwrap_or_else(|why| panic!("in other letters: {why:?}"));
        all_goes(cx);
        assert!(has_come(cx, &server), "the server hears nothing");
        let second = comes_by(cx, &session, "A pipe \u{e4}");
        assert_eq!(second.err(), Some(NotCome::NoneFree));
        let another = comes_by(cx, &session, "A pipe");
        assert_eq!(another.err(), Some(NotCome::Nobody), "that is another name");
        assert!(!is_over(cx, &side), "both are there");
        drop(server);
        all_goes(cx);
        assert!(
            is_over(cx, &side),
            "the server has gone, and nobody says so"
        );
        let late = comes_by(cx, &session, "A pipe \u{e4}");
        assert_eq!(late.err(), Some(NotCome::Nobody), "the name has gone too");
        drop(side);

        // Many of one name. They are taken in the order in which they were made, also if some have gone before.
        let mut many: Vec<_> = (0..MANY)
            .map(|nth| {
                let (server, was_there) = makes_one(cx, all, &session, "many");
                assert_eq!(was_there, nth > 0, "number {nth}");
                Some(server)
            })
            .collect();
        for gone in many.iter_mut().step_by(3) {
            *gone = None
        }
        all_goes(cx);
        for server in many.iter().flatten() {
            assert!(!has_come(cx, server), "not in line");
            let came = comes_by(cx, &session, "many");
            assert!(came.is_ok(), "one is free");
            all_goes(cx);
            assert!(has_come(cx, server), "not in line")
        }
        assert_eq!(
            comes_by(cx, &session, "many").err(),
            Some(NotCome::NoneFree)
        );
        drop(many);
        all_goes(cx);
        assert_eq!(comes_by(cx, &session, "many").err(), Some(NotCome::Nobody));

        let long = std::iter::repeat_n(0x41, carrick_nt_user::PipeName::LONGEST);
        let its = PipeName::<S>::of(&mut cx.at, long.clone())?;
        assert!(its.is_some(), "it has just room");
        let its = PipeName::<S>::of(&mut cx.at, long.chain([0x41]))?;
        assert!(its.is_none(), "a letter too many");
        // `Budget` looks at its end whether all records have come back.
        Ok(())
    }
}
const MANY: usize = 100;
#[test]
fn a_pipe_has_a_name() {
    alone("pipe_names::tests::a_pipe_has_a_name", || {
        let mut all = Processes::of::<Piped>(1);
        all.start(&[]);
        all.stop()
    })
}
