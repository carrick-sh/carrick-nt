//! What no program can make happen for certain: several wait at one port already, and then something happens to it.
extern crate std;
use super::*;
use crate::fake::{Processes, S, Shared, nobody_stops};
use carrick_ladder::alone::alone;
use carrick_sync::Top;
use carrick_wire::StartError;
use std::{sync::Mutex, vec::Vec};

/// What a process does, by its first byte.
const WAITS: u8 = 0;
const PUTS: u8 = 1;
/// More than go in one stretch.
const PUTS_MANY: u8 = 2;
const CLOSES: u8 = 3;
const MANY: u32 = 200;

/// Who has come back, and with which packet.
static CAME: Mutex<Vec<(u8, Option<u32>)>> = Mutex::new(Vec::new());
struct OnePort(Port<S>);
impl Shared for OnePort {
    fn new(_: &mut At<'_, Top>) -> Result<Self, NoMemory> {
        Ok(OnePort(Port::new()))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let port = &self.0;
        let &[does, who] = what else {
            return Err(StartError::BadProgram);
        };
        let packet = |bytes| Packet {
            key: 0,
            overlapped: 0,
            bytes,
        };
        let came = |with| CAME.lock().expect("nobody failed").push((who, with));
        match does {
            WAITS => match waits(cx, &nobody_stops(), port, Limit::Never) {
                Ok(Got::Packet(packet, _)) => came(Some(packet.bytes)),
                Ok(Got::Closed) => came(None),
                Err(_) => return Err(StartError::BadProgram),
            },
            PUTS => assert!(port.put(&mut cx.at, packet(who.into())).is_ok()),
            PUTS_MANY => {
                for nth in 0..MANY {
                    assert!(port.put(&mut cx.at, packet(nth)).is_ok())
                }
            }
            CLOSES => {
                let mut its = port.close(&mut cx.at);
                let mut stretches = 0;
                while its.goes_on(&mut cx.at) {
                    stretches += 1;
                    cx.breathe().expect("nobody kills it")
                }
                came(Some(stretches));
                let late = port.put(&mut cx.at, packet(0));
                assert!(matches!(late, Err(Refused::Closed)), "it's closed")
            }
            _ => unreachable!("no such byte"),
        }
        Ok(())
    }
}
/// It's started once all others sleep or have gone, so nothing here depends on who is faster.
fn then(all: &mut Processes, does: u8, who: u8) -> Vec<(u8, Option<u32>)> {
    all.start(&[does, who]);
    std::mem::take(&mut *CAME.lock().expect("nobody failed"))
}

#[test]
fn whoever_waits_is_let_go() {
    alone("port::tests::whoever_waits_is_let_go", || {
        let mut all = Processes::of::<OnePort>(2);
        for who in [1, 2, 3] {
            assert_eq!(then(&mut all, WAITS, who), [], "no packet is there");
        }
        // One packet for one of them, and whoever has waited longest gets it.
        assert_eq!(then(&mut all, PUTS, 10), [(1, Some(10))]);
        let mut both = then(&mut all, CLOSES, 4);
        both.sort();
        let told = [(2, None), (3, None), (4, Some(1))];
        assert_eq!(both, told, "nobody told them that the port is closed");
        assert_eq!(then(&mut all, WAITS, 5), [(5, None)], "it stays closed");
        all.stop()
    })
}
/// They go in stretches too, so whoever closes it lets others have a turn in between.
#[test]
fn many_may_wait_at_a_port_that_is_closed() {
    alone(
        "port::tests::many_may_wait_at_a_port_that_is_closed",
        || {
            let mut all = Processes::of::<OnePort>(2);
            const CLOSER: u8 = 130;
            for who in 0..CLOSER {
                assert_eq!(then(&mut all, WAITS, who), [], "no packet is there");
            }
            let mut heard = then(&mut all, CLOSES, CLOSER);
            heard.sort();
            // Two stretches of 64, and a shorter one.
            let told = (0..CLOSER).map(|who| (who, None));
            let told: Vec<_> = told.chain([(CLOSER, Some(3))]).collect();
            assert_eq!(heard, told, "all of them, and in stretches");
            assert_eq!(then(&mut all, WAITS, 0), [(0, None)], "it stays closed");
            all.stop()
        },
    )
}
/// Packets that nobody gets go in stretches.
#[test]
fn a_closed_port_lets_go_of_its_packets() {
    alone("port::tests::a_closed_port_lets_go_of_its_packets", || {
        let mut all = Processes::of::<OnePort>(1);
        assert_eq!(then(&mut all, PUTS_MANY, 0), []);
        assert_eq!(then(&mut all, WAITS, 1), [(1, Some(0))]);
        assert_eq!(then(&mut all, WAITS, 2), [(2, Some(1))]);
        // 198 are left: three stretches of 64, and a shorter one.
        assert_eq!(then(&mut all, CLOSES, 3), [(3, Some(3))]);
        assert_eq!(then(&mut all, WAITS, 4), [(4, None)]);
        all.stop()
    })
}
