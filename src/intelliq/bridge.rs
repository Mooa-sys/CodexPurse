//! Translate a production snapshot without inferring task state from quota health.
use super::model::{Data, Health, Quota, Task};
use crate::{models::QuotaStatus, production::View, task_events::Status};

fn task_state(status: Status) -> Task {
    match status {
        Status::Started => Task::Working,
        Status::PendingConfirmation => Task::Waiting,
        Status::Completed => Task::Done,
        Status::Failed => Task::Failed,
        Status::Unknown => Task::None,
    }
}

fn display_title<'a>(title: Option<&'a str>, fallback: &'a str) -> &'a str {
    // Session titles are already sanitized by the event reader. Bound the
    // borrowed text here too; the renderer adds an ellipsis to fit the column.
    let line = title
        .unwrap_or_default()
        .trim()
        .split(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback);
    let end = line.char_indices().nth(48).map_or(line.len(), |(i, _)| i);
    line[..end].trim_end()
}

pub fn live(view: &View) -> Data<'_> {
    let health = match view.quota_state {
        QuotaStatus::Ready | QuotaStatus::Unavailable => Health::Ready,
        QuotaStatus::Loading => Health::Loading,
        QuotaStatus::Failed => Health::Offline,
        QuotaStatus::SignedOut => Health::SignedOut,
        QuotaStatus::Stale => Health::Stale,
    };
    let quotas = view.rows.each_ref().map(|row| {
        if row.hidden {
            return Quota::Hidden;
        }
        let Some(value) = row.remaining.filter(|v| (0.0..=100.0).contains(v)) else {
            return Quota::Missing;
        };
        match view.quota_state {
            QuotaStatus::Ready => Quota::Fresh(value, &row.reset),
            QuotaStatus::Stale => Quota::Old(value, &view.sample_label),
            _ => Quota::Missing,
        }
    });
    let (task, title) = match &view.task {
        Some(t) if t.status != Status::Unknown => (
            task_state(t.status),
            display_title(t.title.as_deref(), &t.label),
        ),
        _ => (Task::None, view.event_status.as_str()),
    };
    Data {
        quotas,
        health,
        task,
        title,
        seen: task.result() && view.seen,
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::percentage;
    use super::*;
    use crate::{
        models::{CodexSnapshot, UsageData, UsageSection, CODEX_STALE_AFTER},
        poller::PollError,
        production::{self, Selection},
        task_events::Snapshot,
    };
    use std::time::SystemTime;

    fn snapshot(session: Option<f64>, weekly: Option<f64>, plan: Option<&str>) -> CodexSnapshot {
        let mut q = CodexSnapshot::default();
        q.observe_identity(Some("fixture".into()));
        let usage = UsageData {
            codex_plan_type: plan.map(str::to_owned),
            session: UsageSection {
                used_percent: session,
                resets_at: None,
            },
            weekly: UsageSection {
                used_percent: weekly,
                resets_at: None,
            },
        };
        q.apply(q.generation, Ok(usage), SystemTime::now());
        q
    }

    fn view(q: &CodexSnapshot) -> View {
        production::view(q, &Snapshot::default(), &mut Selection::new())
    }

    #[test]
    fn remaining_is_converted_once_and_only_real_zero_overrides_the_selection() {
        let v = view(&snapshot(Some(28.), Some(60.), Some("plus")));
        let data = live(&v);
        assert_eq!(data.quotas[0], Quota::Fresh(72., "重置时间未提供"));
        assert_eq!(data.quotas[1].percent(), Some(40.));
        assert!(data.switchable());
        assert_eq!(data.task, Task::None);
        assert!(!data.seen);

        let v = view(&snapshot(Some(99.9), Some(0.1), Some("plus")));
        let data = live(&v);
        assert_eq!(percentage(data.quotas[0].percent().unwrap()), "<1");
        assert_eq!(percentage(data.quotas[1].percent().unwrap()), ">99");
        assert_eq!(data.compact_index(true), 1);
        let v = view(&snapshot(Some(0.), Some(100.), Some("plus")));
        let data = live(&v);
        assert_eq!(percentage(data.quotas[0].percent().unwrap()), "100");
        assert_eq!(percentage(data.quotas[1].percent().unwrap()), "0");
        assert_eq!(data.compact_index(false), 1);
    }

    #[test]
    fn missing_or_invalid_windows_never_become_balances() {
        let v = view(&snapshot(None, Some(20.), Some("plus")));
        let data = live(&v);
        assert_eq!(data.quotas[0], Quota::Missing);
        assert_eq!(data.selected(false), 1);
        assert!(!data.switchable());
        for absent in [None, Some(-1.), Some(f64::NAN), Some(101.)] {
            let v = view(&snapshot(absent, None, Some("plus")));
            assert_eq!(live(&v).quotas, [Quota::Missing; 2]);
            assert_eq!(live(&v).health.label(), "未提供");
        }
    }

    #[test]
    fn expired_values_are_labeled_in_details_even_for_a_single_window() {
        for (session, weekly, expected) in [
            (None, Some(60.), "上次    周剩余 40%"),
            (Some(99.9), None, "上次    5 小时剩余 <1%"),
            (
                Some(28.),
                Some(60.),
                "上次    5 小时剩余 72%     ·     周剩余 40%",
            ),
        ] {
            let mut q = snapshot(session, weekly, Some("plus"));
            q.expire(q.last_success.unwrap() + CODEX_STALE_AFTER);
            let v = view(&q);
            let data = live(&v);
            assert_eq!(data.health, Health::Stale);
            assert!(data.quotas.iter().all(|q| q.percent().is_none()));
            let (at, summary) = data.history().unwrap();
            assert!(at.starts_with("上次更新于 "));
            assert_eq!(summary, expected);
        }
    }

    #[test]
    fn pro_never_substitutes_hidden_session_for_missing_or_stale_weekly_data() {
        for weekly in [None, Some(60.)] {
            let mut q = snapshot(Some(100.), weekly, Some("pro"));
            let v = view(&q);
            let data = live(&v);
            assert_eq!(data.quotas[0], Quota::Hidden);
            assert_eq!(data.compact_index(false), 1);
            assert_eq!(data.quotas[1].percent(), weekly.map(|_| 40.));
            assert!(!data.switchable());
            q.apply(
                q.generation,
                Err(PollError::NetworkUnavailable),
                SystemTime::now(),
            );
            let v = view(&q);
            assert_eq!(live(&v).health, Health::Stale);
            let stale = live(&v);
            assert_eq!(stale.quotas[0], Quota::Hidden);
            assert_eq!(
                stale.history().map(|(_, line)| line),
                weekly.map(|_| "上次    周剩余 40%".to_owned())
            );
        }
        let v = view(&snapshot(None, None, Some("pro")));
        assert_eq!(live(&v).quotas, [Quota::Hidden, Quota::Missing]);
    }

    #[test]
    fn only_confirmed_lower_plans_expose_a_five_hour_window() {
        for plan in ["free", "Go", " PLUS ", "edu_plus", "sci_plus"] {
            let v = view(&snapshot(Some(100.), Some(60.), Some(plan)));
            let data = live(&v);
            assert_eq!(data.quotas[0].percent(), Some(0.));
            assert!(data.switchable());
            assert_eq!(data.compact_index(true), 0);
        }
        for plan in [
            Some("pro"),
            Some("ProLite"),
            Some("promax"),
            Some("business"),
            Some("enterprise"),
            Some("edu_pro"),
            Some("future"),
            None,
        ] {
            let v = view(&snapshot(Some(100.), Some(60.), plan));
            let data = live(&v);
            assert_eq!(data.quotas[0], Quota::Hidden);
            assert_eq!(data.quotas[1].percent(), Some(40.));
            assert!(!data.switchable());
            assert_eq!(data.compact_index(false), 1);
            assert_eq!(data.selected(true), 1);
        }
    }

    #[test]
    fn plan_change_updates_the_display_in_both_directions() {
        let mut q = snapshot(Some(55.), Some(25.), Some("plus"));
        for plan in ["plus", "pro", "free"] {
            let mut usage = q.usage.clone().unwrap();
            usage.codex_plan_type = Some(plan.into());
            q.apply(q.generation, Ok(usage), SystemTime::now());
            let v = view(&q);
            let data = live(&v);
            assert_eq!(data.switchable(), plan != "pro");
            assert_eq!(data.quotas[1].percent(), Some(75.));
        }
    }

    #[test]
    fn logout_account_change_and_first_request_failure_hide_previous_data() {
        let mut q = snapshot(Some(40.), Some(60.), Some("pro"));
        q.apply(
            q.generation,
            Err(PollError::AuthRequired),
            SystemTime::now(),
        );
        let v = view(&q);
        assert_eq!(live(&v).health, Health::SignedOut);
        assert_eq!(live(&v).quotas, [Quota::Missing; 2]);
        q.observe_identity(Some("replacement".into()));
        let v = view(&q);
        assert_eq!(live(&v).health, Health::Loading);
        assert_eq!(live(&v).quotas, [Quota::Missing; 2]);
        q.apply(
            q.generation,
            Err(PollError::NetworkUnavailable),
            SystemTime::now(),
        );
        let v = view(&q);
        assert_eq!(live(&v).health, Health::Offline);
        assert_eq!(live(&v).quotas, [Quota::Missing; 2]);
    }

    #[test]
    fn task_labels_use_only_known_events_and_bounded_single_line_titles() {
        assert_eq!(task_state(Status::Started), Task::Working);
        assert_eq!(task_state(Status::Completed), Task::Done);
        assert_eq!(task_state(Status::Failed), Task::Failed);
        assert_eq!(task_state(Status::PendingConfirmation), Task::Waiting);
        assert_eq!(task_state(Status::Unknown), Task::None);
        assert_eq!(display_title(None, "任务"), "任务");
        assert_eq!(display_title(Some(" \n "), "任务"), "任务");
        assert_eq!(display_title(Some("  任务 \r\n内容"), ""), "任务");
        let long = "智量".repeat(60);
        assert_eq!(display_title(Some(&long), "").chars().count(), 48);
    }
}
