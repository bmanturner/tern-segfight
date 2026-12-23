//! Seeded randomness, parallel work and where things are.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn ext() -> PathBuf {
    root().join("target/ext")
}

/// SplitMix64.
pub struct Random(u64);

impl Random {
    /// A stream of its own for each case, so that one case can be repeated without the others.
    pub fn new(seed: u64, case: usize) -> Random {
        let mut random = Random(seed ^ (case as u64).wrapping_mul(0xa076_1d64_78bd_642f));
        random.next();
        random
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in `low..=high`.
    pub fn within(&mut self, low: u32, high: u32) -> u32 {
        low + (self.next() % (u64::from(high - low) + 1)) as u32
    }

    pub fn chance(&mut self, percent: u32) -> bool {
        self.within(0, 99) < percent
    }

    pub fn pick<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.within(0, from.len() as u32 - 1) as usize]
    }

    pub fn choose<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.within(0, from.len() as u32 - 1) as usize]
    }
}

/// Does `work` for each case on every processor, each worker with a scratch folder of its own.
/// The results come back in order.
pub fn parallel<T: Send>(count: usize, work: impl Fn(&Path, usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let results = Mutex::new((0..count).map(|_| None).collect::<Vec<Option<T>>>());
    let scratch = root().join(format!("target/pmars-check/{}", std::process::id()));
    std::thread::scope(|scope| {
        for worker in 0..std::thread::available_parallelism().map_or(4, usize::from) {
            let (next, results, work, dir) =
                (&next, &results, &work, scratch.join(worker.to_string()));
            scope.spawn(move || {
                fs::create_dir_all(&dir).expect("target is writable");
                loop {
                    let case = next.fetch_add(1, Ordering::Relaxed);
                    if case >= count {
                        break;
                    }
                    let result = work(&dir, case);
                    results.lock().expect("no worker panicked")[case] = Some(result);
                }
            });
        }
    });
    let _ = fs::remove_dir_all(&scratch);
    let results = results.into_inner().expect("no worker panicked");
    results
        .into_iter()
        .map(|result| result.expect("every case ran"))
        .collect()
}
