//! The folder in which a program is. There are no files yet, so there is only this one.
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;

/// Where every program begins, and stays.
pub const FOLDER: &str = r"C:\";

/// `SetCurrentDirectoryW`: whether a program can go there (`pipes_and_words.json`).
///
/// "Naming Files, Paths, and Namespaces" has the letters that no name can have. A `:` is one of them too, but behind the letter of a drive.
///
/// Bare: a path in UTF-16, as a program has written it.
pub fn goes_to(path: &[u16]) -> Result<(), Win32Error> {
    let forbidden = |unit: &u16| {
        let letter = u8::try_from(*unit).unwrap_or(b'x');
        letter < b' ' || br#"<>|"?*"#.contains(&letter)
    };
    let cant_be = path.is_empty() || path.iter().any(forbidden);
    if cant_be && !wrong!(AnyNameIsAName) {
        return Err(Win32Error::INVALID_NAME);
    }
    let small = |unit: u16| u8::try_from(unit).map_or(0, |its| its.to_ascii_lowercase());
    let ours = FOLDER.bytes().map(|its| its.to_ascii_lowercase());
    let is_here = path.iter().copied().map(small).eq(ours);
    is_here.then_some(()).ok_or(Win32Error::FILE_NOT_FOUND)
}
