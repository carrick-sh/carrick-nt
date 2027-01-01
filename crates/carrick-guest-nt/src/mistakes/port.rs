//! What can go wrong in `port`, and who notices.
carrick_wire::mistakes! {
    /// A port gives out the packet that came last.
    TheNewestPacketComesFirst => ["carrick-nt packets_come_out_in_order" says "the first of three"];
    /// There are several packets and room for all, and only one comes.
    OnlyOneComesOut => ["carrick-nt packets_come_out_in_order" says "how many came at once"];
    /// A thread takes a packet, and only then hears that there's no place for it.
    APacketIsTakenForNowhere => ["carrick-nt no_packet_is_lost_for_a_bad_address" says "the packet has gone"];
    /// Whoever finds no packet never waits for one.
    NobodyWaits => ["carrick-guest-nt port::tests::a_wait_at_a_port_lasts_its_time" says "it didn't wait"];
    /// A program says how long it wants to wait for a packet, and the call only looks.
    ACallLosesItsTime => ["carrick-nt a_time_limit_ends_a_wait_at_a_port" says "it didn't wait"];
    /// A port is closed while a thread waits there, and nobody tells it.
    AClosedPortTellsNobody => ["carrick-guest-nt port::tests::whoever_waits_is_let_go" says "nobody told them that the port is closed"];
    /// A port takes packets as long as there is memory.
    APortHasNoLimit => ["carrick-guest-nt port::tests::a_port_has_a_limit" says "another limit"];
    /// A packet goes, and its place in the port doesn't come back.
    APacketsPlaceIsLost => ["carrick-guest-nt port::tests::a_port_has_a_limit" says "is_ok"];
    /// A thousand threads wait at a port, and whoever closes it lets all of them go before anybody else gets a turn.
    AllHearOfItAtOnce => ["carrick-guest-nt port::tests::many_may_wait_at_a_port_that_is_closed" says "all of them, and in stretches"];
    /// The same for an I/O completion port.
    APortCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many ports fit"];
    /// A port takes a packet, and its container's count of packets stays as it was.
    APromisedPlaceStays => ["carrick-guest-nt port::tests::a_promised_place_is_kept" says "it goes back"];
    APacketCountsForNobody => ["carrick-nt the_packets_of_all_ports_have_a_limit" says "so many packets fit"];
    /// A side of a pipe has a port, and another one takes its place.
    ASecondPortTakesOver => ["carrick-nt what_an_operation_refuses" says "what the calls say"];
}
