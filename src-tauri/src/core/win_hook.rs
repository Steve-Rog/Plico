//! Windows low-level hooks (`WH_KEYBOARD_LL`, `WH_MOUSE_LL`), each on its own message-loop
//! thread.
//!
//! A low-level hook runs its callback on the thread that installed it, and only while that thread
//! pumps messages. [`LlHook::start`] waits until the thread has installed the hook and reported
//! its id, so a [`LlHook::stop`] right after a start always reaches the thread, and two quick
//! starts never install the hook twice.

use std::ptr::null_mut;
use std::sync::mpsc;
use std::sync::Mutex;

use winapi::shared::minwindef::{LPARAM, LRESULT, WPARAM};
use winapi::um::processthreadsapi::GetCurrentThreadId;
use winapi::um::winuser::{
    GetMessageW, PeekMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, MSG,
    PM_NOREMOVE, WM_QUIT,
};

use crate::core::sync::LockExt;

/// A hook callback, as `SetWindowsHookExW` takes it.
pub type HookProc = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

/// One low-level hook and the thread that owns it. Meant for a `static`.
pub struct LlHook {
    name: &'static str,
    kind: i32,
    proc_: HookProc,
    /// Id of the current hook thread; `None` when stopped. Held across a whole start so starts
    /// and stops are serialized; a hook thread never takes it before it reports ready.
    thread_id: Mutex<Option<u32>>,
}

impl LlHook {
    /// `kind` is `WH_KEYBOARD_LL` or `WH_MOUSE_LL`; `name` is only for logs.
    pub const fn new(name: &'static str, kind: i32, proc_: HookProc) -> Self {
        Self {
            name,
            kind,
            proc_,
            thread_id: Mutex::new(None),
        }
    }

    /// Installs the hook on a new thread unless it already runs. Returns once the hook is
    /// installed (or failed to install). `on_exit` runs on the hook thread after the hook is
    /// removed, to reset state the callback keeps; it is skipped when a newer hook thread already
    /// took over, so an old thread never resets the new one's state.
    pub fn start(&'static self, on_exit: fn()) {
        let mut thread_id = self.thread_id.lock_or_recover();
        if thread_id.is_some() {
            return;
        }

        let (ready, installed) = mpsc::sync_channel(1);
        let spawned = std::thread::Builder::new()
            .name(format!("{}-hook", self.name))
            .spawn(move || self.run(ready, on_exit));
        if let Err(err) = spawned {
            log::error!("{} hook thread failed to start: {err}", self.name);
            return;
        }

        *thread_id = installed.recv().ok().flatten();
    }

    /// Removes the hook: the thread leaves its message loop, unhooks and runs `on_exit`.
    pub fn stop(&self) {
        let Some(thread_id) = self.thread_id.lock_or_recover().take() else {
            return;
        };

        // SAFETY: posting a message to a thread id has no memory-safety requirements; a thread
        // that already ended makes the call fail harmlessly.
        let posted = unsafe { PostThreadMessageW(thread_id, WM_QUIT, 0, 0) };
        if posted == 0 {
            log::error!("{} hook thread did not take WM_QUIT", self.name);
        }
    }

    /// Body of the hook thread.
    fn run(&self, ready: mpsc::SyncSender<Option<u32>>, on_exit: fn()) {
        // SAFETY: `proc_` is a valid hook callback for `kind` (low-level hooks need no module
        // handle and thread id 0); `msg` is a plain struct GetMessageW fills in; the hook is
        // removed on this same thread before it ends.
        let own_id = unsafe {
            let mut msg: MSG = std::mem::zeroed();
            // Creates this thread's message queue before the id is published, so a WM_QUIT
            // posted right after start() is not lost.
            PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);

            let hook = SetWindowsHookExW(self.kind, Some(self.proc_), null_mut(), 0);
            if hook.is_null() {
                log::error!("SetWindowsHookExW for the {} hook failed", self.name);
                let _ = ready.send(None);
                return;
            }

            let own_id = GetCurrentThreadId();
            let _ = ready.send(Some(own_id));

            // GetMessageW returns 0 on WM_QUIT (and -1 on error): the loop ends either way.
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {}

            UnhookWindowsHookEx(hook);
            own_id
        };

        let mut thread_id = self.thread_id.lock_or_recover();
        match *thread_id {
            // A newer thread runs: its state is not ours to reset.
            Some(current) if current != own_id => return,
            // The loop ended without stop() (GetMessageW error): let the next start() spawn anew.
            Some(_) => *thread_id = None,
            None => {}
        }
        drop(thread_id);

        on_exit();
    }
}
