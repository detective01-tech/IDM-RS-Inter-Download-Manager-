use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::time::{sleep, Duration, Instant};

/// Async token-bucket rate limiter supporting live updates and enabling/disabling.
#[derive(Clone)]
pub struct SpeedLimiter {
    enabled: Arc<AtomicBool>,
    limit_bps: Arc<AtomicU64>,
    state: Arc<Mutex<BucketState>>,
}

struct BucketState {
    tokens: f64,
    last_refill: Instant,
}

impl SpeedLimiter {
    pub fn new(enabled: bool, limit_kbps: u64) -> Self {
        let bps = limit_kbps.saturating_mul(1024);
        Self {
            enabled: Arc::new(AtomicBool::new(enabled)),
            limit_bps: Arc::new(AtomicU64::new(bps)),
            state: Arc::new(Mutex::new(BucketState {
                tokens: bps as f64,
                last_refill: Instant::now(),
            })),
        }
    }

    pub fn update(&self, enabled: bool, limit_kbps: u64) {
        self.enabled.store(enabled, Ordering::Relaxed);
        self.limit_bps
            .store(limit_kbps.saturating_mul(1024), Ordering::Relaxed);
    }

    #[cfg(test)]
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub fn limit_kbps(&self) -> u64 {
        self.limit_bps.load(Ordering::Relaxed) / 1024
    }

    /// Waits until `bytes` tokens are available if the limiter is enabled.
    pub async fn acquire(&self, bytes: usize) {
        if bytes == 0 || !self.enabled.load(Ordering::Relaxed) {
            return;
        }
        let rate = self.limit_bps.load(Ordering::Relaxed);
        if rate == 0 {
            return;
        }
        let rate_f = rate as f64;
        let needed = bytes as f64;

        loop {
            if !self.enabled.load(Ordering::Relaxed) {
                return;
            }
            let wait_dur = {
                let mut guard = self.state.lock().await;
                let now = Instant::now();
                let elapsed = now.duration_since(guard.last_refill).as_secs_f64();
                guard.last_refill = now;
                let capacity = (rate_f * 0.5).max(needed.min(rate_f));
                guard.tokens = (guard.tokens + elapsed * rate_f).min(capacity);

                if guard.tokens >= needed {
                    guard.tokens -= needed;
                    return;
                }
                let deficit = needed - guard.tokens;
                let secs = (deficit / rate_f).clamp(0.005, 0.25);
                Duration::from_secs_f64(secs)
            };
            sleep(wait_dur).await;
        }
    }
}
