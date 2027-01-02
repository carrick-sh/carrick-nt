//! What can go wrong in `memory`, and who notices.
carrick_wire::mistakes! {
    /// `VirtualFree` takes the pages, and the region stays in the process's list.
    ARegionStays => ["carrick-nt a_region_comes_and_goes" says "a region has addresses that nobody has mapped"];
    /// Our `ntdll` gives back a library's memory, and hears yes, and the memory stays.
    ALateLibraryStays => ["carrick-nt a_library_that_goes_takes_all_with_it" says "rounds that are left"];
    /// Whoever can say where an image begins can take it away, also the program's own.
    AnyImageCanGo => ["carrick-nt only_a_late_library_goes" says "an image that was there from the start"];
    /// A program that another one has started lies where a late library would, so a wrong call takes it away under its own feet.
    TheProgramsOwnImageCanGo => ["carrick-nt only_a_late_library_goes" says "s.exe p.exe: an image that was there from the start"];
    /// A library says that it is longer than the machine's memory, and nearly all of it is empty. The program that needs it doesn't start, if another one starts it.
    AFileIsRefusedForItsLength => ["carrick-nt a_file_that_is_too_long_isnt_read" says "s.exe p.exe: what went wrong"];
    /// `VirtualQuery` says of a late library that it's the program's own memory.
    ALateLibraryIsOwnMemory => ["carrick-nt a_late_library_is_an_image" says "whose memory it is"];
    /// A region's pages are there, and the process's list doesn't have it.
    ARegionIsForgotten => ["carrick-nt a_region_comes_and_goes" says "a mapping isn't in one region"];
    /// Two regions side by side have the same mark, and the core makes one mapping of them.
    NeighboursLookAlike => ["carrick-guest-nt memory::tests::a_region_goes_without_memory" says "to give memory back needs memory"];
    /// A call that begins in one region goes on in the next.
    ACallReachesTheNextRegion => ["carrick-nt two_regions_side_by_side" says "a call goes over the border"];
    /// Any page of a region is good enough to give all of it back.
    ARegionGoesFromItsMiddle => ["carrick-nt a_region_comes_and_goes" says "a region goes from its middle"];
    /// A program commits more than the whole machine has, and hears that it's there.
    WhatNeverFitsIsCommitted => ["carrick-nt memory::nobody_commits_more_than_there_is_as_on_windows" says "it isn't as on Windows"];
    /// A program commits pages that are there already, and they count once more.
    WhatIsThereIsNewAgain => ["carrick-guest-nt memory::tests::only_new_pages_can_be_too_many" says "new ones count"];
    /// To commit a page again gives a new one.
    ACommitTakesTheBytes => ["carrick-nt a_page_keeps_its_bytes" says "a byte that the program has written"];
    /// The pages before one that isn't there have the new protection already, and the call has failed.
    AGapIsNoticedLate => ["carrick-nt a_new_protection_is_for_all_or_none" says "a page has changed, and the call has failed"];
    /// A guard page can be used at once.
    AGuardIsAPage => ["carrick-nt a_guard_page_alarms_once" says "nobody hears of the first touch"];
    /// A guard page alarms at each touch.
    AGuardStays => ["carrick-nt a_guard_page_alarms_once" says "the second touch"];
    /// 0 bytes from the middle of a page have that page.
    NothingHasAPage => ["carrick-nt a_region_comes_and_goes" says "a region of no bytes"];
    /// An instruction has failed at a page that another thread has given back meanwhile, and nobody looks again.
    ALateFaultIsATouch => ["carrick-guest-nt memory::tests::a_page_may_have_changed_meanwhile" says "the program hears of a page that it may touch"];
    /// `VirtualAlloc` lets every flag through.
    AnyFlagWillDo => ["carrick-nt a_flag_that_means_nothing" says "a flag that isn't let through"];
    /// A program opens the page of a function that nobody has, and reads a 0 there.
    NobodysPagesCanBeOpened => ["carrick-nt nobody_opens_the_page_of_a_missing_function" says "it got an answer"];
    /// A page of the program's file can be committed like others.
    AFilesPageIsOrdinary => ["carrick-nt memory::memory_has_the_rules_of_windows" says "memory_pages.exe isn't as on Windows"];
    /// `VirtualProtect` says no because its answer has no place any more, and the pages have changed.
    AnAnswerHasToArrive => ["carrick-nt a_protection_may_take_its_own_answer_away" says "it has worked all the same"];
    /// Addresses where nothing is, between two parts of a buffer, count as room.
    AGapHasRoom => ["carrick-nt a_buffer_with_a_hole" says "over a hole between two regions"];
    /// A program forgets half a page, and hears that it worked.
    HalfAPageIsForgotten => ["carrick-nt answers::a_program_has_what_node_asks" says "it isn't as on Windows"];
    /// A program gives the page with the time away, and reads it later.
    TheClockGoes => ["carrick-nt nobody_changes_the_page_with_the_time" says "it goes"];
    /// The same for a region of a program's memory.
    ARegionCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many handles fit"];
}
