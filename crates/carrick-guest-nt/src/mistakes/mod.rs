//! What can go wrong in this crate, and who notices. There is a list for each module that has a hook, with its name.
mod about;
mod budget;
mod children;
mod clock;
mod door;
mod exception;
mod files;
mod going_on;
mod handlers;
mod jobs;
mod life;
mod load;
mod memory;
mod mutexes;
mod nt;
mod objects;
mod open_names;
mod pipe_names;
mod pipes;
mod port;
mod programs;
mod reads;
mod regs;
mod semaphores;
mod shares;
mod sockets;
mod stops;
mod tables;
mod threads;
mod timers;
mod turns;
mod waits;
mod watches;
carrick_wire::mistakes_of!(
    about, budget, children, clock, door, exception, files, going_on, handlers, jobs, life, load,
    memory, mutexes, nt, objects, open_names, pipe_names, pipes, port, programs, reads, regs,
    semaphores, shares, sockets, stops, tables, threads, timers, turns, waits, watches,
);
