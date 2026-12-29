//! What the names of objects mean. All of it but the sessions and the limit is in `rust_names.json`.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::ObjectName;

#[test]
fn a_name_says_where_it_is_known() {
    let of = |name: &str| {
        let units: Vec<_> = name.encode_utf16().collect();
        ObjectName::of(&units).map(|its| (String::from_utf16_lossy(its.units), its.is_global))
    };
    let known = |name: &str, is_global| Ok((name.to_owned(), is_global));
    assert_eq!(of("Local\\a name"), known("a name", false));
    assert_eq!(of("a name"), known("a name", false), "the same one");
    assert_eq!(
        of("Global\\a name"),
        known("a name", true),
        "for all sessions"
    );
    assert_eq!(of(""), known("", false), "no name");
    for name in ["LOCAL\\a name", "Local\\a\\name", "Global\\\\", "\\", "a\\"] {
        let refused = Err(Win32Error::PATH_NOT_FOUND);
        assert_eq!(of(name), refused, "{name}: a backslash too many");
    }
    assert_eq!(of("Local\\"), Err(Win32Error::INVALID_NAME));
}
