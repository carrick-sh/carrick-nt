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
    let mut month = 1u64;
    for len in months(year) {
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
/// How many days each month of this year has.
///
/// Bare: the year itself, and counts of days.
fn months(year: u64) -> [u64; 12] {
    let every = |years| year.is_multiple_of(years);
    let is_long = every(4) && (!every(100) || wrong!(ACenturyHasALeapDay) || every(400));
    let second = if is_long { 29 } else { 28 };
    [31, second, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
}
/// How many days this month has. `None` if there is no such month.
///
/// Bare: a year and a month for people, and a count of days.
pub(crate) fn days_of(year: u16, month: u16) -> Option<u64> {
    let nth = usize::from(month).checked_sub(1)?;
    months(year.into()).get(nth).copied()
}
/// `SystemTimeToFileTime`: the other way round. `None` if there is no such day or no such hour. Nobody looks at the day of the week.
///
/// The last year is 30827: so Microsoft's page says of `SYSTEMTIME`, and no day behind it has a count (`node_registry.json`).
///
/// Bare: units of 100 ns since the first day of 1601.
pub fn file_time(when: &SystemTime) -> Option<u64> {
    let year = u64::from(when.year);
    let [month, day] = [when.month, when.day].map(|its| u64::from(its).checked_sub(1));
    let (month, day) = (usize::try_from(month?).ok()?, day?);
    let len = *months(year).get(month)?;
    let is_there = (1601..=30827).contains(&year) || wrong!(EveryYearHasACount);
    if !is_there || (day >= len && !wrong!(AMonthHasAnyDay)) {
        return None;
    }
    let mut whole = 0u64;
    for (its, most) in [
        (when.hour, 24),
        (when.minute, 60),
        (when.second, 60),
        (when.millisecond, 1000),
    ] {
        if its >= most && !wrong!(AnHourHasAnyMinute) {
            return None;
        }
        whole = whole.saturating_mul(most.into()).saturating_add(its.into())
    }
    let years = year.saturating_sub(1601);
    let [fours, centuries, cycles] = [4, 100, 400].map(|every| parts(years, every)[0]);
    let before = months(year).into_iter().take(month);
    let days = years
        .saturating_mul(365)
        .saturating_add(fours)
        .saturating_sub(centuries)
        .saturating_add(cycles)
        .saturating_add(before.fold(day, u64::saturating_add));
    let milliseconds = days.saturating_mul(86_400_000).saturating_add(whole);
    Some(milliseconds.saturating_mul(10_000))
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
