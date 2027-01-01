//! What can go wrong in `watches`, and who notices.
carrick_wire::mistakes! {
    /// Two threads sleep on two bytes of one word, and a wake for one byte ends both sleeps.
    TheNextByteIsTheSame => ["carrick-nt threads::threads_sleep_on_an_address_as_on_windows" says "address_waits.exe isn't as on Windows"];
    /// `WakeByAddressSingle` wakes all.
    OneWakeIsForAll => ["carrick-nt threads::threads_sleep_on_an_address_as_on_windows" says "address_waits.exe isn't as on Windows"];
    /// Two programs have something at the same address, and a wake in one of them ends a sleep in the other.
    AnAddressIsEverybodys => ["carrick-guest-nt watches::tests::a_wake_stays_in_its_program" says "somebody else has woken it"];
    /// A thread sleeps on an address and is asked for its registers. The wake comes just then, and the thread sleeps for good.
    AWakePassesAThreadThatIsAsked => ["carrick-guest-nt watches::tests::who_is_asked_misses_no_wake" says "its wake is lost"];
    /// A thread is suspended while it sleeps on an address, and somebody wakes it. It runs on, and nobody has let it go.
    ASleeperIsNeverStopped => ["carrick-nt threads::a_suspended_sleeper_keeps_its_place" says "address_rules.exe isn't as on Windows"];
    /// Nobody has touched a page yet, and whoever watches a value there hears that it can't be read.
    APageThatIsntThereIsAFault => ["carrick-nt a_value_may_lie_anywhere" says "a page that nobody has touched"];
}
