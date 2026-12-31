//! What no program can make happen for certain: several wait at one port already, and then something happens to it.
extern crate std;
use super::*;
use crate::fake::{Processes, S, Shared, nobody_stops, one_of_plenty, plenty};
use carrick_kernel::Kinds;
use carrick_ladder::{alone::alone, fake_cpu::FakeCpu};
use carrick_mem::{Pool, TakeError};
use carrick_sync::Top;
use carrick_wire::{StartError, Ticks};
use std::{sync::Mutex, time::Duration, vec::Vec};

/// What a process does, by its first byte.
const WAITS: u8 = 0;
const PUTS: u8 = 1;
/// More than go in one stretch.
const PUTS_MANY: u8 = 2;
const CLOSES: u8 = 3;
/// For [`A_WHILE`] at most.
const WAITS_A_WHILE: u8 = 4;
/// So many that there is no room for another one.
const FILLS: u8 = 5;
/// Nobody needs it any more. The machine wants everything back when it stops.
const GOES: u8 = 6;
/// Of a full port, one packet's place is promised, and it comes or never does. Then all that it had is tried again.
const PROMISES: u8 = 7;
const MANY: u32 = 200;
const A_WHILE: Duration = Duration::from_millis(10);

/// Who has come back, and with which packet.
static CAME: Mutex<Vec<(u8, Option<u32>)>> = Mutex::new(Vec::new());
/// Whose time was over.
static LATE: Mutex<Vec<u8>> = Mutex::new(Vec::new());
/// There until somebody says [`GOES`]: a port, and a count for its packets.
struct OnePort {
    ports: Pool<Port<S>>,
    promised: Pool<Promised<S>>,
    its: Mutex<Option<Both>>,
}
type Both = (Ref<Port<S>>, Ref<Budget<S>>);
impl Shared for OnePort {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(OnePort {
            ports: Pool::new::<S>(),
            promised: Pool::new::<S>(),
            its: Mutex::new(None),
        })
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let &[does, who] = what else {
            return Err(StartError::BadProgram);
        };
        if does == GOES {
            drop(self.its.lock().expect("nobody failed").take());
            return Ok(());
        }
        let both = self.its.lock().expect("nobody failed").clone();
        let (port, count) = match both {
            Some(both) => both,
            None => {
                let port = Port::new(one_of_plenty(&mut cx.at)?);
                let port = Ref::new(&mut cx.at, &self.ports, port)?;
                let both = (port, plenty(&mut cx.at)?);
                *self.its.lock().expect("nobody failed") = Some(both.clone());
                both
            }
        };
        let packet = |bytes| Packet {
            key: 0,
            overlapped: 0,
            bytes,
            status: NtStatus::STATUS_SUCCESS,
        };
        let came = |with| CAME.lock().expect("nobody failed").push((who, with));
        match does {
            WAITS | WAITS_A_WHILE => {
                let limit = if does == WAITS {
                    Limit::Never
                } else {
                    Limit::After(A_WHILE)
                };
                match waits(cx, &nobody_stops(), &port, limit) {
                    Ok(Got::Packet(packet, _)) => came(Some(packet.bytes)),
                    Ok(Got::Closed) => came(None),
                    Err(Early::Refused(NtStatus::STATUS_TIMEOUT)) => {
                        LATE.lock().expect("nobody failed").push(who)
                    }
                    Err(_) => return Err(StartError::BadProgram),
                }
            }
            PUTS => assert!(port.put(&mut cx.at, &count, packet(who.into())).is_ok()),
            PUTS_MANY => {
                for nth in 0..MANY {
                    assert!(port.put(&mut cx.at, &count, packet(nth)).is_ok())
                }
            }
            PROMISES => {
                let from = (&self.promised, &count);
                let first = Port::promises(&port, &mut cx.at, from, 7).ok();
                let first = first.expect("there is room");
                // What it has promised is no room for others.
                for _ in 1..Port::<S>::MOST {
                    assert!(
                        port.put(&mut cx.at, &count, packet(0)).is_ok(),
                        "there is room"
                    )
                }
                let full = port.put(&mut cx.at, &count, packet(0));
                assert!(
                    matches!(full, Err(Refused::Full)),
                    "a promised place is free"
                );
                // It never comes.
                drop(first);
                S::drains(&mut cx.at.lend());
                let second = Port::promises(&port, &mut cx.at, from, 7).ok();
                let second = second.expect("it goes back");
                let its = (5, 6);
                let came = second.brings(&mut cx.at, its, NtStatus::STATUS_CANCELLED);
                assert!(came.is_ok(), "the port is open");
                S::drains(&mut cx.at.lend());
                let full = port.put(&mut cx.at, &count, packet(0));
                assert!(
                    matches!(full, Err(Refused::Full)),
                    "it counts twice or never"
                );
            }
            FILLS => {
                let puts = || port.put(&mut cx.at, &count, packet(0));
                let has_room = std::iter::repeat_with(puts).take_while(|put| put.is_ok());
                let most = usize::try_from(Port::<S>::MOST).expect("small");
                assert_eq!(has_room.take(most + 1).count(), most, "another limit");
                let full = port.put(&mut cx.at, &count, packet(0));
                assert!(matches!(full, Err(Refused::Full)), "it isn't full")
            }
            CLOSES => {
                let mut its = port.close(&mut cx.at);
                let mut stretches = 0;
                while its.goes_on(&mut cx.at) {
                    stretches += 1;
                    cx.breathe().expect("nobody kills it")
                }
                came(Some(stretches));
                let late = port.put(&mut cx.at, &count, packet(0));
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
        all.start(&[GOES, 0]);
        all.stop()
    })
}
/// A packet that has gone makes room for one.
#[test]
fn a_port_has_a_limit() {
    alone("port::tests::a_port_has_a_limit", || {
        let mut all = Processes::of::<OnePort>(1);
        assert_eq!(then(&mut all, FILLS, 0), []);
        assert_eq!(then(&mut all, WAITS, 1), [(1, Some(0))]);
        assert_eq!(then(&mut all, PUTS, 2), []);
        then(&mut all, CLOSES, 3);
        all.start(&[GOES, 0]);
        all.stop()
    })
}
/// Whoever has a promise always finds room for its packet, and nobody else gets that. If the packet never comes, the place goes back.
#[test]
fn a_promised_place_is_kept() {
    alone("port::tests::a_promised_place_is_kept", || {
        let mut all = Processes::of::<OnePort>(1);
        assert_eq!(then(&mut all, PROMISES, 0), []);
        assert_eq!(then(&mut all, WAITS, 1), [(1, Some(0))]);
        then(&mut all, CLOSES, 2);
        all.start(&[GOES, 0]);
        all.stop()
    })
}
/// Time only passes here when the test says so, so a slow machine changes nothing.
#[test]
fn a_wait_at_a_port_lasts_its_time() {
    alone("port::tests::a_wait_at_a_port_lasts_its_time", || {
        let late = || std::mem::take(&mut *LATE.lock().expect("nobody failed"));
        let all_of_it = Ticks(FakeCpu::HZ / 100);
        let the_last = Ticks(1);
        let mut all = Processes::of::<OnePort>(1);
        all.stop_the_clock();
        assert_eq!(then(&mut all, WAITS_A_WHILE, 1), [], "no packet is there");
        assert!(late().is_empty(), "it didn't wait");
        all.time_passes(Ticks(all_of_it.0 - the_last.0));
        all.alarms();
        assert!(late().is_empty(), "its time isn't over yet");
        all.time_passes(the_last);
        all.alarms();
        assert_eq!(late(), [1], "it waits too long");
        // A packet comes in time, and the clock says nothing afterwards.
        assert_eq!(then(&mut all, WAITS_A_WHILE, 2), [], "no packet is there");
        assert_eq!(then(&mut all, PUTS, 10), [(2, Some(10))]);
        all.time_passes(all_of_it);
        all.time_passes(all_of_it);
        all.alarms();
        assert!(late().is_empty(), "it had its packet");
        all.start(&[GOES, 0]);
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
            all.start(&[GOES, 0]);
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
        all.start(&[GOES, 0]);
        all.stop()
    })
}
