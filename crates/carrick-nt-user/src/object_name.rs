//! What the name of a mutex means. `kernel32` asks before the kernel hears of it.
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;

/// A name without its beginning, which says where it's known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectName<'a> {
    /// Bare: UTF-16, as the program has written it. The kernel only compares it.
    pub units: &'a [u16],
    /// All sessions know it. A name without a beginning is one of the program's own session, as one with `Local\\`.
    pub is_global: bool,
}
impl ObjectName<'_> {
    /// "The name is limited to MAX_PATH characters." We count its beginning and its zero too.
    ///
    /// Bare: a count of units.
    pub const ROOM: usize = 260;
    /// Nothing is called so.
    pub const NONE: ObjectName<'static> = ObjectName {
        units: &[],
        is_global: false,
    };
    /// Without any letters it's no name at all. The beginning has to be written just so, and nobody finds a name with another backslash
    /// (`rust_names.json`).
    ///
    /// Bare: UTF-16 without a zero.
    pub fn of(all: &[u16]) -> Result<ObjectName<'_>, Win32Error> {
        const BACKSLASH: u16 = b'\\' as u16;
        let behind = |beginning: &str| {
            let units = beginning.encode_utf16();
            let len = units.clone().count();
            let is_so = all.iter().copied().take(len).eq(units);
            is_so.then(|| all.get(len..)).flatten()
        };
        let (units, is_global) = match (behind("Local\\"), behind("Global\\")) {
            (Some(rest), _) => (rest, false),
            (None, Some(rest)) => (rest, true),
            (None, None) => (all, false),
        };
        if units.contains(&BACKSLASH) && !wrong!(ABackslashIsALetter) {
            return Err(Win32Error::PATH_NOT_FOUND);
        }
        if units.is_empty() && !all.is_empty() {
            return Err(Win32Error::INVALID_NAME);
        }
        Ok(ObjectName {
            units,
            is_global: is_global && !wrong!(ANameIsOnlyLocal),
        })
    }
}
