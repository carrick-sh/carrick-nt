//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// The thread pointer stays where it was, so a program finds no block of its thread.
    GsIsForgotten => ["carrick-nt a_program_finds_its_thread_and_how_it_computes" says "GS isn't at the thread's block"];
    /// Switching between programs keeps the previous program's GS base instead of restoring this one's.
    SwitchKeepsLastGs => ["carrick-nt each_keeps_its_thread_pointer" says "had ended by itself"];
    /// A program computes with 64 bits of significand, as one of Linux does.
    TheProgramStartsLikeLinux => ["carrick-nt a_program_finds_its_thread_and_how_it_computes" says "the x87 control word"];
    /// A call that nobody has written looks as if it had worked.
    UnknownCallsPass => ["carrick-nt an_unknown_call_is_refused_and_counted" says "it looks as if it had worked"];
    /// An exit code is cut to 8 bits, as `wait` on Linux has it.
    ACodeHas8Bits => ["carrick-nt a_program_finds_its_thread_and_how_it_computes" says "the exit code has lost some of its bits"];
    /// All 64 bits of a length count, and a caller may leave anything in the upper half.
    TheUpperHalfCounts => ["carrick-nt a_length_has_32_bits" says "the upper half of a length counts"];
    /// One piece has gone out, and the call says that all of them have.
    OnePieceIsEnough => ["carrick-nt a_long_write_goes_out_whole" says "some of it never came"];
    /// Whoever has a wrong handle writes to the output.
    EveryHandleIsTheOutput => ["carrick-nt a_bad_handle_or_address_is_refused" says "a handle that nobody has"];
    /// A program that made a mistake ends with 0.
    AFaultHasNoCode => ["carrick-nt a_fault_ends_it_with_its_code" says "it doesn't say what happened"];
    /// Our kernel has ended a program because there was no memory, and its maker hears 0.
    AnyEndCanBeAGoodOne => ["carrick-nt a_program_without_memory_has_not_ended_well" says "the program's code", "carrick-guest-nt nt::tests::only_a_program_says_that_it_ended_well" says "it looks like a good end"];
    /// A program's stack has no room for what has happened, and the program ends as if that were its mistake.
    ALostStackHidesTheReason => ["carrick-nt without_a_stack_it_ends_with_the_last_code" says "another code"];
    /// `int3` is one byte, the CPU is behind it, and the program hears that the failed instruction is there.
    ABreakpointIsBehindItself => ["carrick-nt a_program_hears_what_has_happened" says "Windows didn't say int3: "];
    /// `CONTEXT` has no room for the upper halves of the vector registers, and nobody puts them back.
    UpperHalvesAreForgotten => ["carrick-nt it_goes_on_with_what_a_handler_chose" says "the upper half"];
    /// A handle has been closed, and it's still good.
    AClosedHandleStays => ["carrick-nt a_thread_comes_and_goes" says "a closed handle"];
    /// Two threads sleep on two bytes of one word, and a wake for one byte ends both sleeps.
    TheNextByteIsTheSame => ["carrick-nt threads_sleep_on_an_address_as_on_windows" says "address_waits.exe isn't as on Windows"];
    /// `WakeByAddressSingle` wakes all.
    OneWakeIsForAll => ["carrick-nt threads_sleep_on_an_address_as_on_windows" says "address_waits.exe isn't as on Windows"];
    /// Two programs have something at the same address, and a wake in one of them ends a sleep in the other.
    AnAddressIsEverybodys => ["carrick-guest-nt watches::tests::a_wake_stays_in_its_program" says "somebody else has woken it"];
    /// A thread sleeps on an address and is asked for its registers. The wake comes just then, and the thread sleeps for good.
    AWakePassesAThreadThatIsAsked => ["carrick-guest-nt watches::tests::who_is_asked_misses_no_wake" says "its wake is lost"];
    /// Two threads sleep on an address, and the first is suspended. The next wake is for the second one.
    ASuspendedThreadLosesItsPlace => ["carrick-nt a_suspended_sleeper_keeps_its_place" says "address_rules.exe isn't as on Windows"];
    /// A sleeper is asked for its registers and woken before it has run. It takes the wake, and the question is lost.
    AWakeHidesAQuestion => ["carrick-guest-nt watches::tests::a_wake_hides_no_question" says "it never answers", "carrick-guest-nt watches::tests::a_wake_hides_no_stop" says "it never answers"];
    /// A thread is suspended while it sleeps on an address, and somebody wakes it. It runs on, and nobody has let it go.
    ASleeperIsNeverStopped => ["carrick-nt a_suspended_sleeper_keeps_its_place" says "address_rules.exe isn't as on Windows"];
    /// Nobody has touched a page yet, and whoever watches a value there hears that it can't be read.
    APageThatIsntThereIsAFault => ["carrick-nt a_value_may_lie_anywhere" says "a page that nobody has touched"];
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
    /// A program says how many milliseconds it wants to wait, and somebody takes them for microseconds.
    AMillisecondIsShort => ["carrick-guest-nt waits::tests::a_program_counts_in_milliseconds" says "1 of them"];
    /// A port is closed while a thread waits there, and nobody tells it.
    AClosedPortTellsNobody => ["carrick-guest-nt port::tests::whoever_waits_is_let_go" says "nobody told them that the port is closed"];
    /// A port takes packets as long as there is memory.
    APortHasNoLimit => ["carrick-guest-nt port::tests::a_port_has_a_limit" says "another limit"];
    /// A packet goes, and its place in the port doesn't come back.
    APacketsPlaceIsLost => ["carrick-guest-nt port::tests::a_port_has_a_limit" says "is_ok"];
    /// A thousand threads wait at a port, and whoever closes it lets all of them go before anybody else gets a turn.
    AllHearOfItAtOnce => ["carrick-guest-nt port::tests::many_may_wait_at_a_port_that_is_closed" says "all of them, and in stretches"];
    /// A program has put a mark into the lowest bits of a handle, and nobody finds what it stands for.
    TheLowestBitsCount => ["carrick-nt the_lowest_bits_of_a_handle_say_nothing" says "a wait with the lowest bit"];
    /// `CONTEXT` has two places for `mxcsr`, and a handler has changed the one that counts.
    TheOtherMxcsrCounts => ["carrick-nt it_goes_on_with_what_a_handler_chose" says "the other mxcsr"];
    /// The kernel leaves a part of the stack free above what it tells of an exception, and a program with a short one has none for its handler.
    AnExceptionHasMuchRoom => ["carrick-nt a_handler_needs_little_of_the_stack" says "bytes further down"];
    /// A handler sets flags that no program gets from Windows.
    AHandlerSetsEveryFlag => ["carrick-nt it_goes_on_with_what_a_handler_chose" says "flags that a handler can't change"];
    /// A handler that wants to be the first one is put behind the others.
    TheLastHandlerIsFirst => ["carrick-nt handlers_are_asked_in_their_order" says "asked in another order"];
    /// Whoever asks who is next after a handler hears of the first one again.
    TheListBeginsAgain => ["carrick-nt a_list_may_change_while_it_is_asked" says "whose turn is next"];
    /// A handler has been taken out, and a full list has no more room than before.
    ARemovedHandlerCounts => ["carrick-nt a_list_has_a_limit" says "the place of one that has gone"];
    /// A handle that belongs to one list takes a handler out of the other.
    AHandleFitsBothLists => ["carrick-nt a_handle_belongs_to_one_list" says "it was in the other list"];
    /// A program can fill the kernel's memory with handlers.
    AListHasNoLimit => ["carrick-nt a_list_has_a_limit" says "more than there is room for"];
    /// Whoever asks who has an address hears of the table before it.
    ARangeHasNoEnd => ["carrick-nt a_table_has_its_range" says "behind the first one"];
    /// A second table for the same code is taken.
    TwoTablesHaveOneRange => ["carrick-nt no_two_tables_have_the_same_address" says "over its last byte"];
    /// A program can fill the kernel's memory with tables.
    TablesHaveNoLimit => ["carrick-nt tables_have_a_limit" says "more than there is room for"];
    /// A new thread begins with some of what its maker had in its registers.
    ANewThreadIsACopy => ["carrick-nt a_thread_begins_with_its_own_registers" says "something of its maker's"];
    /// A thread's memory is there, and then the thread can't come.
    AFailedThreadKeepsItsStack => ["carrick-nt a_thread_without_memory_leaves_nothing" says "its stack is still there"];
    /// A thread gets its handle first, and then its process has ended, and it never comes.
    AHandleForNobody => ["carrick-nt a_maker_is_ended_before_its_thread_comes" says "a handle for a thread that never was"];
    /// A thread has just come, and whoever waits for its end hears of it.
    EveryThreadHasEnded => ["carrick-nt a_thread_that_runs_has_not_ended" says "a look at one that runs"];
    /// Whoever has opened a program only to look at it can end it.
    EveryHandleEndsAProgram => ["carrick-nt a_program_has_a_handle_of_itself" says "it hasn't said what it found: End { how: Exited, code: 2415919111 }"];
    /// A new program gets every handle, also those that nobody has marked.
    EveryHandleGoesAlong => ["carrick-guest-nt objects::tests::a_child_gets_what_is_marked" says "nobody has marked these"];
    /// A handle on the list for a new program goes along also without a mark.
    AListNeedsNoMarks => ["carrick-guest-nt objects::tests::a_child_gets_what_is_marked" says "a list with one that isn't marked"];
    /// A thread tells others that it has ended, and only then its process. Meanwhile somebody else may have been the last one.
    AnEndIsToldTooEarly => ["carrick-nt the_last_thread_says_how_the_process_ends" says "the code of another thread", "carrick-nt a_mutex_is_free_before_its_owner_has_ended" says "its mutex isn't free yet"];
    /// The last thread ends with a code, and its program ends with 0.
    TheLastThreadsCodeIsLost => ["carrick-nt a_threads_own_data_has_the_rules_of_windows" says "expected 5 (oracle), got 0 (carrick)", "carrick-nt the_last_thread_says_how_the_process_ends" says "how: Exited, code: 0"];
    /// The last thread returns, and the program's libraries never hear that it ends.
    NobodyIsTheLast => ["carrick-nt libraries_hear_what_they_hear_on_windows" says "Windows says something else"];
    /// A thread was made suspended, and doesn't count until it begins. Another one ends, and takes itself for the last.
    WhoeverHasNotBegunIsForgotten => ["carrick-nt a_thread_that_has_not_begun_is_not_forgotten" says "the first one wasn't the last"];
    /// A program wants to end with 5, and a mistake in the middle of that gives it another code.
    AMistakeAtTheEndCounts => ["carrick-nt a_program_that_breaks_on_its_way_out_says_so" says "Faulted, 3221225477"];
    /// A program says on its way out that it's broken, and whoever has started it hears of a good end.
    AnEndHidesABrokenProgram => ["carrick-nt a_program_that_breaks_on_its_way_out_says_so" says "whoever has started it hears of a good end"];
    /// A program gives a block back twice on its way out, and ends with another code than its own.
    ABrokenHeapCountsAtTheEnd => ["carrick-nt a_program_breaks_on_its_way_out_as_on_windows" says "how: Faulted, code: 3221226356"];
    /// A thread has said what it ends with, and somebody hears that while it's still there.
    ACodeComesBeforeTheEnd => ["carrick-guest-nt waits::tests::nobody_hears_a_code_before_the_end" says "it's still there"];
    /// Everybody who waits for an event comes back, though each time that it's set is for one.
    AnEventLetsEveryoneGo => ["carrick-guest-nt waits::events::an_event_lets_one_go" says "how many came"];
    /// A mutex is free, and its gate takes it for one that lets nobody go.
    NobodyHearsOfAFreeMutex => ["carrick-guest-nt mutexes::tests::who_waits_for_a_mutex_gets_it_when_its_owner_ends" says "I2: somebody waits for what is there"];
    /// A thread names a mutex twice in one wait and gets it, and is still in the queue.
    WhoeverNamesItTwiceWaitsTwice => ["carrick-guest-nt mutexes::tests::a_mutex_may_be_named_twice_in_one_wait" says "I2: somebody waits for what is there"];
    /// All that somebody gives a semaphore comes in one hold, however much it is.
    AGiftComesAtOnce => ["carrick-guest-nt waits::model::two_give_while_somebody_comes" says "too many go in one hold"];
    /// Somebody gives a semaphore more while a part of the last gift is still coming, and that part is lost.
    AGiftEndsTheLastOne => ["carrick-guest-nt waits::model::a_gift_on_its_way_counts" says "Ok(0), Ok(0)"];
    /// A thread is killed while it gives a semaphore more, and the rest never comes.
    AKilledGiverKeepsTheRest => ["carrick-guest-nt waits::model::a_killed_thread_gives_all_of_it" says "some never came"];
    /// A thread was let go and looks at the semaphore again. The rest is still coming, and it hears that there is none.
    NobodyHelpsAGiver => ["carrick-guest-nt waits::model::whoever_was_let_go_finds_the_rest" says "the second one is missing"];
    /// A semaphore lets one more through, and its gate takes it for one that lets nobody go.
    TheLastOneIsForNobody => ["carrick-guest-nt waits::events::a_semaphore_asks_only_whom_it_lets_go" says "I2: somebody waits for what is there"];
    /// A semaphore lets everybody through, however many it was made for.
    ASemaphoreCountsNobody => ["carrick-guest-nt waits::events::a_semaphore_lets_so_many_go" says "it has let more go"];
    /// A program wants a semaphore that can't be, and gets one.
    ASemaphoreCanBeAnything => ["carrick-nt a_semaphore_lets_so_many_through" says "no semaphore is like this"];
    /// A program lets no more waits through, or fewer than none, and hears that all is well.
    ASemaphoreTakesNothing => ["carrick-nt a_program_lets_more_through_a_semaphore" says "none and fewer are nonsense"];
    /// A semaphore lets more waits through than it ever may.
    ASemaphoreHasNoMost => ["carrick-nt a_program_lets_more_through_a_semaphore" says "that would be too many"];
    /// A program asks for an event that is reset by itself, and gets one that stays set.
    EveryEventStays => ["carrick-nt an_event_that_is_reset_by_itself" says "a call said something else: 0x11112111"];
    /// A thread waits for several objects, and only the first one can let it go.
    OnlyTheFirstCounts => ["carrick-guest-nt waits::events::a_wait_for_several_takes_one" says "which one it was"];
    /// One handle of several is wrong, and what the others are for has been taken already.
    AWaitBeginsTooEarly => ["carrick-nt a_wait_for_several_looks_first" says "the first one is still set"];
    /// A thread has ended, and its stack is still there.
    AStackStays => ["carrick-nt what_a_thread_had_goes_with_it" says "it ran out of memory"];
    /// A wait looks at the time first. If that is over, it doesn't look at the object.
    TheClockIsAskedFirst => ["carrick-nt a_thread_comes_and_goes" says "a look at one that has ended"];
    /// A process has ended, and its handles are still there.
    AHandleIsKept => ["carrick-nt a_long_write_goes_out_whole" says "not every slot is back"];
    /// The status block is only checked when writing the result, after bytes have already gone out.
    StatusBlockCheckedLate => ["carrick-nt a_status_block_that_isnt_there_is_refused" says "bytes went out despite a bad status block"];
    /// A zero-length write returns before touching the stream, missing a closed pipe.
    ZeroWriteSkipsClosedPipe => ["carrick-nt a_write_to_a_closed_pipe_is_refused" says "a zero-length write to a closed pipe succeeded"];
    /// The buffer readability look stops after the first page, letting earlier pages go out before faulting.
    BufferProbeStopsAtFirstPage => ["carrick-nt a_partially_mapped_buffer_writes_nothing" says "bytes went out despite a partially mapped buffer"];
    /// A timer is set again, and nobody asks whether it's still in a clock.
    ATimerJoinsTwice => ["carrick-guest-nt timers::model::every_order_of_two_cpus" says "a node was enrolled twice"];
    /// A clock calls, and the timer doesn't come again. It forgets its clock, and is still in it.
    TheLastTimeLeavesNoClock => ["carrick-guest-nt timers::model::every_order_of_two_cpus" says "a node was enrolled twice"];
    /// It was set on one CPU, and is set again on another, which looks for it in its own clock.
    ATimerAsksThisClock => ["carrick-guest-nt timers::model::every_order_of_two_cpus" says "it waits in another clock"];
    /// A clock's call comes late. Meanwhile the timer was set for another time, and the call counts for that.
    AnOldCallCounts => ["carrick-guest-nt timers::model::every_order_of_two_cpus" says "it comes too early"];
    /// A machine that was late goes through every period that has passed.
    EachMissedTimeComes => ["carrick-guest-nt timers::tests::a_late_timer_comes_once" says "each time that it has missed comes"];
    /// The last handle is closed, and the timer's clock still has it.
    ATimerRunsForEver => ["carrick-guest-nt timers::tests::a_timer_ends_with_its_last_handle" says "nobody can hear of it, and it runs"];
    /// A timer that found no memory takes a place among those that there may be, for ever. So does one that has gone.
    ATimerCountsForEver => ["carrick-guest-nt timers::tests::a_timer_that_never_was_doesnt_count" says "there is room for so many"];
    /// A thread or a process has gone, or never came, and nobody else gets its number.
    ANumberNeverComesBack => ["carrick-guest-nt shares::tests::a_number_comes_back_if_nobody_gets_it" says "each has a number, and gives it back", "carrick-nt programs_that_have_gone_leave_nothing" says "gone with the programs"];
    /// A program can make the clock's queue as long as it wants.
    TimersHaveNoLimit => ["carrick-guest-nt timers::tests::as_many_timers_as_there_may_be" says "there is no limit"];
    /// A process and its first thread have the same number.
    AProcessIsItsFirstThread => ["carrick-nt a_program_asks_about_itself" says "the number of its thread"];
    /// A thread comes suspended, and nobody tells it.
    ANewThreadIsntTold => ["carrick-guest-nt stops::tests::a_thread_that_comes_stopped_hears_it" says "it would take its first step"];
    /// A thread has ended, and its object keeps the kernel's one.
    AnEndedThreadIsKept => ["carrick-guest-nt stops::tests::a_stopped_thread_takes_nothing" says "the machine is over, and a program isn't"];
    /// A thread ends while somebody waits for its answer.
    AnEndAnswersNobody => ["carrick-guest-nt stops::tests::an_end_is_an_answer" says "nobody told who had asked"];
    /// A thread can be suspended without a limit.
    NobodyCountsTo127 => ["carrick-guest-nt stops::tests::a_thread_is_stopped_127_times_at_most" says "there is no limit"];
    /// A thread is suspended twice, and one resume lets it go.
    OneResumeIsEnough => ["carrick-guest-nt stops::tests::a_stopped_thread_takes_nothing" says "it goes on, and is stopped once"];
    /// A thread that stands still hears only that it may go on.
    AStoppedThreadIsDeaf => ["carrick-guest-nt stops::tests::a_stopped_thread_answers_and_stays" says "a stopped thread doesn't answer"];
    /// Whoever has asked frees the place for the next question, and not the one who answers.
    TheAskerFreesThePlace => ["carrick-guest-nt stops::tests::a_stopped_asker_keeps_nobody_out" says "a stopped asker keeps the place"];
    /// Whoever hears the alert stops, and doesn't ask how often it's suspended.
    AnAlertIsAStop => ["carrick-guest-nt stops::tests::only_the_count_decides" says "an old alert stops it"];
    /// A thread looks who asks, and then clears its alert. Whoever asks in between is never heard.
    TheLookComesFirst => ["carrick-guest-nt stops::tests::a_question_in_the_middle_of_a_look_is_heard" says "a question is never heard"];
    /// A thread that stands still goes on once it has answered.
    AnAnswerLetsItGo => ["carrick-guest-nt stops::tests::a_stopped_thread_answers_and_stays" says "it isn't stopped any more"];
    /// A long write has been stopped, and begins again with its first byte.
    AStoppedWriteBeginsAgain => ["carrick-nt a_stopped_write_goes_on_where_it_was" says "a byte came twice"];
    /// Whoever sets where a thread goes on sets all of its general registers.
    AChangeTakesEverything => ["carrick-nt a_thread_has_the_registers_that_others_choose" says "a register that nobody named"];
    /// Whoever asks for some of a thread's registers gets all of them, over whatever else is in the record.
    EveryPartIsMeant => ["carrick-nt only_what_was_asked_for_comes_back" says "a register that nobody named"];
    /// `CONTEXT` has no room for the upper halves of the vector registers, and they go when somebody sets the others.
    TheUpperHalvesGo => ["carrick-nt a_thread_has_the_registers_that_others_choose" says "the upper halves"];
    /// A thread is asked for its registers, and sleeps on.
    NobodyHearsAQuestion => ["carrick-nt a_stopped_write_goes_on_where_it_was" says "a thread was asked for its registers and sleeps on"];
    /// A thread is let go, and stands still.
    AResumeIsntHeard => ["carrick-nt a_thread_can_come_suspended" says "a thread stands still, and nobody has stopped it"];
    /// The first thread of a program never hears that somebody stops it, because nobody has made it.
    TheFirstThreadIsUnknown => ["carrick-nt the_first_thread_can_be_stopped" says "a call has failed"];
    /// A thread is at an address that the CPU doesn't have, because somebody has chosen it.
    AThreadIsAtNoAddress => ["carrick-nt a_thread_is_at_an_address_that_can_be" says "the upper bits are like the highest one below them"];
    /// `VirtualFree` takes the pages, and the region stays in the process's list.
    ARegionStays => ["carrick-nt a_region_comes_and_goes" says "a region has addresses that nobody has mapped"];
    /// Our `ntdll` gives back a library's memory, and hears yes, and the memory stays.
    ALateLibraryStays => ["carrick-nt a_library_that_goes_takes_all_with_it" says "rounds that are left"];
    /// Whoever can say where an image begins can take it away, also the program's own.
    AnyImageCanGo => ["carrick-nt only_a_late_library_goes" says "an image that was there from the start"];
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
    WhatNeverFitsIsCommitted => ["carrick-nt nobody_commits_more_than_there_is_as_on_windows" says "it isn't as on Windows"];
    /// A program commits pages that are there already, and they count once more.
    WhatIsThereIsNewAgain => ["carrick-guest-nt memory::tests::only_new_pages_can_be_too_many" says "new ones count"];
    /// A name that isn't there has nothing but a backslash behind it, and the program hears that a folder on the way is missing.
    ABackslashIsAnotherName => ["carrick-nt a_name_of_blanks_is_no_name_as_on_windows" says "it isn't as on Windows"];
    /// To commit a page again gives a new one.
    ACommitTakesTheBytes => ["carrick-nt a_page_keeps_its_bytes" says "a byte that the program has written"];
    /// The pages before one that isn't there have the new protection already, and the call has failed.
    AGapIsNoticedLate => ["carrick-nt a_new_protection_is_for_all_or_none" says "a page has changed, and the call has failed"];
    /// A guard page can be used at once.
    AGuardIsAPage => ["carrick-nt a_guard_page_alarms_once" says "nobody hears of the first touch"];
    /// A guard page alarms at each touch.
    AGuardStays => ["carrick-nt a_guard_page_alarms_once" says "the second touch"];
    /// `WriteFile` looks again at a page that can't come, because there is no memory. It never ends.
    NoMemoryIsAGuard => ["carrick-guest-nt door::tests::a_buffer_without_memory" says "it looks again, and nothing has changed"];
    /// A thread that goes round because of a guard page doesn't hear that it has been ended.
    ARoundIsDeaf => ["carrick-guest-nt door::tests::a_buffer_without_memory" says "a thread that has been ended goes round"];
    /// 0 bytes from the middle of a page have that page.
    NothingHasAPage => ["carrick-nt a_region_comes_and_goes" says "a region of no bytes"];
    /// The first thread's stack is memory like others, and the program can give it back while it's in use.
    TheFirstStackIsOrdinary => ["carrick-nt a_program_cant_take_a_threads_memory" says "the first thread's stack has gone"];
    /// `WriteFile` says no to a guard page.
    AGuardStopsAWrite => ["carrick-nt a_write_from_a_guard_page" says "a write from a guard page"];
    /// An instruction has failed at a page that another thread has given back meanwhile, and nobody looks again.
    ALateFaultIsATouch => ["carrick-guest-nt memory::tests::a_page_may_have_changed_meanwhile" says "the program hears of a page that it may touch"];
    /// A program's random bytes are the same each time.
    RandomIsTheSame => ["carrick-nt random_bytes_never_come_twice" says "16 bytes came twice"];
    /// Nobody can stop a program before all of it is there, however long it is.
    ALongProgramIsDeaf => ["carrick-guest-nt load::tests::a_long_program_can_be_stopped" says "all of it came, and nobody wants it"];
    /// A list has many parts, and nobody else gets a turn while they are looked at.
    AListIsOneStep => ["carrick-guest-nt load::tests::a_long_list_is_more_than_one_step" says "all of it was read, and nobody wants it"];
    /// Others get a turn only between two steps of the same part, and a program may have many short ones.
    AShortPartIsNoStep => ["carrick-guest-nt load::tests::a_short_part_is_a_step_too" says "all of it came, and nobody wants it"];
    /// The same for a part that has no bytes, such as a stack.
    AnEmptyPartIsNoStep => ["carrick-guest-nt load::tests::an_empty_part_is_a_step_too" says "all of it came, and nobody wants it"];
    /// The same for the bytes that come with the launch.
    ItsOwnBytesAreNoStep => ["carrick-guest-nt load::tests::a_launchs_own_bytes_are_steps_too" says "all of it came, and nobody wants it"];
    /// The file ends before the program does. The rest is zeros, and it starts.
    ACutProgramStarts => ["carrick-nt a_program_without_all_of_its_bytes" says "a program that isn't all there"];
    /// That a file is too short is only noticed once its last bytes are missing, and by then most of the program has its pages.
    ACutIsFoundLate => ["carrick-guest-nt load::tests::a_cut_file_is_refused_first" says "nobody has looked how long the file is"];
    /// The machine stops at a file that can't be read, with all of its programs.
    ADamagedFileIsFatal => ["carrick-nt a_program_whose_file_is_damaged" says "it isn't the only one that ends"];
    /// `VirtualAlloc` lets every flag through.
    AnyFlagWillDo => ["carrick-nt a_flag_that_means_nothing" says "a flag that isn't let through"];
    /// A program opens the page of a function that nobody has, and reads a 0 there.
    NobodysPagesCanBeOpened => ["carrick-nt nobody_opens_the_page_of_a_missing_function" says "it got an answer"];
    /// A page of the program's file can be committed like others.
    AFilesPageIsOrdinary => ["carrick-nt memory_has_the_rules_of_windows" says "memory_pages.exe isn't as on Windows"];
    /// `VirtualProtect` says no because its answer has no place any more, and the pages have changed.
    AnAnswerHasToArrive => ["carrick-nt a_protection_may_take_its_own_answer_away" says "it has worked all the same"];
    /// An answer goes to a guard page, and nobody hears of the guard.
    AnAnswerHitsNoGuard => ["carrick-nt an_answer_uses_a_guard_up" says "VirtualQuery's answer"];
    /// The same for a list of packets, or for what a read brings.
    AnAnswersPagesHaveNoGuard => ["carrick-nt an_answer_uses_a_guard_up" says "a list of packets"];
    /// The same for a thread's registers.
    ARecordHasNoGuard => ["carrick-nt an_answer_uses_a_guard_up" says "a thread's registers"];
    /// A read takes its bytes before it looks at the place for them, and nobody gets those that had no place.
    AReadLooksAtNothing => ["carrick-nt a_wrong_read_takes_nothing" says "the buffer goes on where nothing is"];
    /// A read touches each page of its buffer before it knows how many bytes come.
    AReadTouchesItsWholeBuffer => [
        "carrick-guest-nt door::tests::a_buffer_without_memory" says "nothing has come, and it needs memory",
        "carrick-nt more_room_than_memory" says "three bytes need more memory than there is",
    ];
    /// Addresses where nothing is, between two parts of a buffer, count as room.
    AGapHasRoom => ["carrick-nt a_buffer_with_a_hole" says "over a hole between two regions"];
    /// At the end of a pipe a read says that 0 bytes have come, and not that this is the end.
    TheEndIsEmpty => ["carrick-nt a_read_takes_what_is_there" says "the end"];
    /// A read of 0 bytes is done before anybody looks whether there are any, or whether more can come.
    NoBytesNeedNoLook => [
        "carrick-nt a_read_takes_what_is_there" says "no bytes, at the end",
        "carrick-nt a_stopped_read_goes_on_where_it_was" says "a read is over, and no byte has come",
    ];
    /// The end of a pipe that reads can't be told how it waits, and libuv takes that for a pipe that it can't use.
    AReadEndOnlyReads => ["carrick-nt a_childs_pipes_are_described_as_on_windows" says "what a side says of itself"];
    /// `NtQueryInformationFile` writes what it knows, however little room there is.
    AModeNeedsNoRoom => ["carrick-nt what_a_program_hears_of_a_file" says "too little room"];
    /// The name of a file has no room, and the program doesn't hear that.
    ACutNameLooksWhole => ["carrick-nt a_handle_says_what_libuv_asks" says "it isn't as on Windows"];
    /// Of a file's name only the backslash is there, and behind it a zero.
    ANameIsOnlyABackslash => ["carrick-nt a_file_says_how_its_name_begins" says "how the name of `a` begins"];
    /// A folder that has given its list has a place as a file has, and it's no count of bytes.
    AListMovesAFolder => ["carrick-nt a_file_says_how_its_name_begins" says "the place of `temp`"];
    /// A name doesn't fit into a list, and the program hears that some of it has come. Nothing has.
    AFullListSaysNothing => ["carrick-nt a_plain_list_goes_on_where_it_was_full" says "no room for a name"];
    /// Each name in a folder begins four bytes too late, where a longer kind of entry has it.
    APlainEntryHasOneNumberMore => ["carrick-nt a_folder_has_its_names_as_on_windows" says "it isn't as on Windows"];
    /// A name goes while a program lists its folder, and the program hears that the disk is damaged.
    AGoneNameIsDamage => ["carrick-guest-nt files::lists::a_name_that_goes_is_left_out" says "a name has gone while the folder was listed"];
    /// Somebody writes a name otherwise just as another program looks for it, and the file isn't there for that one.
    AGoneNameEndsASearch => ["carrick-guest-nt files::lists::a_search_goes_on_behind_a_name_that_goes" says "the file has been there all the time"];
    /// A program gives each name that it lists another one, and its list goes on for ever.
    AListGetsWhatComesLater => ["carrick-guest-nt files::lists::a_list_ends_while_its_names_change" says "the list comes to no end"];
    /// A program moves the place of a folder behind all that a list can have, and the kernel takes that for a broken list.
    AnyPlaceIsInAList => ["carrick-guest-nt files::lists::nothing_is_behind_a_far_place" says "no folder has so many names"];
    /// Whoever looks for a file goes through a folder without a pause, however many names it has.
    ALongFolderIsOneStep => ["carrick-guest-nt files::tests::a_long_folder_can_be_left" says "it has looked at all names, and nobody wants it"];
    /// The same for a path through many folders, each of them short.
    EachFolderCountsAnew => ["carrick-guest-nt files::tests::many_short_folders_are_a_long_one" says "it has looked at all names, and nobody wants it"];
    /// All of a long file is copied without a pause.
    ALongReadIsOneStep => ["carrick-guest-nt files::tests::a_long_read_can_be_left" says "all bytes have come, and nobody wants them"];
    /// A read looks where it begins, and moves that place only afterwards. Another thread gets the same bytes meanwhile.
    APlaceIsReadAndThenMoved => ["carrick-nt two_threads_read_one_file" says "some bytes came twice, or never"];
    /// How long a file is when somebody opens it, it stays for this handle. What others write behind that never comes.
    AFileStaysAsLongAsItWas => ["carrick-guest-nt files::made::tests::a_read_finds_what_is_there_by_then" says "somebody has written since it was opened"];
    /// A file gets shorter in the middle of a read, and the program hears that all has come.
    AShortReadIsAWholeOne => ["carrick-guest-nt files::made::tests::a_read_finds_what_is_there_by_then" says "somebody has made it shorter meanwhile"];
    /// A read finds out only as it copies that the program has no place for the bytes. They're lost for the next one.
    AWrongBufferTakesBytes => ["carrick-nt a_wrong_read_moves_nothing" says "the first two"];
    /// A folder on the way isn't there, and the program hears that the file isn't.
    AnyMissingNameIsTheLast => ["carrick-nt a_path_goes_down_by_its_names" says "a folder on the way isn't there"];
    /// A program says that its path has a million letters, and the kernel reads all of them without a pause.
    APathHasNoEnd => ["carrick-nt a_path_has_a_longest_length" says "a path without an end"];
    /// A program that wants a file gets a folder.
    AFolderOpensAsAFile => ["carrick-nt a_path_goes_down_by_its_names" says "a folder, and nobody wants one"];
    /// The program ends, and its file hears of that while all other threads still run.
    TheOthersGoOn => ["carrick-nt a_thread_in_a_wait_ends_with_the_others" says "it's still there"];
    /// Two threads end the program at once. The second one has to go, and still says with which code.
    TheSecondOneEndsItToo => ["carrick-nt the_first_one_to_end_the_program_does_it" says "the second one's code"];
    /// The program ends, and its file makes one more thread.
    AThreadComesAtTheEnd => ["carrick-nt a_program_ends_as_on_windows" says "a new thread is there: true"];
    /// A thread has been ended with its program, and whoever asks for its code hears of an error.
    AnEndedThreadHasNoCode => ["carrick-nt a_program_ends_as_on_windows" says "code 1 3221225473"];
    /// A program with many threads ends, one that hasn't heard of it asks for the code of one that has gone, and gets an error's number.
    WhoAsksTooEarlyHearsAnError => ["carrick-guest-nt waits::tests::who_asks_too_early_never_hears" says "it goes on with a code that nobody has said"];
    /// A program has opened `NUL` only for writing, and it can read from it.
    ANulForWritingIsRead => ["carrick-nt nul_takes_everything_and_has_nothing" says "a read, but it's for writing"];
    /// The program ends, its file ends it once more with another code, and that one counts.
    TheLastCodeCounts => ["carrick-nt a_program_ends_as_on_windows" says "expected 5 (oracle), got 9 (carrick)"];
    /// A thread that ends the program ends itself in the middle of that, and the program's own code is forgotten.
    TheLastOneLeaves => ["carrick-nt whoever_ends_the_program_does_it" says "left: (Exited, 7)"];
    /// A thread that is stopped in the middle of a read ends with it.
    AStoppedReadIsOver => ["carrick-nt a_stopped_read_goes_on_where_it_was" says "a read is over, and no byte has come"];
    /// Somebody has a mutex, and the next one gets it too.
    TwoHaveAMutex => ["carrick-guest-nt mutexes::tests::only_one_has_a_mutex" says "two have it", "carrick-guest-nt mutexes::tests::whoever_ends_a_program_gets_its_turn" says "nobody has its turn any more"];
    /// A thread waits for a mutex that it has already, and that never ends.
    AnOwnerWaitsForItself => ["carrick-guest-nt mutexes::tests::only_one_has_a_mutex" says "its owner waits for itself", "carrick-guest-nt mutexes::tests::whoever_ends_a_program_gets_its_turn" says "it waits for itself"];
    /// The count of an owner goes over its top.
    AMutexCountsOn => ["carrick-guest-nt mutexes::tests::a_mutex_counts_only_so_far" says "more often than it can count"];
    /// An owner has ended in the middle of its work, and the next one thinks that all is well.
    NobodyHearsOfALeftMutex => ["carrick-guest-nt mutexes::tests::who_waits_for_a_mutex_gets_it_when_its_owner_ends" says "they sleep for ever", "carrick-guest-nt mutexes::tests::each_end_of_an_owner_is_told_once" says "each end is told once", "carrick-guest-nt mutexes::tests::whoever_ends_a_program_gets_its_turn" says "nobody hears that it was left"];
    /// A thread lets a mutex go that another one has.
    AnybodyLetsItGo => ["carrick-nt mutexes_have_the_rules_of_windows" says "isn't as on Windows"];
    /// A thread has a mutex twice, and lets it go once. Then others get it.
    TheFirstReleaseFreesIt => ["carrick-guest-nt mutexes::tests::only_one_has_a_mutex" says "it had it twice", "carrick-guest-nt mutexes::tests::whoever_ends_a_program_gets_its_turn" says "whose turn it is after Leaves"];
    /// A thread gets a mutex, and its list doesn't know that. So nobody gets it after its end.
    AnOwnerForgetsItsMutex => ["carrick-guest-nt mutexes::tests::who_waits_for_a_mutex_gets_it_when_its_owner_ends" says "they sleep for ever", "carrick-guest-nt mutexes::tests::each_end_of_an_owner_is_told_once" says "somebody sleeps for ever", "carrick-guest-nt mutexes::tests::whoever_ends_a_program_gets_its_turn" says "whose turn it is"];
    /// A thread is ended just as it gets a mutex, and goes before that is in its list.
    AnEndComesBeforeTheList => ["carrick-guest-nt mutexes::tests::an_owner_may_be_ended_as_it_gets_a_mutex" says "it was given the mutex"];
    /// A program has ended, and its times change with those of whoever asks.
    AnEndedProgramRunsOn => ["carrick-guest-nt life::tests::a_programs_times_stay_after_its_end" says "it's over"];
    /// What the kernel has done for a program is told as the program's own work.
    TheKernelsTimeIsThePrograms => ["carrick-guest-nt life::tests::a_programs_times_stay_after_its_end" says "while it runs"];
    /// A list for a new program may name a handle once, and nobody looks at that.
    AListNamesOneTwice => ["carrick-guest-nt objects::tests::a_child_gets_what_is_marked" says "a free handle had an object"];
    /// A program puts null into its list for a new one, and that isn't started.
    NullInAListIsAHandle => ["carrick-guest-nt objects::tests::a_child_gets_what_is_marked" says "null in a list means nothing"];
    /// A program says that the description of a new one has more bytes than any may have, and the kernel begins with it.
    ADescriptionHasNoLimit => ["carrick-nt a_new_programs_description_is_looked_at_first" says "a byte too many"];
    /// There's no room for a new program, and all its handles are given back at once.
    TheHandlesGoAtOnce => ["carrick-guest-nt objects::tests::a_child_gets_what_is_marked" says "its handles have gone at once"];
    /// A handle that goes along to a new program doesn't count as a step.
    OnlyANullIsAStep => ["carrick-guest-nt objects::tests::a_child_gets_what_is_marked" says "a handle is a step"];
    /// A null in a list for a new program doesn't count as a step.
    ANullIsNoStep => ["carrick-guest-nt children::tests::a_null_is_a_step_like_any_other" says "a null in the list is a step like any other"];
    /// The kernel copies a list for a new program, and the pages of the copy are nobody's.
    ACopyCountsForNobody => ["carrick-guest-nt children::tests::a_copy_counts_for_its_container" says "the copy of a list counts for its container"];
    /// A new program can't load, and the two places for its handles stay promised.
    APromiseNeverEnds => ["carrick-guest-nt objects::tests::a_promised_place_is_nobodys" says "the new program hasn't come, and its places are gone"];
    /// A program is over, and its object still has it. So whoever ends it once more hears that this worked.
    AProgramKeepsItself => ["carrick-nt a_program_starts_and_ends_another" says "it's ended twice"];
    /// A place is promised to a new program, and somebody else gets it.
    APromisedPlaceIsFree => ["carrick-guest-nt objects::tests::a_promised_place_is_nobodys" says "both are promised"];
    /// The caller hears that a new program is there before it has loaded.
    NobodyWaitsForTheLoad => ["carrick-nt a_program_that_cannot_load_never_was" says "its file is too short"];
    /// A program ends another one, and is gone itself.
    WhoeverEndsAnotherEndsItself => ["carrick-nt a_program_starts_and_ends_another" says "it hasn't said what it found"];
    /// A thread of another program has ended with it, and whoever asks for its code hears that it still runs.
    AThreadElsewhereRunsOn => ["carrick-nt a_program_starts_and_ends_another" says "its thread's code"];
    /// A program is said to be over while the ends of its pipes are still open.
    AnEndIsToldBeforeThePipes => ["carrick-nt a_pipe_is_over_with_its_program" says "somebody still has the other end"];
    /// A program is made of any handle that its maker names.
    AnyHandleIsAProgram => ["carrick-nt a_new_programs_description_is_looked_at_first" says "an event isn't a file"];
    /// An instruction of a new program fails, and the program goes on where its maker would.
    AFailureGoesToTheMakersPlace => ["carrick-nt a_new_program_has_its_own_place_for_failures" says "it goes on where its own list says"];
    /// Whoever starts two programs gives the second one the handles of the first.
    ANewProgramsHandlesAreMarked => ["carrick-nt a_new_programs_handles_arent_marked" says "it has a handle of the first one"];
    /// A port that is marked goes to a new program, and ends with that one's handle.
    AMarkedPortGoesAlong => ["carrick-nt a_port_stays_with_its_program" says "the new program has the port too"];
    /// A new program has a handle of a mutex, and the name goes with its maker's.
    ACopyHasNoName => ["carrick-nt a_name_stays_with_a_copied_handle" says "the new program still has it"];
    /// Whoever asks for the times of a program that runs hears its own.
    TheAskersTimeIsEverybodys => ["carrick-nt a_running_programs_times_are_its_own" says "it had a CPU for longer than in its whole life"];
    /// `bInheritHandles` is 0, and all that are marked go along.
    MarkedHandlesGoUnasked => ["carrick-nt nothing_goes_along_unasked" says "it has a handle that nobody has given it"];
    /// Somebody makes a mutex and has it at once, but there's no place for the handle. Nobody ever gets it again.
    AMutexWithoutAHandleStays => ["carrick-guest-nt mutexes::tests::a_mutex_without_a_handle_is_free" says "somebody still has it"];
    /// Each program has names of its own, so a mutex of one is never found by another.
    NamesAreForOneProgram => ["carrick-nt a_name_is_known_to_all_programs_of_a_container" says "the other program finds it"];
    /// All handles of a mutex are closed, and its name still finds it.
    ANameOutlivesItsHandles => ["carrick-nt mutexes_have_the_rules_of_windows" says "isn't as on Windows"];
    /// Nobody waits for their turn, so two threads are in the program's functions at once, and the program ends in the middle of one.
    EverybodyHearsAtOnce => ["carrick-nt one_thread_at_a_time_hears_as_on_windows" says "isn't as on Windows", "carrick-nt a_programs_end_waits_for_a_function_as_on_windows" says "isn't as on Windows"];
    /// A thread ends with its turn. The next one gets it, hears that as an error, and gives it on only when it ends.
    ALeftTurnIsNobodys => ["carrick-nt a_thread_that_runs_has_no_turn" says "the next one never begins"];
    /// A thread has heard that it begins, and keeps its turn for as long as it runs.
    NobodyGivesATurnOn => ["carrick-nt a_thread_that_runs_has_no_turn" says "the next one never begins"];
    /// A program forgets half a page, and hears that it worked.
    HalfAPageIsForgotten => ["carrick-nt a_program_has_what_node_asks" says "it isn't as on Windows"];
    /// The bytes of a read are counted, and the read isn't.
    AReadIsNoWork => ["carrick-nt a_program_hears_what_it_uses" says "it isn't as on Windows"];
    /// The bytes of a write are counted, and the write isn't.
    AWriteIsNoWork => ["carrick-nt a_program_hears_what_it_has_written" says "one write, and all of its bytes"];
    /// The time of a program's own instructions is given as the kernel's, and the other way round.
    TheTwoTimesChangePlaces => ["carrick-nt a_program_hears_who_has_worked" says "the kernel has worked longer than the program"];
    /// The most memory that a program had at once is always 0.
    TheMostIsForgotten => ["carrick-nt a_program_hears_what_it_has_used" says "less than there is now"];
    /// All of the machine's memory is free, however much the program has.
    AllMemoryIsFree => ["carrick-nt a_program_hears_what_it_has_taken" says "all of it is free"];
    /// An input's handle may write too.
    EveryHandleMayWrite => ["carrick-nt a_program_has_what_node_asks" says "it isn't as on Windows"];
    /// Somebody cancels one read, and the next one that comes is cancelled.
    ACancelIsForAnybody => ["carrick-guest-nt pipes::model::every_order_of_a_few_calls" says "a cancel meets another call"];
    /// Two programs have an end of a pipe, each with the same number for its handle. One of them cancels the other's call.
    AHandleIsOfAnyProgram => ["carrick-nt a_pipes_call_is_its_programs" says "another program's call is over"];
    /// Two want to cancel one call, and only the later one hears how it has ended.
    OnlyTheLastCancellerHears => ["carrick-guest-nt pipes::model::every_order_of_a_few_calls" says "nobody will ever tell it"];
    /// What a cancelled write has left in a pipe takes the room of the next one.
    LeftoversCount => ["carrick-guest-nt pipes::model::every_order_of_a_few_calls" says "a write waits that is over on Windows"];
    /// Bytes are read, and a write that waits for that never hears of it.
    AReadTellsNoWrite => ["carrick-guest-nt pipes::model::every_order_of_a_few_calls" says "a write waits that is over on Windows"];
    /// Enough is read, and a write says that all of it is written. Its last bytes aren't in the pipe.
    TheRestIsLeftOut => ["carrick-guest-nt pipes::model::every_order_of_a_few_calls" says "it says that all are written"];
    /// A write is over, and its thread is suspended. Somebody cancels it, and waits for the thread.
    ACancelWaitsForWhatIsOver => ["carrick-nt a_write_that_is_over_isnt_cancelled" says "somebody waits for ever, call 6"];
    /// The same for a read whose bytes are there.
    ACancelWaitsForBytes => ["carrick-nt bytes_that_are_there_are_a_readers" says "somebody waits for ever, call 6"];
    /// A read is cancelled, and its thread sleeps on.
    ACancelTellsNobody => ["carrick-nt a_read_that_waits_is_cancelled" says "somebody waits for ever, call 3"];
    /// A handle is closed, and the read that came by it goes on behind its back.
    ACloseWaitsForNobody => ["carrick-nt a_close_waits_as_on_windows" says "pipe_rules.exe isn't as on Windows"];
    /// A pipe has room for as many pages as its size, and short writes fill each of them by half.
    APipeHasOnlyItsPages => ["carrick-nt a_write_that_fits_never_waits" says "a write waits that fits into"];
    /// A pipe that may be only so large says nothing of it.
    ALargePipeHasLess => ["carrick-nt a_pipe_has_a_size_or_there_is_none" says "a byte more than 1 MiB"];
    /// Nobody hears what a pipe needs beside its bytes.
    APipeKeepsPagesForNobody => ["carrick-guest-nt pipes::tests::a_pipe_counts_for_its_container" says "it takes more than it says"];
    /// A program has no page with the time.
    NobodySeesTheClock => ["carrick-nt a_program_reads_the_time_from_a_page" says "there is no page with the time"];
    /// The page is there, and nobody writes the time into it again.
    TheClockStands => ["carrick-nt time_goes_on_while_a_program_computes" says "the time stood still"];
    /// A timer's time has come, and no page of its container hears of that.
    ATimersTimeIsNotNoted => ["carrick-nt a_timer_is_never_ahead_of_the_page" says "the page is behind the timer"];
    /// The page has the wall's time as Linux counts it.
    ThePageBeginsIn1970 => ["carrick-nt a_program_reads_the_time_from_a_page" says "the wall's time"];
    /// A program gives the page with the time away, and reads it later.
    TheClockGoes => ["carrick-nt nobody_changes_the_page_with_the_time" says "it goes"];
    /// A record has gone, and its container has no more room than before.
    ARecordCountsForEver => ["carrick-guest-nt budget::tests::a_count_is_exact" says "one has gone", "carrick-nt a_killed_container_gives_everything_back" says "records have gone, and still count"];
    /// A handle has no place in its container's count.
    AHandleCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many handles fit"];
    /// The same for an open file.
    AFileCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many files fit"];
    /// The same for an I/O completion port.
    APortCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many ports fit"];
    /// The same for an event.
    AnEventCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many events fit"];
    /// The same for a semaphore.
    ASemaphoreCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many semaphores fit"];
    /// The same for a mutex.
    AMutexCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many mutexes fit"];
    /// The same for the name of an object.
    ANameCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many names fit"];
    /// The same for a timer.
    ATimerCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many timers fit"];
    /// The same for a pipe.
    APipeCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many pipes fit"];
    /// The same for a region of a program's memory.
    ARegionCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many handles fit"];
    /// The same for a thread.
    AThreadCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many handles fit"];
    /// The same for a program.
    AProgramCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many handles fit"];
    /// The same for a vectored handler.
    AHandlerCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many handlers fit"];
    /// The same for a function table.
    ATableCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many tables fit"];
    /// A port takes a packet, and its container's count of packets stays as it was.
    APromisedPlaceStays => ["carrick-guest-nt port::tests::a_promised_place_is_kept" says "it goes back"];
    APacketCountsForNobody => ["carrick-nt the_packets_of_all_ports_have_a_limit" says "so many packets fit"];
    /// Whoever has opened a program only to change it asks how urgent it is.
    EveryHandleAsksForAClass => ["carrick-nt keys_days_and_urgency_are_as_on_windows" says "it isn't as on Windows"];
    /// Whoever has opened a program only to look at it changes how urgent it is.
    EveryHandleSetsAClass => ["carrick-nt keys_days_and_urgency_are_as_on_windows" says "it isn't as on Windows"];
    /// A program names a wrong class and a wrong handle, and hears of the handle.
    TheHandleIsLookedAtFirst => ["carrick-nt keys_days_and_urgency_are_as_on_windows" says "it isn't as on Windows"];
    /// Whoever asks for the times of another thread hears its own.
    TheAskersThreadIsEverybodys => ["carrick-nt a_threads_times_are_its_own" says "it began after its maker"];
    /// Somebody has told how long a thread has had a CPU while it counted for the last time, and its last number is smaller.
    AnEndTakesTimeBack => ["carrick-guest-nt life::tests::a_thread_never_loses_time_that_was_told" says "nothing is taken back"];
    /// A thread has ended, and nobody can say when.
    AnEndedThreadStillRuns => ["carrick-nt a_threads_times_are_its_own" says "it has ended"];
    /// A program asks for the number of one in another container, and hears that somebody has it.
    AnotherSessionsProgramIsRefused => ["carrick-nt a_program_of_another_container_isnt_there" says "somebody has the number"];
    /// A program finds nobody by a number that is a little larger than another program's.
    EveryBitOfANumberCounts => ["carrick-nt a_program_opens_each_one_of_its_container" says "the lowest bits don't count"];
    /// A program asks who has started it, and hears that nobody in the machine has.
    EveryProgramComesFromOutside => ["carrick-nt a_program_opens_each_one_of_its_container" says "who has started it"];
    /// A program is over, and another one still finds it by its number.
    AnEndedProgramIsFound => ["carrick-nt a_program_opens_each_one_of_its_container" says "it's over"];
    /// Whoever has a handle of a thread only to change it asks how urgent the thread is.
    EveryHandleAsksAThread => ["carrick-nt what_node_asks_next_is_as_on_windows" says "it isn't as on Windows"];
    /// Whoever has a handle of a thread only to look at it changes how urgent the thread is.
    EveryHandleSetsAThread => ["carrick-nt what_node_asks_next_is_as_on_windows" says "it isn't as on Windows"];
    /// A program names a wrong priority and a wrong handle, and hears of the priority.
    ThePriorityIsLookedAtFirst => ["carrick-nt what_node_asks_next_is_as_on_windows" says "it isn't as on Windows"];
    /// A program says how urgent another thread is, and gets that itself.
    APriorityGoesToTheAsker => ["carrick-nt what_node_asks_next_is_as_on_windows" says "it isn't as on Windows"];
    /// Whoever may only ask about a program hears where its libraries lie.
    EveryHandleListsLibraries => ["carrick-nt what_node_asks_next_is_as_on_windows" says "it isn't as on Windows"];
    /// A program asks for the libraries of another one, and gets its own.
    EveryProgramHasTheAskersLibraries => ["carrick-nt a_program_sees_only_its_own_libraries" says "its child's list"];
    /// A volume says that all of it is free, and nobody can write there.
    AVolumeHasRoom => ["carrick-nt a_volume_is_as_large_as_its_files" says "something is free"];
    /// A path is written although it doesn't fit.
    APathNeedsNoRoom => ["carrick-nt a_path_has_the_names_that_are_there" says "a letter too little"];
    /// A file's name is taken from the beginning of its folder's list.
    AFileHasTheFirstName => ["carrick-nt a_path_has_the_names_that_are_there" says "the second file"];
    /// A path through many folders is written without a pause.
    ALongWayUpIsOneStep => ["carrick-guest-nt files::tests::a_long_way_up_can_be_left" says "all names are there, and nobody wants them"];
    /// A program has room for more processors than there are, and hears of so many.
    ThereAreAsManyProcessorsAsRoom => ["carrick-nt a_program_hears_of_each_processor" says "room for one more"];
    /// A program asks what nobody has written yet, and hears that there is no such question.
    WhatIsMissingIsNobodys => ["carrick-nt a_class_of_the_system_has_an_answer_or_a_reason" says "all programs"];
    /// A program has room for a processor and a byte, and that is no mistake.
    APartOfAProcessorIsNoMistake => ["carrick-nt a_program_hears_of_each_processor" says "a byte more"];
    /// Two come to one free pipe. Each looks first, and takes it in another hold.
    TwoComeToOnePipe => ["carrick-guest-nt pipe_names::model::two_come_to_one_free_pipe" says "two have come to one pipe"];
    /// A server goes, and its ends are closed while others can still come to its pipe.
    APipeGoesBeforeItsName => ["carrick-guest-nt pipe_names::model::one_comes_while_a_server_goes" says "a free pipe has no server"];
    /// The last pipe of a name goes, and the name goes in another hold. A new pipe that has come to it in between can't be found any more.
    APipesNameGoesLater => ["carrick-guest-nt pipe_names::model::a_name_goes_while_somebody_makes_it" says "nobody finds the new one"];
    /// Whoever comes takes a pipe, and then finds that there is no room for a handle.
    WhoeverComesLooksForRoomLast => ["carrick-guest-nt pipe_names::model::who_has_no_room_takes_nothing" says "who has no room has"];
    /// Every pipe of a name is taken, and somebody comes in the wrong direction. They only hear that none is free, and try again.
    AFullNameHidesAWrongDirection => ["carrick-guest-nt pipe_names::model::who_may_make_and_who_may_come" says "it's the wrong way too"];
    /// The server's last handle goes while a call waits at the door, and the call takes that for somebody who has come.
    ADoorThatClosesIsAYes => ["carrick-guest-nt pipe_names::model::a_server_goes_beside_its_own_wait" says "somebody has come to a server that went"];
    /// Somebody has come and gone, and the server waits. It hears that they are still there.
    OnlyTheDoorIsLookedAt => ["carrick-guest-nt pipe_names::model::who_has_come_and_gone_is_no_longer_there" says "nobody is there"];
    /// Whoever comes only to read may write too.
    EverySideMayReadAndWrite => ["carrick-guest-nt pipe_names::tests::a_pipe_has_a_name" says "who may write"];
    /// A server reads before anybody has come, and nobody tells it that there is nobody.
    AServerNeedsNobody => ["carrick-guest-nt pipe_names::tests::a_pipe_has_a_name" says "somebody comes before anybody has"];
    /// A call that waits at the door has the server too, so nobody hears that its last handle has gone.
    ACallKeepsItsServer => ["carrick-guest-nt pipe_names::tests::a_servers_last_handle_goes_beside_its_wait" says "nobody tells the call"];
    /// Somebody waits for a name, and a new pipe of it wakes nobody.
    ANewPipeTellsNobody => ["carrick-guest-nt pipe_names::model::a_new_pipe_wakes_who_waits_for_the_name" says "deadlock"];
    /// Somebody waits for a name, and its last server goes without a word.
    TheLastServerTellsNobody => ["carrick-guest-nt pipe_names::model::a_name_goes_and_comes_while_many_wait" says "deadlock"];
    /// A name goes and comes again with the same letters, and whoever has waited for the old one takes it for the same.
    WhoeverWaitsTakesAnyName => ["carrick-guest-nt pipe_names::model::a_name_goes_and_comes_while_many_wait" says "that is another name"];
    /// More threads wait for a name than wake in one hold, and nobody wakes the others.
    TheNewsStopsWithTheFirst => ["carrick-guest-nt pipe_names::model::all_who_wait_hear_of_one_pipe" says "deadlock"];
    /// A thread looks whether a pipe is free, and only then how much news there was. It sleeps although one has come in between.
    TheListIsAskedBeforeTheNews => ["carrick-guest-nt pipe_names::model::a_new_pipe_wakes_who_waits_for_the_name" says "deadlock"];
    /// Somebody has come and was killed, and the server doesn't hear that they came.
    TheDoorStaysOpen => ["carrick-guest-nt pipe_names::model::who_is_killed_has_come" says "nobody tells the server",
        "carrick-guest-nt pipe_names::tests::a_pipe_has_a_name" says "the server hears nothing"];
    /// The first server of a name says how many there may be, and nobody counts.
    ANameHasNoLimit => ["carrick-guest-nt pipe_names::model::who_may_make_and_who_may_come" says "a third of two"];
    /// Somebody wants to be the first with a name, and gets it although another one has it.
    NobodyHasToBeTheFirst => ["carrick-guest-nt pipe_names::model::who_may_make_and_who_may_come" says "a second first one"];
    /// The server only reads, and whoever comes wants to read too, and may.
    AnybodyMayComeEitherWay => ["carrick-guest-nt pipe_names::model::who_may_make_and_who_may_come" says "the wrong way"];
    /// A program opens a pipe in other letters than its server has written, and finds none.
    APipesNameKeepsItsLetters => ["carrick-guest-nt pipe_names::tests::a_pipe_has_a_name" says "in other letters"];
    /// A program asks who has come to a pipe, and hears who has made it.
    TheTwoProgramsChangePlaces => ["carrick-nt a_side_tells_its_program_and_its_name" says "who has come, and who made it"];
    /// Somebody has written bytes that nobody has read yet, and the writer hears that all of the room is free.
    APipeIsAlwaysEmpty => ["carrick-nt both_sides_read_and_write" says "what each side says of the pipe"];
    /// The name of a pipe doesn't fit into a program's room, and nobody says that some of it is missing.
    ACutPipesNameLooksWhole => ["carrick-nt a_side_tells_its_program_and_its_name" says "some of the name is missing"];
    /// Both directions of a pipe belong to one handle, and nobody can cancel a write there.
    ASideIsOneEnd => ["carrick-nt a_side_that_waits_is_cancelled" says "somebody waits for ever"];
    /// A cancel marks a read, and then there is no memory for the write of the same side. It gives up, and nobody has told the reader.
    AReadIsMarkedBeforeThereIsRoom => ["carrick-guest-nt pipes::tests::a_cancel_without_memory_marks_nothing" says "a read is marked, and nobody tells its thread"];
    /// A program is to begin suspended, and it runs at once.
    ASuspendedProgramRuns => ["carrick-nt a_program_can_come_suspended" says "how often it was suspended"];
    /// Every handle says that it goes along to a new program, whatever its mark is.
    EveryHandleSaysItIsMarked => ["carrick-nt which_handles_are_marked_is_as_on_windows" says "pipe_handles.exe isn't as on Windows"];
    /// A cancel has the server's object for as long as it waits, so nobody hears that the last handle has gone.
    ACancelKeepsItsObject => ["carrick-nt a_cancel_that_waits_keeps_no_side" says "the other side doesn't hear that the server has gone"];
    /// A cancel waits until the read of a side has ended, and only then tells the thread that writes there.
    ACancelTellsOnlyTheFirst => ["carrick-guest-nt pipes::tests::a_cancel_tells_both_before_it_waits" says "the thread that writes hears nothing while the other stands still"];
    /// A job is closed, and has given its list away. Somebody who has it in hand still puts a program in, and nobody ever tells that one.
    AClosedJobTakesPrograms => ["carrick-guest-nt jobs::tests::whatever_comes_first" says "a program is in a job that has told everybody"];
    /// A program ends while somebody puts it into a job. It has looked for its jobs already, and nobody takes it out.
    AnEndedProgramStaysInItsJob => ["carrick-guest-nt jobs::tests::whatever_comes_first" says "an ended program is in a job"];
    /// A job closes while somebody puts a program into it. The program keeps the job in its list, and its record, for as long as it runs.
    AClosedJobStaysInAList => ["carrick-guest-nt jobs::tests::whatever_comes_first" says "a closed job is in a program's list"];
    /// A job tells all of its programs in one stretch, however many there are.
    AJobTellsAllAtOnce => ["carrick-guest-nt jobs::tests::a_job_tells_a_stretch_at_a_time" says "in one stretch"];
    /// A job closes before its new program has begun, and that one runs for ever.
    WhoeverBeginsHearsNothing => ["carrick-guest-nt jobs::tests::whatever_comes_first" says "nobody has told it"];
    /// The last handle of a job goes, and its programs run on.
    TheLastHandleTellsNobody => ["carrick-nt a_job_ends_its_programs_with_its_last_handle" says "what ended it"];
    /// A job has a second handle, and closes with the first.
    ASecondHandleOfAJobCountsForNobody => ["carrick-nt a_job_ends_its_programs_with_its_last_handle" says "a job has another handle"];
    /// A program has ended, and is still in its jobs.
    AnEndedProgramKeepsItsJobs => ["carrick-nt a_job_ends_its_programs_with_its_last_handle" says "an ended program is in a job"];
    /// A program in a job starts another one, and that one stays out.
    AChildStaysOutOfItsMakersJob => ["carrick-nt a_new_program_is_in_its_makers_jobs" says "whether it's in its maker's job"];
    /// A program is in a job, and whoever puts it in once more hears no.
    NobodyGoesIntoAJobTwice => ["carrick-nt jobs_are_as_on_windows" says "what Windows says of jobs"];
    /// Whoever has any handle of a program can put it into a job, and end it with that.
    AnyHandlePutsAProgramIn => ["carrick-nt who_can_be_put_into_a_job" says "a handle with few rights"];
    /// A program sets a limit that we don't have, and hears that all is well.
    ALimitIsLeftOut => ["carrick-nt which_limits_a_job_takes" says "a limit that isn't there"];
    /// A program makes jobs until the kernel has no memory left.
    AJobCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many jobs fit"];
    /// A program goes into one job after the other, and nobody counts that.
    AnEntryOfAJobCountsForNobody => ["carrick-nt a_programs_place_in_a_job_has_a_limit" says "so much is left beside the jobs"];
    /// The hidden thread tells an end, and the call says yes to the same one.
    ACallTellsItOnceMore => ["carrick-guest-nt going_on::model::an_end_beside_its_call_is_told_once" says "it's told twice"];
    /// The hidden thread leaves an end to its call, and that never comes back.
    AnEndWaitsForItsCall => ["carrick-guest-nt going_on::model::an_end_needs_nobody_to_come_back" says "the end waits for its call"];
    /// Somebody cancels a read in its call's first try. The call says so, and whoever waits for the packet waits for ever.
    ACancelledCallTellsNobody => ["carrick-guest-nt going_on::model::a_cancel_beside_the_first_try_is_told" says "who cancels waits for a packet"];
    /// A call says no, and a packet comes too.
    ANoBringsAPacket => ["carrick-guest-nt going_on::model::a_no_is_told_by_the_call_alone" says "a packet, and the call says no"];
    /// A call says no, and the place that its packet would have had is never free again.
    ANoKeepsItsPlace => ["carrick-guest-nt going_on::model::a_no_is_told_by_the_call_alone" says "a place stays counted"];
    /// A side brings no packet for a yes in the call, and one comes.
    AYesBringsAPacketAllTheSame => ["carrick-guest-nt going_on::model::a_mode_is_about_a_yes_in_the_call" says "after a yes in the call"];
    /// A side brings no packet for a yes in the call, and none comes for a read that went on.
    NoPacketComesAfterTheCall => ["carrick-guest-nt going_on::model::a_mode_is_about_a_yes_in_the_call" says "after a call that went on"];
    /// A port is closed, and the packet that comes too late counts for ever.
    AClosedPortKeepsAPlace => ["carrick-guest-nt going_on::model::a_port_goes_beside_an_end" says "a place stays counted"];
    /// A program hears that a read is over, and the list still has it.
    AnOperationLeavesAfterItsEvent => ["carrick-guest-nt going_on::model::a_cancel_beside_an_end" says "an operation is left in the list"];
    /// Whoever cancels all goes on for as long as another thread begins new ones.
    ACancelGoesOnToTheNewest => ["carrick-guest-nt going_on::model::a_cancel_of_all_comes_to_its_end" says "a cancel that never comes to its end"];
    /// A program is told by its event that a read is over, and the record still says that it goes on.
    AnEventComesWithoutItsStatus => ["carrick-nt reads_in_line_end_as_on_windows" says "isn't as on Windows"];
    /// A program sees that a read is done, and the count isn't there yet.
    TheStatusComesBeforeTheCount => ["carrick-guest-nt going_on::model::a_status_has_its_count" says "the count comes after its status"];
    /// A program ends, and what it had begun stays in the list.
    AnOperationStaysInItsList => ["carrick-guest-nt going_on::model::a_program_ends_with_reads_that_wait" says "an operation is left in the list"];
    /// A program gives two reads the same record, and nobody finds the first one any more.
    ASecondOneTakesItsRecord => ["carrick-guest-nt going_on::model::two_reads_have_one_record" says "nobody finds one of the two"];
    /// A side of a pipe has a port, and another one takes its place.
    ASecondPortTakesOver => ["carrick-nt what_an_operation_refuses" says "what the calls say"];
    /// An operation is a record like any other, and nobody counts it.
    AnOperationCountsForNobody => ["carrick-nt operations_that_go_on_have_a_limit" says "one more has begun"];
    /// An operation has ended, and its record still counts.
    AnOperationThatEndedCounts => ["carrick-nt operations_that_go_on_have_a_limit" says "there is room again"];
    /// `CancelIo` is for what this thread has begun, and it cancels all.
    CancelIoIsForAllThreads => ["carrick-nt operations_are_cancelled_as_on_windows" says "it isn't as on Windows"];
    /// An operation takes bytes out of a pipe, and a writer that waits in its call never hears that they have gone.
    AnOperationIsNoNewsForACall => ["carrick-nt an_operation_counts_for_calls_that_wait" says "somebody waits for ever"];
    /// A program ends whose read has just taken bytes out of a pipe, and a writer of another program waits for good, because nobody has told it.
    ALostReadIsForgotten => ["carrick-guest-nt pipes::tests::a_write_outlasts_a_reader_that_dies" says "a write waits for bytes that are read"];
    /// A flush is over as soon as a write would be, and as much is left as the pipe has room for.
    AFlushGoesByTheSize => ["carrick-guest-nt pipes::model::every_order_with_a_flush_or_a_signpost" says "a flush is over too early"];
    /// A flush counts what has been read, and not what is there. Bytes of a program that has ended were read, and its own are still in the pipe.
    AFlushGoesByOurNumbers => ["carrick-guest-nt pipes::model::every_order_with_a_flush_or_a_signpost" says "a flush is over too early"];
    /// The last bytes are read, and a flush that waits for that never hears of it.
    AReadTellsNoFlush => ["carrick-guest-nt pipes::model::every_order_with_a_flush_or_a_signpost" says "a flush waits for nothing"];
    /// The other side reads all just after the flush has counted, and goes. The flush says that bytes are lost.
    ALateReadIsNoNews => ["carrick-guest-nt pipes::model::every_order_with_a_flush_or_a_signpost" says "a flush says that bytes are lost, and all are read"];
    /// Somebody cancels what a thread does that is only in line. Another thread's call ends.
    ASignpostIsBelieved => ["carrick-guest-nt pipes::model::every_order_with_a_flush_or_a_signpost" says "a cancel by thread meets another thread's call"];
    /// A thread's read is cancelled, and it sleeps on, because nobody wakes it.
    ACancelByThreadTellsNobody => ["carrick-nt a_thread_is_cancelled_wherever_it_waits" says "somebody waits for ever"];
    /// Whoever has a handle of a thread only to look at it ends its reads.
    EveryHandleCancels => ["carrick-nt what_a_cancel_by_thread_refuses" says "what the calls say"];
    /// Two open one file and share it with nobody. Each looks first, and has it in another hold.
    TheLookIsNotTheEntry => ["carrick-nt two_who_share_nothing_never_both_have_a_file" says "both have the file, or nobody"];
    /// A handle of an open file is copied, and the file is closed with the first of the two.
    ASecondHandleOfAFileCountsForNobody => ["carrick-nt a_file_is_open_until_its_last_handle_goes" says "its copy is there"];
    /// The last handle goes while a read is under way, and the file counts as open until that has ended.
    TheLastUseClosesAFile => ["carrick-guest-nt files::tests::a_read_keeps_nobody_away" says "a read that is under way keeps the file"];
    /// A file has two names, and whoever comes by the second one finds nobody.
    AnOpenIsKnownByItsName => ["carrick-nt two_names_are_one_file" says "by its other name"];
    /// A program is killed, and its files count as open for as long as others run.
    AKilledProgramHasItsFilesOpen => ["carrick-nt whoever_goes_leaves_no_file_open" says "one still counts as open"];
    /// A program finds the empty folder of the image, and not the one in memory.
    TheImagesFolderIsFound => ["carrick-nt a_full_folder_takes_no_more" says "the first"];
    /// The way up from a file ends in the folder in memory, which has no name there.
    AFolderInMemoryHasNoName => ["carrick-nt names_stay_as_they_were_made" says "path 0"];
    /// A file in memory has a number that a file of the image has too.
    TwoFilesHaveOneNumber => ["carrick-nt each_file_has_a_number_of_its_own" says "two files have one number"];
    /// The folder of the first container is there for all others.
    AllContainersHaveOneFolder => ["carrick-nt two_containers_have_a_folder_each" says "it finds what somebody else has made"];
    /// A program still holds the folder in memory when its last thread has gone.
    AFolderGoesWithoutAThread => ["carrick-nt nobody_comes_between_a_new_file_and_its_maker" says "no thread is behind it"];
    /// Nobody counts the files in a folder in memory.
    AFolderInMemoryHasNoEnd => ["carrick-nt a_full_folder_takes_no_more" says "one more"];
    /// Nobody counts the bytes in a folder in memory.
    BytesInMemoryHaveNoEnd => ["carrick-nt a_full_disk_takes_what_has_room" says "two of three pages"];
    /// A handle stays where it is, however much it writes.
    AWriteMovesNoHandle => ["carrick-nt what_is_written_is_there" says "all of it"];
    /// A program hears of its end as it gives a page to its write. What came before is in the file, and the handle stays before that. So whoever else has it writes over those bytes.
    WhoeverEndsMovesNoHandle => ["carrick-guest-nt files::made::tests::a_write_that_ends_at_its_own_bytes_leaves_the_place_behind_them" says "two pages were in, and this one is behind them"];
    /// Nobody looks at a program's bytes before a write. Those that are there go in.
    AWriteTakesWhatIsThere => ["carrick-nt half_a_buffer_changes_no_file" says "as before"];
    /// A program opens a file to read it, and empties it with that. It counts as a reader meanwhile, so nobody hears that somebody writes.
    WhoeverEmptiesOnlyReads => ["carrick-nt who_empties_a_file_writes_to_it" says "and shares no writing"];
    /// A program ends before the file is empty that it has opened for that. The file counts as open for good.
    AFileThatStaysFullStaysOpen => ["carrick-guest-nt files::made::tests::a_file_that_isnt_emptied_is_closed" says "nobody has it open any more"];
    /// A write looks where the handle is, writes, and moves the handle after that. Another thread writes to the same place meanwhile.
    APlaceIsReadAndThenWritten => ["carrick-nt files_are_written_as_on_windows_by_two_cpus" says "isn't as on Windows"];
    /// A new file has none of the marks that its maker says.
    ANewFileForgetsItsMarks => ["carrick-nt a_new_file_has_the_marks_that_somebody_says" says "read-only"];
    /// A handle has set when the file was last written to, and writes to it. The time is lost.
    AWriteForgetsWhatIsSet => ["carrick-nt times_and_marks_are_as_somebody_says" says "this handle leaves it alone"];
    /// A handle says that a name goes, and whoever wants a new one hears that there is one already.
    ANameThatGoesIsLikeAnyOther => ["carrick-nt files_go_as_on_windows" says "isn't as on Windows"];
    /// A handle gives its file another name after the file has gone into another folder. The name is made in the old one, and the file goes back.
    AFileGoesBackToItsOldFolder => ["carrick-nt a_file_is_called_something_else_beside_its_old_name" says "it isn't there any more"];
    /// A file whose only name goes still has one, for whoever asks.
    ANameThatGoesStillCounts => ["carrick-nt files_go_as_on_windows" says "isn't as on Windows"];
    /// The last handle goes, and the name stays in its folder.
    ACloseTakesNoName => ["carrick-nt files_go_as_on_windows" says "isn't as on Windows"];
    /// A new file is there, and its maker has it open only in a hold after that.
    ANewFileIsOpenLater => ["carrick-nt nobody_comes_between_a_new_file_and_its_maker" says "somebody has the file before its maker"];
    /// Whoever asks when a file was last read hears when it was last written to.
    AFileIsReadAsItIsWritten => ["carrick-nt each_time_is_its_own" says "answer 0"];
    /// A socket is closed in the middle of its bind, and the port stays taken for ever.
    NobodyLooksForAClose => [
        "carrick-guest-nt sockets::model::a_close_in_the_middle_of_a_bind" says "a closed socket has a port",
        "carrick-guest-nt sockets::model::a_close_beside_a_listen_that_comes_to_nothing" says "a closed socket has a port",
        "carrick-guest-nt sockets::tests::a_close_while_the_port_is_taken" says "a closed socket is bound"];
    /// Two threads bind one socket, and it has two addresses. Or one connects it, and the other one makes it listen.
    NobodyHasASocketsTurn => [
        "carrick-guest-nt sockets::model::two_binds_of_one_socket" says "a socket has two addresses",
        "carrick-guest-nt sockets::model::a_listen_beside_a_connect" says "a socket that connects is something else"];
    /// A program closes one of two handles of a server, and somebody else gets the port.
    TheFirstCloseFreesAPort => [
        "carrick-guest-nt sockets::model::a_copy_keeps_the_port" says "the other handle is there",
        "carrick-nt a_port_is_taken_until_the_last_handle_goes" says "a copy is there"];
    /// A program is ended, and nobody gets its port for as long as others run.
    AnEndedProgramKeepsItsPorts => ["carrick-nt an_ended_program_has_no_port" says "a socket has gone, and still has a port"];
    /// A function that is only for sockets closes a file.
    ASocketsCloseTakesAnything => ["carrick-nt what_sockets_refuse" says "an event is closed as a socket"];
    /// A server wants its port alone and together with others, and nobody says that it can't have both.
    ASocketHasTwoWishes => ["carrick-nt what_sockets_refuse" says "and together"];
    /// A program makes sockets without end, and none of them counts.
    ASocketCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many sockets fit"];
    /// The same for ports.
    ATakenPortCountsForNobody => ["carrick-nt a_taken_port_counts_too" says "so many bound sockets fit"];
    /// One thread binds a socket, and another one asks where it is. The socket says that it's bound, and has no address yet.
    ASocketIsBoundBeforeItHasAnAddress => ["carrick-guest-nt sockets::model::a_question_for_the_address_beside_a_bind" says "a socket with an address knows it"];
    /// A program listens, and wants a longer queue after that. Nobody hears it.
    ASecondListenChangesNothing => ["carrick-nt a_queue_has_a_length" says "a longer queue"];
    /// The last handle of a listener goes while another thread is in a call of it, and the port stays taken for as long as that takes.
    AClosedListenerIsLeft => ["carrick-guest-nt sockets::tests::a_closed_listener_has_no_port" says "a closed listener has its port"];
    /// The other side breaks off, and a program still reads what had come before.
    ABreakIsReadLater => ["carrick-nt how_a_connection_ends" says "a break while it reads"];
}
