//! The host's Cancel for the running command, seen at once inside the plugin.
//!
//! The runner hands notifications to the plugin between requests, so a plugin
//! busy in one long `dispatch` (a LISP evaluation) would see the Cancel only
//! after it finished. The V4 reader thread sets this flag the moment the
//! Cancel arrives; a long-running command polls [`requested`] and stops.

use std::sync::atomic::{AtomicBool, Ordering};

static REQUESTED: AtomicBool = AtomicBool::new(false);

/// The host asked the running command to stop.
pub fn requested() -> bool {
    REQUESTED.load(Ordering::Relaxed)
}

/// Read and clear: true once per Cancel.
pub fn take() -> bool {
    REQUESTED.swap(false, Ordering::Relaxed)
}

/// Forget an old Cancel (at the start of a new command).
pub fn clear() {
    REQUESTED.store(false, Ordering::Relaxed);
}

/// Called by the reader thread when a Cancel notification arrives.
pub fn request() {
    REQUESTED.store(true, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_reads_once() {
        clear();
        assert!(!requested());
        request();
        assert!(requested());
        assert!(take());
        assert!(!take());
    }
}
