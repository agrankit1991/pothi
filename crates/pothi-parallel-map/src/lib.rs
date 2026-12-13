// SPDX-License-Identifier: MIT OR Apache-2.0

//! One piece of work done for every item of a list on all of the machine's
//! cores, so reading a large vault takes a fraction of the time one core
//! needs (D63): the index parses notes with it, and an encrypted vault
//! tells its entries' names with it. The standard library's scoped threads
//! do it; no thread outlives a call.

use std::num::NonZero;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// How many items a thread takes at a time: few enough that a folder of a
/// hundred sealed names or a run of large notes is shared out between the
/// cores, many enough that taking them costs nothing.
const SHARE: usize = 16;

/// What `work` gives for each of `items`, in their order, computed on as
/// many threads as the machine has cores. A short list is done on the
/// calling thread.
///
/// # Panics
///
/// When `work` panics, with its panic.
pub fn mapped<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = thread::available_parallelism().map_or(1, NonZero::get);
    mapped_on(threads, items, work)
}

/// [`mapped`] on at most `threads` threads.
fn mapped_on<T: Sync, R: Send>(
    threads: usize,
    items: &[T],
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let threads = threads.min(items.len().div_ceil(SHARE));
    if threads <= 1 {
        return items.iter().map(work).collect();
    }
    // Each thread takes the next share that no thread has taken, so a
    // thread that draws light items simply takes more of them.
    let next = AtomicUsize::new(0);
    let mut shares: Vec<(usize, Vec<R>)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let start = next.fetch_add(SHARE, Ordering::Relaxed);
                        let Some(share) = items.get(start..) else {
                            return done;
                        };
                        let share = &share[..share.len().min(SHARE)];
                        done.push((start, share.iter().map(&work).collect()));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| match worker.join() {
                Ok(done) => done,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    shares.sort_unstable_by_key(|(start, _)| *start);
    shares.into_iter().flat_map(|(_, share)| share).collect()
}

#[cfg(test)]
mod tests;
