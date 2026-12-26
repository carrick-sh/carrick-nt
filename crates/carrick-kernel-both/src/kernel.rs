//! What every kernel file has to say for itself, as in `carrick-kernel-linux`.
use carrick_cpu_x86::{X86, note};
use carrick_kernel::{panicked, run};
use carrick_kernel_both::{NAMES, add};
use carrick_wire::{BootRecord, CpuId, ElfNote};
use core::{
    panic::PanicInfo,
    ptr::{self, null_mut},
    sync::atomic::{AtomicPtr, Ordering::Relaxed},
};

static RECORD: AtomicPtr<BootRecord> = AtomicPtr::new(null_mut());

#[unsafe(no_mangle)]
fn kernel_main(record: &'static BootRecord, cpu: CpuId) -> ! {
    RECORD.store(ptr::from_ref(record).cast_mut(), Relaxed);
    run::<X86>(record, cpu, add)
}
#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    // SAFETY: `kernel_main` stored it first of all, and nobody writes to it.
    panicked::<X86>(unsafe { &*RECORD.load(Relaxed) }, info)
}
#[used]
#[unsafe(link_section = ".note.carrick")]
static NOTE: ElfNote = note(NAMES);
