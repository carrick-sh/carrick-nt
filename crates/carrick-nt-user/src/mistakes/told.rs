//! What can go wrong in `told`, and who notices.
carrick_wire::mistakes! {
    /// A thread ends while another one gives a slot back, and the program's function gets the same value twice. A program would free it twice.
    TwoAreToldOneValue => ["carrick-nt-user told::model::a_value_is_told_once" says "a value is told so often"];
    /// A thread ends, and the slot's function finds nothing in the slot.
    ASlotIsEmptyInItsFunction => ["carrick-nt-user a_thread_tells_its_values" says "who is told what"];
    /// A slot goes back, and only the first thread's value in it is told.
    OnlyOneThreadIsTold => ["carrick-nt-user a_slot_tells_the_values_of_all" says "who is told what"];
    /// A slot's function sets the value again as its thread ends. It stays in the row, and the next thread that gets the row finds it.
    ARowKeepsWhatIsSetLate => ["carrick-nt-user a_thread_tells_its_values" says "who is told what"];
    /// A slot's function sets a slot whose function has run already, or one that this thread never had. The next thread finds it.
    AnEarlierSlotKeepsWhatIsSet => [
        "carrick-nt-user a_later_function_sets_an_earlier_slot" says "the next thread finds what a later function has set",
        "carrick-nt-user a_function_sets_a_slot_that_was_never_set" says "the next thread finds what was set behind the reach",
    ];
    /// A slot's function ends its thread, and the value isn't told again when the thread's end begins anew.
    AnUnfinishedValueIsLost => ["carrick-nt-user a_function_that_never_comes_back" says "who is told what"];
    /// A thread is gone that has ended itself in a slot's function, and its row still says that it's in there. Whoever gives the slot back waits for good, and the next thread finds the value.
    ADeadThreadIsInAFunction => [
        "carrick-nt-user told::model::nobody_waits_for_a_thread_that_is_gone" says "deadlock",
        "carrick-nt-user a_function_that_never_comes_back" says "the next thread finds the value of one that is gone",
    ];
    /// A thread takes its value before it says that it comes to the slot's function. Whoever gives the slot back between the two finds neither, and is back while the function runs.
    AFunctionBeginsInSecret => ["carrick-nt-user told::model::a_value_is_told_once" says "the function runs, and its slot is back already"];
    /// A thread leaves a slot's function and wakes nobody. Whoever gives the slot back sleeps for good.
    AFunctionIsLeftInSilence => ["carrick-nt-user told::model::a_value_is_told_once" says "deadlock"];
    /// Whoever gives a slot back sees that the function runs, and says in the row that it waits without looking whether that is still so.
    SomebodyWaitsWithoutALook => ["carrick-nt-user told::model::a_value_is_told_once" says "deadlock"];
    /// Whoever gives a slot back finds no value, and doesn't look whether its thread is in the function with it.
    AValueThatIsGoneIsForgotten => ["carrick-nt-user told::model::a_value_is_told_once" says "the function runs, and its slot is back already"];
    /// Whoever gives a slot back tells a value, and doesn't look whether another one is there by then.
    WhatIsSetMeanwhileIsForgotten => ["carrick-nt-user a_value_that_is_set_meanwhile_is_told_too" says "what the function hears"];
    /// A slot's function ends its thread while somebody waits for the slot. The thread comes out of the function for a moment before the value is told again, and the other one misses it.
    AnEndBeginsAnewUnseen => ["carrick-nt-user told::model::nobody_misses_a_function_that_begins_anew" says "the function runs, and its slot is back already"];
    /// A slot has come back, and whoever has waited for that sleeps on.
    ASlotComesBackInSilence => ["carrick-nt-user told::model::two_give_one_slot_back" says "deadlock"];
    /// Somebody waits until its slot has come back, and wakes for another reason, such as another slot. It's back too early.
    AnyWakeIsTheRightOne => ["carrick-nt-user told::model::another_slot_comes_back_meanwhile" says "it's back too early"];
    /// Somebody waits until its slot has come back. That was given out anew since, and is going back again, and it waits for that as well.
    ALaterReturnIsWaitedFor => ["carrick-nt-user told::model::the_same_slot_goes_back_again_meanwhile" says "deadlock"];
}
