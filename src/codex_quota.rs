//! One bounded HTTP request at a time; the coordinator continues to watch account
//! changes and freshness while that request is in flight. No work on the UI thread.
use crate::models::{CodexSnapshot, QuotaStatus};
use crate::poller;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::time::{Duration, Instant, SystemTime};

pub struct Control {
    stopped: AtomicBool,
    refresh: AtomicBool,
}

impl Control {
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }
    pub fn refresh(&self) {
        self.refresh.store(true, Ordering::Release);
    }
}

pub fn retry_delay(failures: u32) -> Duration {
    Duration::from_secs(
        30u64
            .saturating_mul(
                1u64.checked_shl(failures.saturating_sub(1))
                    .unwrap_or(u64::MAX),
            )
            .min(300),
    )
}

pub fn spawn(
    config: impl Fn() -> Option<(bool, Duration)> + Send + 'static,
    publish: impl Fn(CodexSnapshot) + Send + 'static,
) -> Arc<Control> {
    spawn_with(
        config,
        publish,
        poller::read_codex_credentials,
        poller::fetch_codex_credentials,
        Duration::from_millis(500),
    )
}

fn spawn_with(
    config: impl Fn() -> Option<(bool, Duration)> + Send + 'static,
    publish: impl Fn(CodexSnapshot) + Send + 'static,
    credentials: impl Fn() -> Option<poller::CodexTokenData> + Send + 'static,
    fetch: impl Fn(&poller::CodexTokenData) -> Result<crate::models::UsageData, poller::PollError>
        + Send
        + Sync
        + 'static,
    tick: Duration,
) -> Arc<Control> {
    let control = Arc::new(Control {
        stopped: AtomicBool::new(false),
        refresh: AtomicBool::new(false),
    });
    let handle = control.clone();
    let fetch = Arc::new(fetch);
    std::thread::spawn(move || {
        let mut snapshot = CodexSnapshot::default();
        let mut pending: Option<(
            u64,
            mpsc::Receiver<Result<crate::models::UsageData, poller::PollError>>,
        )> = None;
        let mut next = Instant::now();
        let mut failures = 0u32;
        let mut enabled_before = false;
        let mut previous_interval = Duration::ZERO;
        while !handle.stopped.load(Ordering::Acquire) {
            let Some((enabled, configured_interval)) = config() else {
                break;
            };
            // Freshness is independent of the user-selected refresh interval.
            // Long intervals may legitimately display Stale until the next poll.
            let interval =
                configured_interval.clamp(Duration::from_secs(60), Duration::from_secs(3600));
            let creds = if enabled { credentials() } else { None };
            let identity = creds.as_ref().map(|c| c.identity());
            let mut changed = snapshot.observe_identity(identity);
            if changed || enabled != enabled_before || interval != previous_interval {
                next = Instant::now();
                failures = 0;
            }
            enabled_before = enabled;
            previous_interval = interval;
            if snapshot.expire(SystemTime::now()) {
                changed = true;
            }
            if let Some((generation, receiver)) = pending.take() {
                match receiver.try_recv() {
                    Ok(result) => {
                        if snapshot.apply(generation, result, SystemTime::now()) {
                            changed = true;
                            failures = if snapshot.error.is_some() {
                                failures.saturating_add(1)
                            } else {
                                0
                            };
                            next = Instant::now()
                                + if failures > 0 {
                                    retry_delay(failures)
                                } else {
                                    interval
                                };
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => pending = Some((generation, receiver)),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        changed |= snapshot.apply(
                            generation,
                            Err(poller::PollError::RequestFailed),
                            SystemTime::now(),
                        );
                        next = Instant::now() + retry_delay(1);
                    }
                }
            }
            if changed && !handle.stopped.load(Ordering::Acquire) {
                publish(snapshot.clone());
            }
            if handle.refresh.swap(false, Ordering::AcqRel) {
                next = Instant::now();
                if snapshot.identity.is_some() && snapshot.status == QuotaStatus::SignedOut {
                    snapshot.status = QuotaStatus::Loading;
                }
            }
            if enabled
                && pending.is_none()
                && Instant::now() >= next
                && !handle.stopped.load(Ordering::Acquire)
            {
                if let Some(creds) = creds {
                    // Auth rejection waits for a new credential generation (or a
                    // user refresh); it never launches codex exec to refresh auth.
                    if snapshot.status != QuotaStatus::SignedOut {
                        let (tx, rx) = mpsc::sync_channel(1);
                        pending = Some((snapshot.generation, rx));
                        let fetch = fetch.clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(fetch(&creds));
                        });
                    }
                }
            }
            std::thread::sleep(tick);
        }
        // Dropping the receiver cancels publication. A synchronous transport may
        // finish until its timeout; it owns no HWND and cannot publish after exit.
    });
    control
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{UsageData, UsageSection};
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn reconnect_refresh_recovers_without_restarting_or_switching_accounts() {
        let calls = Arc::new(AtomicUsize::new(0));
        let attempts = calls.clone();
        let (tx, rx) = mpsc::channel();
        let control = spawn_with(
            || Some((true, Duration::from_secs(60))),
            move |snapshot| {
                let _ = tx.send(snapshot);
            },
            || Some(poller::CodexTokenData::fixture("offline-account", None)),
            move |_| {
                if attempts.fetch_add(1, Ordering::AcqRel) == 0 {
                    Err(poller::PollError::NetworkUnavailable)
                } else {
                    Ok(UsageData {
                        codex_plan_type: Some("plus".into()),
                        session: UsageSection {
                            used_percent: Some(37.),
                            resets_at: None,
                        },
                        ..Default::default()
                    })
                }
            },
            Duration::from_millis(5),
        );
        let failed = loop {
            let s = rx.recv_timeout(Duration::from_secs(2)).unwrap();
            if s.status == QuotaStatus::Failed {
                break s;
            }
        };
        assert!(failed.usage.is_none());
        assert_eq!(calls.load(Ordering::Acquire), 1);
        control.refresh(); // Same path used by resume and explicit tray refresh.
        let restored = loop {
            let s = rx.recv_timeout(Duration::from_secs(2)).unwrap();
            if s.status == QuotaStatus::Ready {
                break s;
            }
        };
        control.stop();
        assert_eq!(restored.generation, failed.generation);
        assert_eq!(
            restored.fresh_usage().unwrap().session.remaining_percent(),
            Some(63.)
        );
        assert!(restored.error.is_none());
        assert_eq!(calls.load(Ordering::Acquire), 2);
    }

    #[test]
    fn bounded_backoff() {
        assert_eq!(retry_delay(1), Duration::from_secs(30));
        assert_eq!(retry_delay(2), Duration::from_secs(60));
        assert_eq!(retry_delay(99), Duration::from_secs(300));
    }

    #[test]
    fn slow_request_does_not_block_account_invalidation_and_late_result_is_discarded() {
        let active = Arc::new(AtomicUsize::new(0));
        let release = Arc::new(AtomicBool::new(false));
        let calls = Arc::new(AtomicUsize::new(0));
        let (started_tx, started_rx) = mpsc::channel();
        let (tx, rx) = mpsc::channel();
        let a = active.clone();
        let r = release.clone();
        let c = calls.clone();
        let control = spawn_with(
            || Some((true, Duration::from_secs(60))),
            move |snapshot| {
                let _ = tx.send(snapshot);
            },
            move || {
                Some(poller::CodexTokenData::fixture(
                    if a.load(Ordering::Acquire) == 0 {
                        "a"
                    } else {
                        "b"
                    },
                    None,
                ))
            },
            move |_| {
                let index = c.fetch_add(1, Ordering::AcqRel);
                if index == 0 {
                    started_tx.send(()).unwrap();
                    let deadline = Instant::now() + Duration::from_secs(3);
                    while !r.load(Ordering::Acquire) && Instant::now() < deadline {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                }
                Ok(UsageData {
                    codex_plan_type: Some("plus".into()),
                    session: UsageSection {
                        used_percent: Some(if index == 0 { 10. } else { 80. }),
                        resets_at: None,
                    },
                    weekly: UsageSection::default(),
                })
            },
            Duration::from_millis(5),
        );
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        active.store(1, Ordering::Release);
        let b = poller::CodexTokenData::fixture("b", None).identity();
        loop {
            let snapshot = rx.recv_timeout(Duration::from_secs(2)).unwrap();
            if snapshot.identity.as_ref() == Some(&b) {
                assert_eq!(snapshot.status, QuotaStatus::Loading);
                assert!(snapshot.usage.is_none());
                break;
            }
        }
        assert_eq!(calls.load(Ordering::Acquire), 1);
        release.store(true, Ordering::Release);
        loop {
            let snapshot = rx.recv_timeout(Duration::from_secs(2)).unwrap();
            if snapshot.status == QuotaStatus::Ready {
                assert_eq!(snapshot.identity, Some(b));
                assert_eq!(snapshot.usage.unwrap().session.used_percent, Some(80.));
                break;
            }
        }
        control.stop();
    }

    #[test]
    fn stop_discards_pending_network_result() {
        let (tx, rx) = mpsc::channel();
        let (start_tx, start_rx) = mpsc::channel();
        let release = Arc::new(AtomicBool::new(false));
        let gate = release.clone();
        let control = spawn_with(
            || Some((true, Duration::from_secs(60))),
            move |snapshot| {
                let _ = tx.send(snapshot);
            },
            || Some(poller::CodexTokenData::fixture("a", None)),
            move |_| {
                let _ = start_tx.send(());
                let deadline = Instant::now() + Duration::from_secs(3);
                while !gate.load(Ordering::Acquire) && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Ok(UsageData::default())
            },
            Duration::from_millis(5),
        );
        start_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap().status,
            QuotaStatus::Loading
        );
        control.stop();
        release.store(true, Ordering::Release);
        assert!(rx.recv_timeout(Duration::from_secs(2)).is_err());
    }
}
