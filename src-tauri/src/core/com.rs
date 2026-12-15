//! COM membership of the current thread.

use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

/// Joins this thread to COM for the guard's lifetime, unless it already is in an apartment. Every
/// COM object used under the guard must be released before it drops.
pub(crate) struct ComScope {
    joined: bool,
}

impl ComScope {
    pub(crate) fn enter() -> Self {
        // SAFETY: balanced in `drop` when it succeeds (S_OK or S_FALSE). A thread already in a
        // single-threaded apartment reports RPC_E_CHANGED_MODE and can use COM as it is.
        let joined = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();

        Self { joined }
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.joined {
            // SAFETY: matches the successful `CoInitializeEx` of `enter` on this thread.
            unsafe { CoUninitialize() };
        }
    }
}
