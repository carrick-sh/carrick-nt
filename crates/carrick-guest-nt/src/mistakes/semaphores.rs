//! What can go wrong in `semaphores`, and who notices.
carrick_wire::mistakes! {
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
}
