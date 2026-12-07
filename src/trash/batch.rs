//! The mark of one operation on every path it moves to the trash.
//!
//! The undo reads the newest mark and brings back exactly its paths, so a
//! cleanup and a removal can share the Trash without mixing their files.

use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// The batch of one cleanup, shared by every path it moves.
static BATCH: OnceLock<Mutex<Option<u64>>> = OnceLock::new();

pub(crate) fn batch() -> &'static Mutex<Option<u64>> {
    BATCH.get_or_init(|| Mutex::new(None))
}

/// Mark the start of a cleanup. Every path moved until [`end_cleanup`] gets
/// the same batch, so the trash can undo that cleanup and nothing else. The
/// mark is the nanosecond clock, so two cleanups of the same second stay
/// two batches.
pub fn begin_cleanup() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|span| span.as_nanos() as u64)
        .unwrap_or(0);
    *batch().lock().unwrap() = Some(nanos);
}

/// Close the batch; a later cleanup gets a new mark.
pub fn end_cleanup() {
    *batch().lock().unwrap() = None;
}

/// One operation that may move paths to the trash, from its first command to
/// its last.
///
/// The value closes the batch when it is dropped, so an early return or a
/// panic cannot leave a half-open mark behind. The batch is global, so a
/// batch must only be opened at the outermost operation; a nested one would
/// split the paths of a single cleanup into two undos.
pub struct Batch(());

/// Open the batch of one operation.
pub fn begin_batch() -> Batch {
    begin_cleanup();
    Batch(())
}

impl Drop for Batch {
    fn drop(&mut self) {
        end_cleanup();
    }
}
