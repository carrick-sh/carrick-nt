//! Which version of sockets a program gets, and what else it hears (`winsock_start.json`).
use carrick_nt_abi::SocketsVersion;
use carrick_wire::wrong;

const ALL: [SocketsVersion; 5] = [
    SocketsVersion { major: 1, minor: 0 },
    SocketsVersion { major: 1, minor: 1 },
    SocketsVersion { major: 2, minor: 0 },
    SocketsVersion { major: 2, minor: 1 },
    SocketsVersion::V2_2,
];
/// "WSAStartup function": the program says the highest one that it knows, and gets the highest one that both know. `None` if there is none.
pub fn speaks(wanted: SocketsVersion) -> Option<SocketsVersion> {
    if wrong!(AnyVersionIsTheHighest) {
        return Some(SocketsVersion::V2_2);
    }
    ALL.into_iter().rfind(|its| *its <= wanted)
}
/// How many sockets a program may open, and the longest datagram. "This member should be ignored for Windows Sockets version 2 and later": there both are 0.
///
/// Bare: a count, and a count of bytes.
pub fn limits(its: SocketsVersion) -> [u16; 2] {
    if its.major == 1 && !wrong!(AnOldProgramHasNoSockets) {
        [32_767, 65_467]
    } else {
        [0, 0]
    }
}
