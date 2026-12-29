# Who owns the words of a program's environment

`SetEnvironmentVariableW` changes them while other threads read them, and there is no lock. This page says why that is right. The code is in
`carrick-nt-user` (`environment.rs`), and `kernel32` only has the memory.

**Why no lock.** A thread can be ended anywhere, also in the middle of a read. It would take a lock with it, and nobody in the program could ask for a word
again.

**A list never changes.** Whoever sets a word makes a whole new list. One shared word of 64 bits (`Newest`) says two things in one step: which list counts, and how many threads are
reading that one now.

**Who owns a list**
- The first one came with the program. Nobody ever gives it back.
- A new one belongs to the thread that makes it, until `Newest` names it. If another thread was faster, its maker gives it back and begins again
  from the faster one's list. So no word is lost.
- The one that counts belongs to `Newest`.
- An older one belongs to those who still read it.

**Who gives it back.** Each list has a word of its own for the time after it has counted. Whoever makes a new list count adds the number of readers there, and each reader takes one away
when it's done, maybe before that number is there. So the word comes to 0 exactly once, when both have happened. Whoever brings it to 0 gives the memory back.

**Who waits for whom.** Nobody. A thread begins again only if another one has got further meanwhile.

**What can go wrong, and what notices it**

| What | What notices it |
|---|---|
| A list goes while somebody reads it, or it goes twice | the models with loom, `a_word_is_set_while_somebody_reads`, and `words_meet.exe` in our kernel |
| A list that has counted stays for ever | the models, the tests in `tests/environment.rs`, and `words_meet.exe` |
| A list that never counted stays, because another thread was faster | the model `two_threads_make_a_list_each`, and `two_set_a_word_at_the_same_time` |
| A list is longer than its block | `a_list_has_room_for_all_of_it`, and `words_meet.exe` |
| Two set a word at the same time, and one is lost | `two_threads_make_a_list_each`, `two_set_a_word_at_the_same_time` |
| A new list lies where an old one was, and a thread takes it for that one | It can't happen: a thread that compares the two still counts as a reader of the old one, so that memory isn't free yet |
| A thread is ended while it reads | Its list stays until the program ends. That is on the page of differences |
| A thread is ended while it sets a word, or the value's memory goes away while it's copied | Two lists can stay: the old one, and the new one that never counted. That is on the page of differences too |
| Two million threads are ended like that, all with the same list | The count stops at its highest number, and that list stays (`a_list_with_too_many_readers_stays`) |

**What it costs.** Each new word copies all of them. Nobody has measured a program that sets thousands.
