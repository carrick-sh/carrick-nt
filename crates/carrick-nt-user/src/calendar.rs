//! The day and the hour that a count of time means.
use carrick_nt_abi::SystemTime;
use carrick_wire::wrong;

/// `FileTimeToSystemTime`. `None` if the count has its uppermost bit: "This value must be less than 0x8000000000000000."
///
/// Bare: units of 100 ns since the first day of 1601, which was a Monday.
pub fn system_time(since: u64) -> Option<SystemTime> {
    if since.cast_signed() < 0 {
        return None;
    }
    let milliseconds = since / 10_000;
    let [days, of_the_day] = parts(milliseconds, 86_400_000);
    let [hour, rest] = parts(of_the_day, 3_600_000);
    let [minute, rest] = parts(rest, 60_000);
    let [second, millisecond] = parts(rest, 1000);
    // 400 years have the same days again and again. So do 100 of them, but for the last day of the 400, and so do 4 of those.
    let [cycles, days_left] = parts(days, 146_097);
    let [centuries, days_left] = parts_but_the_last(days_left, 36_524, 4);
    let [fours, days_left] = parts(days_left, 1461);
    let [ones, mut day] = parts_but_the_last(days_left, 365, 4);
    let year = cycles
        .saturating_mul(400)
        .saturating_add(centuries.saturating_mul(100))
        .saturating_add(fours.saturating_mul(4))
        .saturating_add(ones)
        .saturating_add(1601);
    let is_long =
        year % 4 == 0 && (year % 100 != 0 || wrong!(ACenturyHasALeapDay) || year % 400 == 0);
    let mut month = 1u64;
    for len in [
        31,
        if is_long { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
    ] {
        if day < len {
            break;
        }
        day = day.saturating_sub(len);
        month = month.saturating_add(1);
    }
    let [_, weekday] = parts(days.saturating_add(1), 7);
    let small = |its: u64| u16::try_from(its).unwrap_or(u16::MAX);
    Some(SystemTime {
        year: small(year),
        month: small(month),
        weekday: small(weekday),
        day: small(day.saturating_add(1)),
        hour: small(hour),
        minute: small(minute),
        second: small(second),
        millisecond: small(millisecond),
    })
}
/// `GetTickCount64`: how long the machine has run, in milliseconds.
///
/// Bare: a count of units of 100 ns, and one of milliseconds.
pub fn milliseconds(run: u64) -> u64 {
    if wrong!(AMillisecondHasTenUnits) {
        return run / 10;
    }
    run / 10_000
}
/// Bare: how often `one` goes into it, and the rest.
fn parts(of: u64, one: u64) -> [u64; 2] {
    let often = of.checked_div(one).unwrap_or(0);
    [often, of.saturating_sub(often.saturating_mul(one))]
}
/// The same with at most `most` parts, the last of which takes the day that is left over.
///
/// Bare: as above.
fn parts_but_the_last(of: u64, one: u64, most: u64) -> [u64; 2] {
    let [often, _] = parts(of, one);
    let often = often.min(most.saturating_sub(1));
    [often, of.saturating_sub(often.saturating_mul(one))]
}
