//! Which version of sockets a program gets, and what else it hears (`winsock_start.json`).
use crate::Word;
use carrick_nt_abi::{
    GuestVa, ProtocolRecord, SocketAddress4, SocketOptions, SocketsVersion, Win32Error,
};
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
/// Whether a program has called `WSAStartup` more often than `WSACleanup`, and it went well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "that says it")]
pub enum HasBegun {
    Yes,
    No,
}
impl HasBegun {
    /// `count` is how often the program has begun and not ended, on all of its threads.
    pub fn now(count: &impl Word) -> HasBegun {
        if count.now() == 0 {
            HasBegun::No
        } else {
            HasBegun::Yes
        }
    }
    /// `WSAStartup` went well.
    pub fn once_more(count: &impl Word) {
        let mut was = count.now();
        while let Err(its) = count.goes(was, was.saturating_add(1)) {
            was = its
        }
    }
    /// `WSACleanup`: "An application must call WSACleanup for each successful WSAStartup call." An error if nobody has begun.
    pub fn once_less(count: &impl Word) -> Result<(), Win32Error> {
        let mut was = count.now();
        loop {
            let left = was.checked_sub(1).ok_or(Win32Error::SOCKETS_NOT_BEGUN)?;
            let left = if wrong!(TheFirstEndIsTheLast) {
                0
            } else {
                left
            };
            match count.goes(was, left) {
                Ok(()) => return Ok(()),
                Err(its) => was = its,
            }
        }
    }
}
/// Whether a program gets the machine's name (`gethostname`, `GetHostNameW`), all of it and a zero, or why not. Then nothing is written (`node_names.json`, `node_spends-host.json`).
///
/// Bare: how many letters the name has, and for how many there is room, as the program says it.
pub fn gives_name(
    begun: HasBegun,
    letters: usize,
    to: GuestVa,
    room: i32,
) -> Result<(), Win32Error> {
    if begun == HasBegun::No && !wrong!(NobodyNeedsWsaStartup) {
        return Err(Win32Error::SOCKETS_NOT_BEGUN);
    }
    let room = usize::try_from(room).unwrap_or(0);
    let fits = letters < room || wrong!(AMachinesNameNeedsNoZero) && letters == room;
    if to.is_null() || !fits {
        return Err(Win32Error::SOCKETS_FAULT);
    }
    Ok(())
}
/// What a program hears that names a socket which isn't there (`node_names.json`).
pub fn why_no_socket(begun: HasBegun) -> Win32Error {
    match begun {
        HasBegun::No if !wrong!(NoSocketComesBeforeNoBeginning) => Win32Error::SOCKETS_NOT_BEGUN,
        HasBegun::Yes | HasBegun::No => Win32Error::NO_SOCKET,
    }
}
/// Whether a program can have a socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sockets {
    /// The kernel makes them, and some functions that a program calls next aren't there yet. So it hears that there are none, as if nobody knew the address family.
    NotYet,
    /// It gets one.
    AreThere,
}
impl Sockets {
    /// What our library says. libuv goes another way as it starts once it gets a socket.
    pub const NOW: Sockets = Sockets::NotYet;
}
/// What a program wants with `socket` and `WSASocketW`.
///
/// Bare: numbers that somebody else has given out, and a program may write any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "that says it")]
pub struct WantsSocket {
    pub family: i32,
    pub kind: i32,
    pub protocol: i32,
}
impl WantsSocket {
    /// A stream over IPv4: `AF_INET`, `SOCK_STREAM`, `IPPROTO_TCP`.
    pub const STREAM: WantsSocket = WantsSocket {
        family: 2,
        kind: 1,
        protocol: 6,
    };
    /// Whether it gets one, or why not. "If a value of 0 is specified, the caller does not wish to specify a protocol".
    ///
    /// The errors are those of `socket_options.json`. There are streams over IPv4 and nothing else. Of IPv6 that is a difference on purpose, and so it is of datagrams.
    pub fn opens(self, begun: HasBegun, sockets: Sockets) -> Result<(), Win32Error> {
        if begun == HasBegun::No && !wrong!(ASocketNeedsNoBeginning) {
            return Err(Win32Error::SOCKETS_NOT_BEGUN);
        }
        if sockets == Sockets::NotYet {
            return Err(Win32Error::SOCKETS_NO_FAMILY);
        }
        if self.family == 0 && self.protocol == 0 {
            return Err(Win32Error::SOCKETS_INVALID);
        }
        if self.family != Self::STREAM.family {
            return Err(Win32Error::SOCKETS_NO_FAMILY);
        }
        match (self.kind, self.protocol) {
            (0 | 1, 0 | 6) => Ok(()),
            (2, 0 | 17) if wrong!(EverySocketIsAStream) => Ok(()),
            (1, _) | (2, 1..=16 | 18..) => Err(Win32Error::SOCKETS_NO_PROTOCOL),
            _ => Err(Win32Error::SOCKETS_NO_KIND),
        }
    }
}
/// Whether `WSASocketW` takes these flags (`socket_options.json`). Windows knows more of them than we do.
///
/// Bare: bits of a program's.
pub fn takes_flags(flags: u32) -> Result<(), Win32Error> {
    // WSA_FLAG_OVERLAPPED and WSA_FLAG_NO_HANDLE_INHERIT.
    const OURS: u32 = 0x81;
    // The last one on Microsoft's page is WSA_FLAG_REGISTERED_IO.
    const KNOWN: u32 = 0x1ff;
    if flags & !OURS == 0 {
        Ok(())
    } else if flags & !KNOWN == 0 {
        Err(Win32Error::SOCKETS_UNWRITTEN)
    } else {
        Err(Win32Error::SOCKETS_INVALID)
    }
}
/// Whether a program that asks for these protocols hears of streams over IPv4. "If this parameter is set to NULL, information on all available protocols is returned" (`WSAEnumProtocolsW`).
///
/// Bare: numbers that somebody else has given out.
pub fn lists_streams(wanted: Option<impl Iterator<Item = i32>>, sockets: Sockets) -> bool {
    let names_it = wanted.is_none_or(|mut all| all.any(|its| its == WantsSocket::STREAM.protocol));
    sockets == Sockets::AreThere && (names_it || wrong!(EveryProtocolIsListed))
}
/// What `getsockopt` says of a stream over IPv4 for `SO_PROTOCOL_INFOW` (`socket_meets.json`), and so does `WSAEnumProtocolsW`, byte for byte (`socket_options.json`). Windows wasn't asked about its provider and its name. They are zeros.
pub fn protocol_record() -> ProtocolRecord {
    ProtocolRecord {
        services: [
            if wrong!(ASocketIsNoHandle) {
                0x66
            } else {
                0x2_0066
            },
            0,
            0,
            0,
        ],
        provider_flags: 8,
        provider: [0; 4],
        entry: 1004,
        chain_len: 1,
        chain: [0; 7],
        version: 2,
        family: SocketAddress4::FAMILY.into(),
        longest_address: 16,
        shortest_address: 16,
        kind: 1,
        protocol: 6,
        protocol_more: 0,
        byte_order: 0,
        security: 0,
        longest_message: 0,
        reserved: 0,
        name: [0; 256],
    }
}
/// An option of a socket by its level and its number, as a program says them.
///
/// Bare: as above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "that says it")]
pub struct OptionId {
    pub level: i32,
    pub number: i32,
}
impl OptionId {
    /// `SOL_SOCKET`.
    const SOCKETS: i32 = 0xffff;
    /// `SO_PROTOCOL_INFOW`, for which there is a [record](protocol_record).
    pub const PROTOCOL: OptionId = OptionId {
        level: Self::SOCKETS,
        number: 0x2005,
    };
    /// Which one somebody sets, or [why not](Self::why_not). No other one is written yet.
    pub fn is_set(self) -> Result<SocketOptions, Win32Error> {
        match (self.level, self.number) {
            (Self::SOCKETS, 4) => Ok(SocketOptions::TOGETHER),
            (Self::SOCKETS, -5) if !wrong!(NobodyWantsAPortAlone) => Ok(SocketOptions::ALONE),
            _ => Err(self.why_not()),
        }
    }
    /// What a program hears of an option that isn't there: one error for the option, and another one for its level (`socket_options.json`).
    pub fn why_not(self) -> Win32Error {
        // IPPROTO_IP, IPPROTO_TCP and IPPROTO_IPV6.
        match self.level {
            Self::SOCKETS | 0 | 6 | 41 => Win32Error::SOCKETS_NO_OPTION,
            _ => Win32Error::SOCKETS_INVALID,
        }
    }
}
/// The function of `ws2_32.dll` that has this number on Windows. A file can name one by its number alone, and ours have other numbers.
///
/// Each is from the recording (`library_numbers.json`, Windows Server 2025, build 26100). There, two names can lead to the same place, and then either is right. A number that
/// isn't here is one that nobody has asked about.
///
/// Bare: a number in somebody's file, and a function's name.
pub fn socket_function(number: u16) -> Option<&'static str> {
    let nth = NUMBERS.iter().position(|(its, _)| *its == number)?;
    let nth = if wrong!(ANumberIsItsNeighbour) {
        nth.saturating_sub(1)
    } else {
        nth
    };
    let its = NUMBERS.get(nth);
    its.map(|(_, name)| *name)
}
/// Bare: as above.
static NUMBERS: [(u16, &str); 160] = [
    (1, "accept"),
    (2, "bind"),
    (3, "closesocket"),
    (4, "connect"),
    (5, "getpeername"),
    (6, "getsockname"),
    (7, "getsockopt"),
    (8, "htonl"),
    (9, "htons"),
    (10, "ioctlsocket"),
    (11, "inet_addr"),
    (12, "inet_ntoa"),
    (13, "listen"),
    (14, "htonl"),
    (15, "htons"),
    (16, "recv"),
    (17, "recvfrom"),
    (18, "select"),
    (19, "send"),
    (20, "sendto"),
    (21, "setsockopt"),
    (22, "shutdown"),
    (23, "socket"),
    (24, "FreeAddrInfoEx"),
    (25, "FreeAddrInfoEx"),
    (26, "freeaddrinfo"),
    (27, "GetAddrInfoExA"),
    (28, "GetAddrInfoExCancel"),
    (29, "GetAddrInfoExOverlappedResult"),
    (30, "GetAddrInfoExW"),
    (31, "GetAddrInfoW"),
    (32, "GetHostNameW"),
    (33, "GetNameInfoW"),
    (34, "InetNtopW"),
    (35, "InetPtonW"),
    (36, "ProcessSocketNotifications"),
    (37, "SetAddrInfoExA"),
    (38, "SetAddrInfoExW"),
    (39, "WPUCompleteOverlappedRequest"),
    (41, "WSAAccept"),
    (42, "WSAAddressToStringA"),
    (43, "WSAAddressToStringW"),
    (44, "WSAAdvertiseProvider"),
    (45, "WSACloseEvent"),
    (46, "WSAConnect"),
    (47, "WSAConnectByList"),
    (48, "WSAConnectByNameA"),
    (49, "WSAConnectByNameW"),
    (50, "WSACreateEvent"),
    (51, "gethostbyaddr"),
    (52, "gethostbyname"),
    (53, "getprotobyname"),
    (54, "getprotobynumber"),
    (55, "getservbyname"),
    (56, "getservbyport"),
    (57, "gethostname"),
    (58, "WSADuplicateSocketA"),
    (59, "WSADuplicateSocketW"),
    (60, "WSAEnumNameSpaceProvidersA"),
    (61, "WSAEnumNameSpaceProvidersExA"),
    (62, "WSAEnumNameSpaceProvidersExW"),
    (63, "WSAEnumNameSpaceProvidersW"),
    (64, "WSAEnumNetworkEvents"),
    (65, "WSAEnumProtocolsA"),
    (66, "WSAEnumProtocolsW"),
    (67, "WSAEventSelect"),
    (68, "WSAGetOverlappedResult"),
    (69, "WSAGetQOSByName"),
    (70, "WSAGetServiceClassInfoA"),
    (71, "WSAGetServiceClassInfoW"),
    (72, "WSAGetServiceClassNameByClassIdA"),
    (73, "WSAGetServiceClassNameByClassIdW"),
    (74, "WSAHtonl"),
    (75, "WSAHtons"),
    (76, "WSAInstallServiceClassA"),
    (77, "WSAInstallServiceClassW"),
    (78, "WSAIoctl"),
    (79, "WSAJoinLeaf"),
    (80, "WSALookupServiceBeginA"),
    (81, "WSALookupServiceBeginW"),
    (82, "WSALookupServiceEnd"),
    (83, "WSALookupServiceNextA"),
    (84, "WSALookupServiceNextW"),
    (85, "WSANSPIoctl"),
    (86, "WSANtohl"),
    (87, "WSANtohs"),
    (88, "WSAPoll"),
    (89, "WSAProviderCompleteAsyncCall"),
    (90, "WSAProviderConfigChange"),
    (91, "WSARecv"),
    (92, "WSARecvDisconnect"),
    (93, "WSARecvFrom"),
    (94, "WSARemoveServiceClass"),
    (95, "WSAResetEvent"),
    (96, "WSASend"),
    (97, "WSASendDisconnect"),
    (98, "WSASendMsg"),
    (99, "WSASendTo"),
    (100, "WSASetEvent"),
    (101, "WSAAsyncSelect"),
    (102, "WSAAsyncGetHostByAddr"),
    (103, "WSAAsyncGetHostByName"),
    (104, "WSAAsyncGetProtoByNumber"),
    (105, "WSAAsyncGetProtoByName"),
    (106, "WSAAsyncGetServByPort"),
    (107, "WSAAsyncGetServByName"),
    (108, "WSACancelAsyncRequest"),
    (109, "WSASetBlockingHook"),
    (110, "WSAUnhookBlockingHook"),
    (111, "WSAGetLastError"),
    (112, "WSASetLastError"),
    (113, "WSACancelBlockingCall"),
    (114, "WSAIsBlocking"),
    (115, "WSAStartup"),
    (116, "WSACleanup"),
    (117, "WSASetServiceA"),
    (118, "WSASetServiceW"),
    (119, "WSASocketA"),
    (120, "WSASocketW"),
    (121, "WSAStringToAddressA"),
    (122, "WSAStringToAddressW"),
    (123, "WSAUnadvertiseProvider"),
    (124, "WSAWaitForMultipleEvents"),
    (126, "WSCDeinstallProvider"),
    (127, "WSCDeinstallProvider32"),
    (129, "WSCEnableNSProvider"),
    (130, "WSCEnableNSProvider32"),
    (131, "WSCEnumNameSpaceProviders32"),
    (132, "WSCEnumNameSpaceProvidersEx32"),
    (133, "WSCEnumProtocols"),
    (134, "WSCEnumProtocols32"),
    (136, "WSCGetApplicationCategory"),
    (138, "WSCGetProviderInfo"),
    (139, "WSCGetProviderInfo32"),
    (140, "WSCGetProviderPath"),
    (141, "WSCGetProviderPath32"),
    (142, "WSCInstallNameSpace"),
    (143, "WSCInstallNameSpace32"),
    (144, "WSCInstallNameSpaceEx"),
    (146, "WSCInstallNameSpaceEx32"),
    (147, "WSCInstallProvider"),
    (148, "WSCInstallProvider64_32"),
    (149, "WSCInstallProviderAndChains64_32"),
    (151, "__WSAFDIsSet"),
    (152, "WSCSetApplicationCategory"),
    (154, "WSCSetProviderInfo"),
    (155, "WSCSetProviderInfo32"),
    (156, "WSCUnInstallNameSpace"),
    (157, "WSCUnInstallNameSpace32"),
    (159, "WSCUpdateProvider"),
    (160, "WSCUpdateProvider32"),
    (162, "WSCWriteNameSpaceOrder"),
    (163, "WSCWriteNameSpaceOrder32"),
    (164, "WSCWriteProviderOrder"),
    (165, "WSCWriteProviderOrder32"),
    (191, "freeaddrinfo"),
    (192, "getaddrinfo"),
    (193, "getnameinfo"),
    (194, "inet_ntop"),
    (195, "inet_pton"),
];
