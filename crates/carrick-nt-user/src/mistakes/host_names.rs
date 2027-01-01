//! What can go wrong in `host_names`, and who notices.
carrick_wire::mistakes! {
    /// A program looks for a name before `WSAStartup`, and gets an answer.
    NamesNeedNoWsaStartup => ["carrick-nt-user a_wrong_wish_is_refused" says "before WSAStartup"];
    /// A wish for an address has an address in it, and nobody minds.
    AWishMayHaveAnything => ["carrick-nt-user a_wrong_wish_is_refused" says "a length"];
    /// A service that only datagrams have is found for a stream.
    AServiceGoesByAnything => ["carrick-nt-user a_service_has_a_port" says "tftp"];
    /// An address on a link is said without the link.
    AScopeIsNotSaid => ["carrick-nt-user an_address_has_a_name_if_it_is_ours" says "a link"];
    /// `127.1` is an address also if the program hasn't said that it is one.
    AShortNumberIsAnAddress => ["carrick-nt-user an_address_is_written_in_many_ways" says "without the flag"];
    /// `010` in an address is ten.
    NoNumberHasTheBase8 => ["carrick-nt-user an_address_is_written_in_many_ways" says "0177.0.0.1"];
    /// A program says that `localhost` is a number, and gets its addresses.
    ANameIsANumber => ["carrick-nt-user only_this_machine_has_a_name" says "is no number"];
    /// A program says that its address is shorter than one is, and it's read all the same.
    AShortAddressIsRead => ["carrick-nt-user an_address_is_as_long_as_its_family" says "in 15 bytes"];
    /// A program wants the name of an address that has none, and gets the number.
    ANumberIsAName => ["carrick-nt-user an_address_has_a_name_if_it_is_ours" says "a name of another one"];
    /// A name doesn't fit into its room, and is written past it.
    ANameIsCut => ["carrick-nt-user nobody_writes_past_the_room" says "behind the room"];
}
