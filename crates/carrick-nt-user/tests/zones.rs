//! What time it is in another zone, next to what Windows says (`zones_and_sids.json`).
use carrick_nt_abi::{SystemTime, TimeZone};
use carrick_nt_user::time_there;

const RECORDED: &str = include_str!("../../../tests/oracle/receipts/zones_and_sids.json");

/// A month, a day of the week, which of them in the month, and an hour.
fn edge(month: u16, weekday: u16, day: u16, hour: u16) -> SystemTime {
    SystemTime {
        month,
        weekday,
        day,
        hour,
        ..SystemTime::NEVER
    }
}
/// Minutes: always, out of summer, and in it.
fn zone([bias, usual, in_summer]: [i32; 3], begins: SystemTime, ends: SystemTime) -> TimeZone {
    TimeZone {
        bias,
        usual,
        in_summer,
        begins,
        ends,
        ..TimeZone::UTC
    }
}
/// The zone of each part, as the program that Windows ran has it.
fn of(part: &str) -> TimeZone {
    const NEVER: SystemTime = SystemTime::NEVER;
    const AN_HOUR: [i32; 3] = [0, 0, -60];
    let in_march = edge(3, 0, 5, 2);
    let in_october = edge(10, 0, 5, 3);
    let on = |month, day| SystemTime {
        year: 2026,
        ..edge(month, 0, day, 2)
    };
    let wrong = |begins| zone(AN_HOUR, begins, in_october);
    let east = zone([-330, 0, 0], NEVER, NEVER);
    let west = zone([300, 0, -60], edge(3, 0, 2, 2), edge(11, 0, 1, 2));
    if let Some(minutes) = part.strip_suffix(" minutes to add") {
        return zone([minutes.parse().expect("a number"), 0, 0], NEVER, NEVER);
    }
    match part {
        "five and a half hours ahead, no summer" => east,
        "times that can't be, five and a half hours ahead" => east,
        "no summer, and the other two numbers say 10 and 20" => zone([60, 10, 20], NEVER, NEVER),
        "an hour ahead, summer from the last Sunday in March at 2 to the last one in October at 3" => {
            zone([-60, 0, -60], in_march, in_october)
        }
        "five hours behind, summer from the second Sunday in March at 2 to the first one in November at 2" => {
            west
        }
        "before the first day there is" => west,
        "ten hours ahead, summer from the first Sunday in October at 2 to the first one in April at 3" => {
            zone([-600, 0, -60], edge(10, 0, 1, 2), edge(4, 0, 1, 3))
        }
        "summer from the last Friday in March at 23:59:59.999, to the third Thursday in October at 0" =>
        {
            let begins = SystemTime {
                minute: 59,
                second: 59,
                millisecond: 999,
                ..edge(3, 5, 5, 23)
            };
            zone(AN_HOUR, begins, edge(10, 4, 3, 0))
        }
        "summer on two dates of 2026" => zone(AN_HOUR, on(3, 10), on(10, 10)),
        "summer begins, and never ends" => zone(AN_HOUR, in_march, NEVER),
        "summer ends, and never begins" => zone(AN_HOUR, NEVER, in_october),
        "summer begins at month 13" => wrong(edge(13, 0, 1, 2)),
        "summer begins at the sixth Sunday" => wrong(edge(3, 0, 6, 2)),
        "summer begins at no Sunday" => wrong(edge(3, 0, 0, 2)),
        "summer begins at weekday 7" => wrong(edge(3, 7, 1, 2)),
        "summer begins at hour 24" => wrong(edge(3, 0, 1, 24)),
        other => panic!("nobody knows the zone of `{other}`"),
    }
}
/// `2026-1-15 12:34:56.789 weekday 4`.
fn time(text: &str) -> SystemTime {
    let all = text.split(|letter: char| !letter.is_ascii_digit());
    let all = all.filter_map(|its| its.parse().ok()).collect::<Vec<u16>>();
    let [year, month, day, hour, minute, second, millisecond, weekday] = all[..] else {
        panic!("no time: {text}")
    };
    SystemTime {
        year,
        month,
        weekday,
        day,
        hour,
        minute,
        second,
        millisecond,
    }
}
fn numbers(its: SystemTime) -> [u16; 8] {
    let day = [its.year, its.month, its.day, its.weekday];
    let clock = [its.hour, its.minute, its.second, its.millisecond];
    [day, clock].concat().try_into().expect("eight of them")
}
#[test]
fn it_is_as_late_elsewhere_as_on_windows() {
    let text = RECORDED.split(r#""stdout_raw": ""#).nth(1);
    let text = text.and_then(|its| its.split(r"one record for both").next());
    let (mut part, mut asked) = ("", 0);
    for line in text.expect("what Windows said").split(r"\r\n") {
        let Some(line) = line.strip_prefix("  ") else {
            part = line.strip_suffix(':').unwrap_or(line);
            continue;
        };
        let (when, answer) = line.split_once(": ").expect("a question and its answer");
        let (said, theirs) = answer.split_once(": ").expect("an answer and a time");
        let ours = time_there(&of(part), &time(when)).map(numbers);
        let theirs = said.starts_with("1 ").then(|| numbers(time(theirs)));
        assert_eq!(ours, theirs, "{part}: {when}");
        asked += 1
    }
    assert_eq!(asked, 80, "all lines about times")
}
