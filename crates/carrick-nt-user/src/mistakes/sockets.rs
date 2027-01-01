//! What can go wrong in `sockets`, and who notices.
carrick_wire::mistakes! {
    /// A program knows only version 1.1 of sockets, and is told to use 2.2.
    AnyVersionIsTheHighest => ["carrick-nt-user a_program_gets_a_version_that_it_knows" says "version 1.1"];
    /// A program that knows only version 1.1 hears that it may open no socket.
    AnOldProgramHasNoSockets => ["carrick-nt-user a_program_gets_a_version_that_it_knows" says "may open none"];
    /// A file names a function of `ws2_32.dll` by its number, and gets the one before it in our list.
    ANumberIsItsNeighbour => ["carrick-nt-user a_number_is_what_windows_says" says "another function"];
    /// A program asks for the machine's name before `WSAStartup`, and gets it.
    NobodyNeedsWsaStartup => ["carrick-nt-user a_machines_name_goes_out_whole" says "before WSAStartup"];
    /// A program has begun twice and ended once, and nobody finds a name for it any more.
    TheFirstEndIsTheLast => ["carrick-nt-user whoever_begins_twice_ends_twice" says "ended once"];
    /// A program makes a socket before `WSAStartup`, and hears only that there are none.
    ASocketNeedsNoBeginning => ["carrick-nt-user which_sockets_there_are" says "before WSAStartup"];
    /// A program wants datagrams and gets a stream.
    EverySocketIsAStream => ["carrick-nt-user which_sockets_there_are" says "datagrams"];
    /// A program asks for a protocol that nobody has, and hears of one.
    EveryProtocolIsListed => ["carrick-nt-user which_protocols_there_are" says "none that is there"];
    /// libuv and Go hear that a socket is no handle, and take another way to their packets.
    ASocketIsNoHandle => ["carrick-nt-user the_protocols_record_is_as_on_windows" says "services"];
    /// A server wants its port alone, and hears that nobody knows such an option.
    NobodyWantsAPortAlone => ["carrick-nt-user which_options_a_socket_has" says "SO_EXCLUSIVEADDRUSE"];
    /// A program names a socket before `WSAStartup`, and hears only that there is none.
    NoSocketComesBeforeNoBeginning => ["carrick-nt-user whoever_has_no_socket_hears_why" says "before WSAStartup"];
    /// There is room for the machine's name and not for its zero, and it goes out all the same.
    AMachinesNameNeedsNoZero => ["carrick-nt-user a_machines_name_goes_out_whole" says "no room for the zero"];
}
