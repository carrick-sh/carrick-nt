//! Nothing here but what every kernel file has to say for itself.
use carrick_cpu_x86 as cpu;
use carrick_guest_linux::Linux;
use carrick_guest_nt::Nt;

carrick_kernel::kernel!(Linux, Nt);
