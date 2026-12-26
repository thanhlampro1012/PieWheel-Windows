//! Nhóm thread nền tái sử dụng với hàng đợi có giới hạn (0 crate ngoài).
//!
//! Thay vì `std::thread::spawn` mỗi lần mở vòng tròn (dễ rò rỉ OS thread nếu một app
//! treo UIA / COM hoặc người dùng mở liên tục), mọi tác vụ nền nhẹ đều chạy qua kênh
//! giới hạn cố định. Khi hàng đợi đầy, tác vụ mới bị bỏ qua an toàn thay vì chặn UI.

use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};

type Job = Box<dyn FnOnce() + Send + 'static>;

/// Nhóm worker cố định số lượng thread và độ dài hàng đợi.
pub struct WorkerPool {
    tx: SyncSender<Job>,
}

impl WorkerPool {
    pub fn new(name: &'static str, threads: usize, capacity: usize) -> Self {
        let threads = threads.max(1);
        let capacity = capacity.max(1);
        let (tx, rx) = mpsc::sync_channel::<Job>(capacity);
        let shared = Arc::new(Mutex::new(rx));
        for i in 0..threads {
            let rx = Arc::clone(&shared);
            let _ = std::thread::Builder::new()
                .name(format!("{name}-{i}"))
                .spawn(move || loop {
                    let job = {
                        let guard = rx.lock().unwrap_or_else(|e| e.into_inner());
                        guard.recv()
                    };
                    match job {
                        Ok(f) => f(),
                        Err(_) => break,
                    }
                });
        }
        Self { tx }
    }

    /// Đưa việc vào hàng đợi không chặn. Trả `false` nếu hàng đợi đang đầy.
    pub fn try_submit(&self, job: impl FnOnce() + Send + 'static) -> bool {
        self.tx.try_send(Box::new(job)).is_ok()
    }
}

/// Worker nhẹ cho tác vụ phụ (prewarm Island, cập nhật trạng thái foreground).
pub fn aux() -> &'static WorkerPool {
    static POOL: OnceLock<WorkerPool> = OnceLock::new();
    POOL.get_or_init(|| WorkerPool::new("pw-aux", 1, 8))
}

/// Worker cho truy vấn UIA / COM Explorer / OCR ghim ảnh (tối đa 2 thread để 1 app treo không chặn hết).
pub fn query() -> &'static WorkerPool {
    static POOL: OnceLock<WorkerPool> = OnceLock::new();
    POOL.get_or_init(|| WorkerPool::new("pw-query", 2, 8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn reuses_bounded_threads_across_many_jobs() {
        let pool = WorkerPool::new("pw-test-reuse", 2, 32);
        let ids = Arc::new(Mutex::new(HashSet::new()));
        let done = Arc::new(AtomicUsize::new(0));
        for _ in 0..24 {
            let ids = Arc::clone(&ids);
            let done = Arc::clone(&done);
            assert!(pool.try_submit(move || {
                ids.lock().unwrap().insert(std::thread::current().id());
                done.fetch_add(1, Ordering::Release);
            }));
        }
        for _ in 0..100 {
            if done.load(Ordering::Acquire) == 24 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(done.load(Ordering::Acquire), 24);
        assert!(ids.lock().unwrap().len() <= 2);
    }

    #[test]
    fn drops_excess_jobs_without_spawning_when_workers_hung() {
        let pool = WorkerPool::new("pw-test-full", 1, 2);
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let (started_tx, started_rx) = mpsc::channel::<()>();
        // Làm kẹt worker duy nhất (mô phỏng UIA provider treo).
        assert!(pool.try_submit(move || {
            let _ = started_tx.send(());
            let _ = release_rx.recv_timeout(Duration::from_secs(2));
        }));
        started_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        // Lấp đầy hàng đợi (capacity = 2).
        assert!(pool.try_submit(|| {}));
        assert!(pool.try_submit(|| {}));
        // Hàng đợi đầy → trả false ngay, không treo hay đẻ thêm OS thread.
        assert!(!pool.try_submit(|| {}));
        let _ = release_tx.send(());
    }
}
