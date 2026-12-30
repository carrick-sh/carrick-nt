//! All libraries that a program has: those from the start, and those that it loads while it runs.
//!
//! **The first ones never change and never go.** The late ones are in a table. Only whoever has the turn changes that ([`Lock`]), and everybody else reads it and counts. The rules are in
//! `carrick_nt_user::late`, with a model of every order. Here are the files, the memory and the calls.
//!
//! **A record's memory is never used again.** So whoever has found one may keep it, without a lock and without a count. What the library itself has in memory goes with it. The unwinder reads
//! that as code that the program has written itself: a byte that nobody can read means that there is no function.
//!
//! **Order:** the turn, then the heap, then our kernel. Nobody waits for the turn with anything else in hand.
//!
//! Who calls it: Node, for each addon (`uv_dlopen` in `deps/uv/src/win/dl.c`, Node v26.15.1).
use crate::{
    carrick_allocate, carrick_free, carrick_protect,
    heap::{carrick_heap_back, carrick_heap_take},
    own_data::{calls_in_a_frame, Turn, STAYED},
    threads::{images, our_parameters, slots},
    NtReadFile,
};
use carrick_nt_abi::{
    FunctionTable, GuestVa, Image, IoStatusBlock, LeftForLibraries, LoadedImage, NtHandle,
    NtStatus, Numbers, Reason, Rva, UnicodeString, Win32Error,
};
use carrick_nt_user::{
    in_folder, is_a_set,
    late::{
        down, fails, next, next_at_the_end, next_to_begin, pin, takes_over, up, Born, Count,
        Counted, For, Next, Stage, Table, Who,
    },
    means, socket_function, Called, Library, Shared64, Word, BEHIND_THE_SETS, SYSTEM_FOLDER,
};
use carrick_pe_loader::{
    count_exports, parse_named_libraries, ExportProvider, ImportError, ImportSymbolRef, Left,
    Limit, MappingPlan, PageProtection, PeError, PeHeaders, PeLoader, VirtualAddress, Wanted,
};
