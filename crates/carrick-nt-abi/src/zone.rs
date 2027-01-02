//! The zone in which a machine's clock is.
//!
//! Citations:
//! - Microsoft Learn: GetTimeZoneInformation function, TIME_ZONE_INFORMATION structure, DYNAMIC_TIME_ZONE_INFORMATION structure, SYSTEMTIME structure

/// `TIME_ZONE_INFORMATION`.
///
/// Bare: minutes, names in UTF-16 with zeros behind them. Summer ends and begins at a date, or each year on a day of the week: then the year is 0, and the day says which one of them in its month.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TimeZone {
    pub bias: i32,
    pub name: [u16; 32],
    pub ends: SystemTime,
    pub usual: i32,
    pub name_in_summer: [u16; 32],
    pub begins: SystemTime,
    pub in_summer: i32,
}
impl TimeZone {
    /// It has no summer.
    pub const UTC: TimeZone = {
        let mut name = [0; 32];
        [name[0], name[1], name[2]] = [b'U' as u16, b'T' as u16, b'C' as u16];
        TimeZone {
            bias: 0,
            name,
            ends: SystemTime::NEVER,
            usual: 0,
            name_in_summer: name,
            begins: SystemTime::NEVER,
            in_summer: 0,
        }
    };
}
/// `DYNAMIC_TIME_ZONE_INFORMATION`.
///
/// Bare: a name in UTF-16 with zeros behind it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NamedTimeZone {
    pub its: TimeZone,
    /// What Windows' registry calls it, in every language.
    pub key: [u16; 128],
    /// "DynamicDaylightTimeDisabled": not 0 if the user wants no summer.
    pub no_summer: u32,
}
impl NamedTimeZone {
    pub const UTC: NamedTimeZone = {
        let mut key = [0; 128];
        [key[0], key[1], key[2]] = [b'U' as u16, b'T' as u16, b'C' as u16];
        NamedTimeZone {
            its: TimeZone::UTC,
            key,
            no_summer: 0,
        }
    };
}
/// `SYSTEMTIME`.
///
/// Bare: numbers for people. The first month is 1, and the week begins with Sunday, which is 0.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemTime {
    pub year: u16,
    pub month: u16,
    pub weekday: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub millisecond: u16,
}
impl SystemTime {
    /// No month has this number. Where summer begins or ends so, there is none.
    pub const NEVER: SystemTime = SystemTime {
        year: 0,
        month: 0,
        weekday: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        millisecond: 0,
    };
}
const _: () = {
    use carrick_wire::laid_out;
    use core::mem::offset_of;
    laid_out(size_of::<NamedTimeZone>() == 432 && offset_of!(NamedTimeZone, key) == 172);
    laid_out(offset_of!(NamedTimeZone, no_summer) == 428);
    laid_out(size_of::<TimeZone>() == 172 && offset_of!(TimeZone, bias) == 0);
    laid_out(offset_of!(TimeZone, name) == 4 && offset_of!(TimeZone, ends) == 68);
    laid_out(offset_of!(TimeZone, usual) == 84 && offset_of!(TimeZone, name_in_summer) == 88);
    laid_out(offset_of!(TimeZone, begins) == 152 && offset_of!(TimeZone, in_summer) == 168);
};
