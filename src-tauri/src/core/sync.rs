//! Lock helpers with one poisoning policy for the whole app.
//!
//! A lock is poisoned when a thread panicked while holding it. Plico's shared state (key sets,
//! caches, pending queues) stays usable after such a panic, so every lock recovers the data,
//! clears the poison flag and logs once (with the caller's location) instead of panicking again. Panicking here would be worse: inside a
//! Windows hook callback (`extern "system"`) a panic aborts the whole process.

use std::panic::Location;
use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// [`Mutex::lock`] that recovers from poisoning.
pub trait LockExt<T> {
    fn lock_or_recover(&self) -> MutexGuard<'_, T>;
}

impl<T> LockExt<T> for Mutex<T> {
    #[track_caller]
    fn lock_or_recover(&self) -> MutexGuard<'_, T> {
        match self.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                let guard = poisoned.into_inner();
                self.clear_poison();
                log_recovery(Location::caller());
                guard
            }
        }
    }
}

/// [`RwLock::read`] / [`RwLock::write`] that recover from poisoning.
pub trait RwLockExt<T> {
    fn read_or_recover(&self) -> RwLockReadGuard<'_, T>;
    fn write_or_recover(&self) -> RwLockWriteGuard<'_, T>;
}

impl<T> RwLockExt<T> for RwLock<T> {
    #[track_caller]
    fn read_or_recover(&self) -> RwLockReadGuard<'_, T> {
        match self.read() {
            Ok(guard) => guard,
            Err(poisoned) => {
                let guard = poisoned.into_inner();
                self.clear_poison();
                log_recovery(Location::caller());
                guard
            }
        }
    }

    #[track_caller]
    fn write_or_recover(&self) -> RwLockWriteGuard<'_, T> {
        match self.write() {
            Ok(guard) => guard,
            Err(poisoned) => {
                let guard = poisoned.into_inner();
                self.clear_poison();
                log_recovery(Location::caller());
                guard
            }
        }
    }
}

fn log_recovery(caller: &Location<'_>) {
    log::warn!("recovered a lock poisoned by an earlier panic at {caller}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_poisoned_mutex_keeps_its_data() {
        let shared = Arc::new(Mutex::new(vec![1]));
        let clone = Arc::clone(&shared);
        let _ = std::thread::spawn(move || {
            let _guard = clone.lock().unwrap();
            panic!("poison the lock");
        })
        .join();

        assert!(shared.is_poisoned());
        shared.lock_or_recover().push(2);
        assert!(!shared.is_poisoned(), "recovery clears the poison flag");
        assert_eq!(*shared.lock_or_recover(), vec![1, 2]);
    }

    #[test]
    fn a_poisoned_rwlock_keeps_its_data() {
        let shared = Arc::new(RwLock::new(1));
        let clone = Arc::clone(&shared);
        let _ = std::thread::spawn(move || {
            let _guard = clone.write().unwrap();
            panic!("poison the lock");
        })
        .join();

        *shared.write_or_recover() += 1;
        assert_eq!(*shared.read_or_recover(), 2);
    }
}
