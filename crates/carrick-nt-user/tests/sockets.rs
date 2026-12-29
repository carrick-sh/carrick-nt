//! `winsock_start.json`, and the table on Microsoft's page "WSAStartup function".
use carrick_nt_abi::SocketsVersion;
use carrick_nt_user::{limits, speaks};

#[test]
fn a_program_gets_a_version_that_it_knows() {
    for (wanted, gets) in [
        ((2, 2), Some((2, 2))),
        ((1, 1), Some((1, 1))),
        ((1, 0), Some((1, 0))),
        ((2, 0), Some((2, 0))),
        // Between two of them it gets the lower one.
        ((1, 2), Some((1, 1))),
        ((2, 1), Some((2, 1))),
        ((2, 3), Some((2, 2))),
        ((3, 0), Some((2, 2))),
        ((255, 255), Some((2, 2))),
        ((0, 0), None),
        ((0, 1), None),
    ] {
        let its = |(major, minor)| SocketsVersion { major, minor };
        let (major, minor) = wanted;
        assert_eq!(
            speaks(its(wanted)),
            gets.map(its),
            "version {major}.{minor}"
        );
    }
    let old = SocketsVersion { major: 1, minor: 1 };
    assert_eq!(
        limits(old),
        [32_767, 65_467],
        "an old program may open none"
    );
    assert_eq!(limits(SocketsVersion::V2_2), [0, 0]);
}
