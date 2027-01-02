//! What time it is in another zone (`zones_and_sids.json`).
//!
//! **Summer is a stretch on UTC,** from the moment at which it begins to the one at which it ends. Each of the two is said as the clocks there show it right before. So the hour that is missing
//! in spring is never anybody's answer, and the one that comes twice in autumn is the answer for both.
use crate::calendar::{days_of, file_time, system_time};
use carrick_nt_abi::{SystemTime, TimeZone};
use carrick_wire::wrong;
use core::ops::Range;

/// `SystemTimeToTzSpecificLocalTime`. `None` if there is no such time, or if the zone says something of its summer that can't be.
pub fn time_there(zone: &TimeZone, when: &SystemTime) -> Option<SystemTime> {
    let now = file_time(when)?;
    let mut minutes = zone.bias;
    if let Some([begins, ends]) = summer(zone, now)? {
        let is_summer = if begins <= ends {
            (begins..ends).contains(&now)
        } else {
            // South of the equator a year begins and ends with it.
            !(ends..begins).contains(&now) && !wrong!(NobodyHasSummerAtNewYear)
        };
        minutes = minutes.wrapping_add(if is_summer {
            zone.in_summer
        } else {
            zone.usual
        })
    }
    system_time(without(now, minutes)?)
}
/// When it begins and when it ends, in the year that it is there. `Some(None)` if there is none: then the zone's two other numbers don't count.
///
/// Bare: units of 100 ns since the first day of 1601, on UTC.
fn summer(zone: &TimeZone, now: u64) -> Option<Option<[u64; 2]>> {
    if [zone.begins.month, zone.ends.month].contains(&0) {
        return Some(None);
    }
    let year = system_time(without(now, zone.bias)?)?.year;
    // Before it begins the clocks go as usual, and before it ends as in summer.
    let before = [zone.usual, zone.in_summer];
    let [begins, ends] =
        [(zone.begins, before[0]), (zone.ends, before[1])].map(|(edge, minutes)| {
            let minutes = if wrong!(AnEdgeIsOnUtc) {
                0
            } else {
                zone.bias.wrapping_add(minutes)
            };
            without(moment(&edge, year)?, minutes.wrapping_neg())
        });
    Some(Some([begins?, ends?]))
}
/// An edge with a year is a date. Without one it's a day of the week, and which one of them in the month: the fifth is the last one. Windows takes 7 for a day too, and it's a Sunday here.
///
/// Bare: a year, and units of 100 ns on the clocks there.
fn moment(edge: &SystemTime, year: u16) -> Option<u64> {
    const WHICH: Range<u16> = 1..6;
    if edge.year != 0 {
        return file_time(edge);
    }
    if !WHICH.contains(&edge.day) {
        return None;
    }
    let first = SystemTime {
        year,
        day: 1,
        ..*edge
    };
    let weekday = u64::from(system_time(file_time(&first)?)?.weekday);
    let to_it = u64::from(edge.weekday)
        .saturating_add(7)
        .saturating_sub(weekday);
    let weeks = u64::from(edge.day).saturating_sub(1).saturating_mul(7);
    let mut day = to_it
        .checked_rem(7)?
        .saturating_add(weeks)
        .saturating_add(1);
    if day > days_of(year, edge.month)? && !wrong!(EachMonthHasFiveOfEach) {
        day = day.saturating_sub(7)
    }
    let day = u16::try_from(day).ok()?;
    file_time(&SystemTime { day, ..first })
}
/// So many minutes earlier. They are counted as seconds in 32 bits, as on Windows, where the smallest number there is changes nothing.
///
/// Bare: units of 100 ns, and minutes.
fn without(time: u64, minutes: i32) -> Option<u64> {
    let seconds = i64::from(minutes.wrapping_mul(60));
    time.checked_add_signed(seconds.saturating_mul(-10_000_000))
}
