//! The zone in which a machine's clock is.
//!
//! Citations:
//! - Microsoft Learn: GetTimeZoneInformation function, TIME_ZONE_INFORMATION structure

/// `TIME_ZONE_INFORMATION`.
///
/// Bare: minutes, names in UTF-16 with zeros behind them, and eight numbers for the moment at which summer ends or begins.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TimeZone {
    pub bias: i32,
    pub name: [u16; 32],
    pub ends: [u16; 8],
    pub usual: i32,
    pub name_in_summer: [u16; 32],
    pub begins: [u16; 8],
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
            ends: [0; 8],
            usual: 0,
            name_in_summer: name,
            begins: [0; 8],
            in_summer: 0,
        }
    };
}
const _: () = {
    use carrick_wire::laid_out;
    use core::mem::offset_of;
    laid_out(size_of::<TimeZone>() == 172 && offset_of!(TimeZone, bias) == 0);
    laid_out(offset_of!(TimeZone, name) == 4 && offset_of!(TimeZone, ends) == 68);
    laid_out(offset_of!(TimeZone, usual) == 84 && offset_of!(TimeZone, name_in_summer) == 88);
    laid_out(offset_of!(TimeZone, begins) == 152 && offset_of!(TimeZone, in_summer) == 168);
};
