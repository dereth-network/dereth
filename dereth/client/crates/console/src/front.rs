//! **The only unsafe code that lets another process take the front.** One user32 call.

#[link(name = "user32")]
extern "system" {
    fn AllowSetForegroundWindow(process: u32) -> i32;
}

pub fn allow_front(process: u32) -> bool {
    // SAFETY: the call takes a plain number and touches no memory of this process.
    unsafe { AllowSetForegroundWindow(process) != 0 }
}
