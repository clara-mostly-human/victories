//! Which of a Mac's cores a search takes. The bots run at the highest class an ordinary process may ask for, which has the fast cores (`main`). A search that leaves these
//! to the bots beside it does fewer lines, and theirs stay as they were.

/// How much a search leaves to the others: 0 nothing; 1 it gets a fast core only while none of them wants that one, and is on a slow core otherwise; 2 it is on the slow
/// cores alone.
pub type Leaves = u32;

#[cfg(target_os = "macos")]
fn take(leaves: Leaves) {
    let class = match leaves {
        0 => libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE,
        1 => libc::qos_class_t::QOS_CLASS_UTILITY,
        _ => libc::qos_class_t::QOS_CLASS_BACKGROUND,
    };
    unsafe { libc::pthread_set_qos_class_self_np(class, 0); }
}

/// While it lives this thread leaves that much to the others.
pub struct Spare(());
/// None, and nothing changes, with 0.
pub fn spare(leaves: Leaves) -> Option<Spare> {
    if leaves == 0 { return None; }
    #[cfg(target_os = "macos")]
    take(leaves);
    Some(Spare(()))
}
impl Drop for Spare {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        take(0);
    }
}

/// The same for the two threads of the Neural Engine's queues that are opened from now on (`nine.m`). They mostly wait for the chip.
pub fn spare_helpers(leaves: Leaves) {
    #[cfg(gpusearch)]
    unsafe {
        extern "C" { fn gm_nine_spare(leaves: u32); }
        gm_nine_spare(leaves);
    }
    #[cfg(not(gpusearch))]
    let _ = leaves;
}
