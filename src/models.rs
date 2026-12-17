use std::time::SystemTime;

#[derive(Clone, Debug, Default)]
pub struct UsageSection {
    /// Used percentage. None means absent/unsupported, never an implicit zero.
    pub used_percent: Option<f64>,
    pub resets_at: Option<SystemTime>,
}

impl UsageSection {
    pub fn remaining_percent(&self) -> Option<f64> {
        self.used_percent.map(|used| 100.0 - used)
    }
}

#[derive(Clone, Debug, Default)]
pub struct UsageData {
    /// Plan reported by the Codex usage source; cleared with account data.
    pub codex_plan_type: Option<String>,
    pub session: UsageSection,
    pub weekly: UsageSection,
}

impl UsageData {
    /// IntelliQ's display policy, independent of upstream entitlements. Keep the
    /// raw response intact, but only use a five-hour window on a confirmed tier.
    /// Both freshness checks and presentation must use the same windows.
    pub fn codex_windows(&self) -> [Option<&UsageSection>; 2] {
        let five_hour = self.codex_plan_type.as_deref().is_some_and(|plan| {
            ["free", "go", "plus", "edu_plus", "sci_plus"]
                .iter()
                .any(|tier| plan.trim().eq_ignore_ascii_case(tier))
        });
        [five_hour.then_some(&self.session), Some(&self.weekly)]
    }
}

#[derive(Clone, Debug, Default)]
pub struct AppUsageData {
    pub claude_code: Option<UsageData>,
    pub codex: Option<UsageData>,
    pub antigravity: Option<UsageData>,
}

/// This adapter is an undocumented ChatGPT backend, not a public API contract.
pub const CODEX_USAGE_SOURCE: &str = "chatgpt/backend-api/wham/usage (undocumented)";
pub const CODEX_STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuotaStatus {
    Loading,
    Ready,
    Unavailable,
    SignedOut,
    Failed,
    Stale,
}

#[derive(Clone, Debug)]
pub struct CodexSnapshot {
    pub source: &'static str,
    /// Opaque credential-generation digest, never the token/account ID itself.
    pub identity: Option<String>,
    pub usage: Option<UsageData>,
    pub last_success: Option<SystemTime>,
    pub error: Option<crate::poller::PollError>,
    pub status: QuotaStatus,
    pub generation: u64,
}

impl Default for CodexSnapshot {
    fn default() -> Self {
        Self {
            source: CODEX_USAGE_SOURCE,
            identity: None,
            usage: None,
            last_success: None,
            error: None,
            status: QuotaStatus::Loading,
            generation: 0,
        }
    }
}

impl CodexSnapshot {
    pub fn observe_identity(&mut self, identity: Option<String>) -> bool {
        if self.identity == identity && self.status != QuotaStatus::Loading {
            return false;
        }
        if self.identity == identity && identity.is_some() {
            return false;
        }
        self.generation = self.generation.wrapping_add(1);
        self.identity = identity;
        self.usage = None;
        self.last_success = None;
        self.error = None;
        self.status = if self.identity.is_some() {
            QuotaStatus::Loading
        } else {
            self.error = Some(crate::poller::PollError::NoCredentials);
            QuotaStatus::SignedOut
        };
        true
    }

    pub fn apply(
        &mut self,
        generation: u64,
        result: Result<UsageData, crate::poller::PollError>,
        now: SystemTime,
    ) -> bool {
        if generation != self.generation || self.identity.is_none() {
            return false;
        }
        match result {
            Ok(usage) => {
                self.status = if usage
                    .codex_windows()
                    .into_iter()
                    .flatten()
                    .any(|w| w.used_percent.is_some())
                {
                    QuotaStatus::Ready
                } else {
                    QuotaStatus::Unavailable
                };
                self.usage = Some(usage);
                self.last_success = Some(now);
                self.error = None;
                self.expire(now);
            }
            Err(error) => {
                self.error = Some(error);
                if matches!(
                    error,
                    crate::poller::PollError::AuthRequired
                        | crate::poller::PollError::NoCredentials
                        | crate::poller::PollError::TokenExpired
                ) {
                    self.usage = None;
                    self.status = QuotaStatus::SignedOut;
                } else {
                    self.status = if self.usage.is_some() {
                        QuotaStatus::Stale
                    } else {
                        QuotaStatus::Failed
                    };
                }
            }
        }
        true
    }

    pub fn expire(&mut self, now: SystemTime) -> bool {
        if !matches!(self.status, QuotaStatus::Ready | QuotaStatus::Unavailable) {
            return false;
        }
        let aged = self.last_success.is_some_and(|last| {
            now.duration_since(last)
                .map_or(true, |age| age >= CODEX_STALE_AFTER)
        });
        let reset = self.usage.as_ref().is_some_and(|u| {
            u.codex_windows()
                .into_iter()
                .flatten()
                .any(|s| s.used_percent.is_some() && s.resets_at.is_some_and(|t| t <= now))
        });
        if aged || reset {
            self.status = QuotaStatus::Stale;
            true
        } else {
            false
        }
    }

    pub fn fresh_usage(&self) -> Option<&UsageData> {
        matches!(self.status, QuotaStatus::Ready | QuotaStatus::Unavailable)
            .then_some(self.usage.as_ref())
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poller::PollError;
    use std::time::{Duration, UNIX_EPOCH};

    fn data(used: f64) -> UsageData {
        UsageData {
            codex_plan_type: Some("plus".into()),
            session: UsageSection {
                used_percent: Some(used),
                resets_at: None,
            },
            weekly: UsageSection::default(),
        }
    }
    fn account() -> CodexSnapshot {
        let mut snapshot = CodexSnapshot::default();
        snapshot.observe_identity(Some("synthetic-account-a".into()));
        snapshot
    }

    #[test]
    fn hidden_session_never_invalidates_a_fresh_week_or_makes_an_empty_week_ready() {
        let mut snapshot = account();
        for plan in ["pro", "prolite", "promax", "enterprise", "unknown"] {
            let mut usage = data(100.);
            usage.codex_plan_type = Some(plan.into());
            usage.session.resets_at = Some(UNIX_EPOCH);
            snapshot.apply(snapshot.generation, Ok(usage.clone()), UNIX_EPOCH);
            assert_eq!(snapshot.status, QuotaStatus::Unavailable);
            usage.weekly = UsageSection {
                used_percent: Some(25.),
                resets_at: Some(UNIX_EPOCH + Duration::from_secs(60)),
            };
            snapshot.apply(snapshot.generation, Ok(usage), UNIX_EPOCH);
            assert_eq!(snapshot.status, QuotaStatus::Ready);
            assert!(!snapshot.expire(UNIX_EPOCH + Duration::from_secs(59)));
            assert!(snapshot.expire(UNIX_EPOCH + Duration::from_secs(60)));
        }
    }
    #[test]
    fn genuine_zero_and_hundred_are_distinct_from_absent() {
        assert_eq!(UsageSection::default().remaining_percent(), None);
        assert_eq!(data(0.).session.remaining_percent(), Some(100.));
        assert_eq!(data(100.).session.remaining_percent(), Some(0.));
        let mut snapshot = account();
        snapshot.apply(snapshot.generation, Ok(UsageData::default()), UNIX_EPOCH);
        assert_eq!(snapshot.status, QuotaStatus::Unavailable);
        assert_eq!(snapshot.last_success, Some(UNIX_EPOCH));
        assert_eq!(snapshot.source, CODEX_USAGE_SOURCE);
    }

    #[test]
    fn failure_keeps_last_success_but_never_exposes_cached_values_as_fresh() {
        let mut snapshot = account();
        snapshot.apply(
            snapshot.generation,
            Err(PollError::NetworkUnavailable),
            UNIX_EPOCH,
        );
        assert_eq!(snapshot.status, QuotaStatus::Failed);
        assert!(snapshot.usage.is_none());
        snapshot.apply(snapshot.generation, Ok(data(30.)), UNIX_EPOCH);
        snapshot.apply(
            snapshot.generation,
            Err(PollError::RateLimited),
            UNIX_EPOCH + Duration::from_secs(1),
        );
        assert_eq!(snapshot.status, QuotaStatus::Stale);
        assert_eq!(
            snapshot.usage.as_ref().unwrap().session.used_percent,
            Some(30.)
        );
        assert!(snapshot.fresh_usage().is_none());
        assert_eq!(snapshot.last_success, Some(UNIX_EPOCH));
        assert_eq!(snapshot.error, Some(PollError::RateLimited));
        snapshot.apply(
            snapshot.generation,
            Ok(data(40.)),
            UNIX_EPOCH + Duration::from_secs(2),
        );
        assert_eq!(snapshot.status, QuotaStatus::Ready);
        assert!(snapshot.error.is_none());
        assert_eq!(
            snapshot.last_success,
            Some(UNIX_EPOCH + Duration::from_secs(2))
        );
    }

    #[test]
    fn account_change_clears_cache_and_rejects_late_response_even_after_switch_back() {
        let mut snapshot = account();
        let old = snapshot.generation;
        snapshot.apply(old, Ok(data(15.)), UNIX_EPOCH);
        snapshot.observe_identity(Some("synthetic-account-b".into()));
        assert!(snapshot.usage.is_none());
        assert!(snapshot.last_success.is_none());
        assert!(!snapshot.apply(old, Ok(data(90.)), UNIX_EPOCH));
        snapshot.observe_identity(Some("synthetic-account-a".into()));
        assert!(!snapshot.apply(old, Ok(data(90.)), UNIX_EPOCH));
        assert_eq!(snapshot.status, QuotaStatus::Loading);
    }

    #[test]
    fn logout_and_auth_failure_hide_old_account_values() {
        let mut snapshot = account();
        snapshot.apply(snapshot.generation, Ok(data(15.)), UNIX_EPOCH);
        snapshot.apply(
            snapshot.generation,
            Err(PollError::AuthRequired),
            UNIX_EPOCH,
        );
        assert_eq!(snapshot.status, QuotaStatus::SignedOut);
        assert!(snapshot.usage.is_none());
        snapshot.observe_identity(None);
        assert_eq!(snapshot.status, QuotaStatus::SignedOut);
        assert!(snapshot.last_success.is_none());
        assert!(!snapshot.apply(snapshot.generation, Ok(data(50.)), UNIX_EPOCH));
    }

    #[test]
    fn freshness_expires_at_deadline_or_reset_without_a_network_error() {
        let mut snapshot = account();
        snapshot.apply(snapshot.generation, Ok(data(15.)), UNIX_EPOCH);
        assert!(!snapshot.expire(UNIX_EPOCH + CODEX_STALE_AFTER - Duration::from_secs(1)));
        assert!(snapshot.expire(UNIX_EPOCH + CODEX_STALE_AFTER));
        assert!(snapshot.fresh_usage().is_none());
        let mut usage = data(100.);
        usage.session.resets_at = Some(UNIX_EPOCH + Duration::from_secs(5));
        snapshot.apply(snapshot.generation, Ok(usage), UNIX_EPOCH);
        assert!(snapshot.expire(UNIX_EPOCH + Duration::from_secs(5)));
        assert_eq!(
            snapshot.usage.as_ref().unwrap().session.used_percent,
            Some(100.)
        );
    }
}
