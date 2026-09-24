//! Real sources and presentation model. This module has no demo constants or HWNDs.
use crate::{
    codex_quota,
    models::{CodexSnapshot, QuotaStatus},
    native_interop,
    task_events::{self, Health, Status, Task},
};
use std::collections::HashSet;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, SystemTime};

#[derive(Clone, Debug, PartialEq)]
pub struct QuotaRow {
    /// User-requested temporary copy rule, not a server unlimited entitlement.
    pub pro_unlimited_copy: bool,
    pub remaining: Option<f64>,
    pub reset: String,
    pub stale: bool,
}
#[derive(Clone, Debug)]
pub struct View {
    pub rows: [QuotaRow; 2],
    pub selected_window: usize,
    pub quota_status: String,
    pub event_status: String,
    pub scene: usize,
    pub seen: bool,
    pub task: Option<Task>,
    pub task_count: usize,
    pub generation: u64,
}
impl View {
    pub fn current_remaining(&self) -> Option<f64> {
        let row = &self.rows[self.selected_window];
        if row.stale {
            None
        } else {
            row.remaining
        }
    }
}
fn time_label(time: Option<SystemTime>) -> String {
    time.and_then(native_interop::system_time_to_local)
        .map(|t| {
            format!(
                "{:02}-{:02} {:02}:{:02}",
                t.wMonth, t.wDay, t.wHour, t.wMinute
            )
        })
        .unwrap_or_else(|| "未知".into())
}
fn priority(task: &Task, seen: &HashSet<String>) -> u8 {
    match task.status {
        Status::Completed if !seen.contains(&task.key) => 3,
        Status::Started => 2,
        Status::Unknown => 1,
        _ => 0,
    }
}
pub struct Selection {
    pub key: Option<String>,
    seen: HashSet<String>,
}
impl Selection {
    pub(crate) fn new() -> Self {
        Self {
            key: None,
            seen: HashSet::new(),
        }
    }
    pub fn acknowledge(&mut self, tasks: &[Task]) {
        if let Some(t) = tasks.iter().find(|t| Some(&t.key) == self.key.as_ref()) {
            if t.status == Status::Completed {
                self.seen.insert(t.key.clone());
            }
        }
    }
    fn choose(&mut self, tasks: &[Task], pinned: bool) -> Option<Task> {
        self.seen.retain(|key| tasks.iter().any(|t| &t.key == key));
        let current = tasks.iter().find(|t| Some(&t.key) == self.key.as_ref());
        let best = tasks.iter().max_by_key(|t| (priority(t, &self.seen), t.at));
        let selected = match (current, best) {
            (Some(c), Some(b)) if pinned || priority(c, &self.seen) == priority(b, &self.seen) => {
                Some(c)
            }
            (_, best) => best,
        }
        .cloned();
        self.key = selected.as_ref().map(|t| t.key.clone());
        selected
    }
    fn next(&mut self, tasks: &[Task]) {
        if tasks.is_empty() {
            return;
        }
        let index = tasks
            .iter()
            .position(|t| Some(&t.key) == self.key.as_ref())
            .map_or(0, |i| (i + 1) % tasks.len());
        self.key = Some(tasks[index].key.clone());
        self.acknowledge(tasks);
    }
}

pub fn view(
    quota: &CodexSnapshot,
    events: &task_events::Snapshot,
    selection: &mut Selection,
    pinned: bool,
) -> View {
    let visible = if quota.status == QuotaStatus::SignedOut {
        None
    } else {
        quota.usage.as_ref()
    };
    let row = |weekly: bool| {
        let section = visible.map(|u| if weekly { &u.weekly } else { &u.session });
        QuotaRow {
            pro_unlimited_copy: !weekly
                && quota
                    .fresh_usage()
                    .is_some_and(|u| u.codex_plan_type.as_deref() == Some("pro")),
            remaining: section.and_then(|s| s.remaining_percent()),
            stale: quota.status == QuotaStatus::Stale,
            reset: section
                .and_then(|s| s.resets_at)
                .map(|t| format!("{} 重置", time_label(Some(t))))
                .unwrap_or_else(|| "重置时间未提供".into()),
        }
    };
    let rows = [row(false), row(true)];
    let selected_window = usize::from(
        rows[0].pro_unlimited_copy || (rows[0].remaining.is_none() && rows[1].remaining.is_some()),
    );
    let status = match quota.status {
        QuotaStatus::Loading => "额度：获取中",
        QuotaStatus::Ready => "额度：已更新",
        QuotaStatus::Unavailable => "额度：窗口未提供",
        QuotaStatus::SignedOut => "额度：未登录",
        QuotaStatus::Failed => "额度：请求失败",
        QuotaStatus::Stale => "额度：上次数据已过期",
    };
    let error = quota
        .error
        .map(|e| match e {
            crate::poller::PollError::NetworkUnavailable => " · 网络不可用",
            crate::poller::PollError::RateLimited => " · 请求限流",
            crate::poller::PollError::ServerError => " · 服务错误",
            crate::poller::PollError::RequestFailed => " · 响应异常",
            _ => "",
        })
        .unwrap_or("");
    let quota_status = format!("{status}{error} · {}", time_label(quota.last_success));
    let event_status = match events.health {
        Health::Reading => "事件：本地记录 · 实验性",
        Health::Quiet => "事件：无近期信号 · 状态未知",
        Health::Unavailable => "事件：读取失联 · 状态未知",
        Health::Invalid => "事件：记录异常 · 请重启观察器",
    }
    .into();
    let task = selection.choose(&events.tasks, pinned);
    let seen = task
        .as_ref()
        .is_some_and(|t| selection.seen.contains(&t.key));
    let scene = task.as_ref().map_or(5, |t| match t.status {
        Status::Started => 0,
        Status::Completed => 3,
        Status::Unknown => 8,
    });
    View {
        rows,
        selected_window,
        quota_status,
        event_status,
        scene,
        seen,
        task,
        task_count: events.tasks.len(),
        generation: quota.generation,
    }
}

pub fn initial_view() -> View {
    view(
        &CodexSnapshot::default(),
        &task_events::Snapshot::default(),
        &mut Selection::new(),
        false,
    )
}

pub struct Runtime {
    quota: Arc<Mutex<CodexSnapshot>>,
    events: Arc<Mutex<task_events::Snapshot>>,
    quota_control: Arc<codex_quota::Control>,
    event_stop: Arc<AtomicBool>,
    pub selection: Selection,
}
impl Runtime {
    pub fn start() -> Self {
        let quota = Arc::new(Mutex::new(CodexSnapshot::default()));
        let slot = quota.clone();
        let quota_control = codex_quota::spawn(
            || Some((true, Duration::from_secs(60))),
            move |s| {
                if let Ok(mut q) = slot.lock() {
                    *q = s;
                }
            },
        );
        let events = Arc::new(Mutex::new(task_events::Snapshot::default()));
        let event_stop = task_events::spawn(events.clone());
        Self {
            quota,
            events,
            quota_control,
            event_stop,
            selection: Selection::new(),
        }
    }
    pub fn snapshot(&mut self, pinned: bool) -> Option<View> {
        let quota = self.quota.try_lock().ok()?;
        let events = self.events.try_lock().ok()?;
        Some(view(&quota, &events, &mut self.selection, pinned))
    }
    pub fn acknowledge(&mut self) {
        if let Ok(events) = self.events.try_lock() {
            self.selection.acknowledge(&events.tasks);
        }
    }
    pub fn next(&mut self) {
        if let Ok(events) = self.events.try_lock() {
            self.selection.next(&events.tasks);
        }
    }
    pub fn refresh(&self) {
        self.quota_control.refresh();
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        self.quota_control.stop();
        self.event_stop.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{UsageData, UsageSection};
    #[test]
    fn temporary_pro_copy_requires_fresh_plan_and_clears_on_account_change() {
        let mut q = CodexSnapshot::default();
        q.observe_identity(Some("fixture-pro-account".into()));
        let events = task_events::Snapshot {
            tasks: vec![],
            health: Health::Reading,
        };
        let mut selection = Selection::new();
        for plan in [None, Some("plus"), Some("pro"), Some("unknown")] {
            q.apply(
                q.generation,
                Ok(UsageData {
                    codex_plan_type: plan.map(str::to_owned),
                    weekly: UsageSection {
                        used_percent: Some(10.),
                        resets_at: None,
                    },
                    ..Default::default()
                }),
                SystemTime::now(),
            );
            let v = view(&q, &events, &mut selection, false);
            assert_eq!(v.rows[0].pro_unlimited_copy, plan == Some("pro"));
            assert!(!v.rows[1].pro_unlimited_copy);
            assert_eq!(v.rows[0].remaining, None);
            assert_eq!(v.current_remaining(), Some(90.));
        }
        q.usage.as_mut().unwrap().codex_plan_type = Some("pro".into());
        // Even if a future response includes 5h data, the requested copy rule
        // must not overwrite it or feed a fictional percentage to the capsule.
        q.usage.as_mut().unwrap().session.used_percent = Some(42.);
        assert_eq!(view(&q, &events, &mut selection, false).selected_window, 1);
        assert_eq!(q.usage.as_ref().unwrap().session.used_percent, Some(42.));
        q.apply(
            q.generation,
            Err(crate::poller::PollError::NetworkUnavailable),
            SystemTime::now(),
        );
        assert!(!view(&q, &events, &mut selection, false).rows[0].pro_unlimited_copy);
        q.observe_identity(Some("fixture-other-account".into()));
        assert!(!view(&q, &events, &mut selection, false).rows[0].pro_unlimited_copy);
        assert!(q.usage.is_none());
        q.observe_identity(None);
        assert!(!view(&q, &events, &mut selection, false).rows[0].pro_unlimited_copy);
    }
    #[test]
    fn weekly_only_zero_and_missing_are_not_fabricated() {
        let mut q = CodexSnapshot::default();
        q.status = QuotaStatus::Ready;
        q.usage = Some(UsageData {
            codex_plan_type: None,
            session: UsageSection::default(),
            weekly: UsageSection {
                used_percent: Some(100.),
                resets_at: None,
            },
        });
        let mut selection = Selection::new();
        let events = task_events::Snapshot::default();
        let v = view(&q, &events, &mut selection, false);
        assert_eq!(v.selected_window, 1);
        assert_eq!(v.current_remaining(), Some(0.));
        assert_eq!(v.rows[0].remaining, None);
        assert_eq!(v.scene, 5);
        assert!(v.task.is_none());
        q.status = QuotaStatus::Stale;
        let v = view(&q, &events, &mut selection, false);
        assert_eq!(v.current_remaining(), None);
        assert_eq!(v.rows[1].remaining, Some(0.));
        q.status = QuotaStatus::SignedOut;
        assert!(view(&q, &events, &mut selection, false)
            .rows
            .iter()
            .all(|r| r.remaining.is_none()));
    }
    #[test]
    fn quota_health_is_independent_and_account_change_removes_old_view() {
        let mut q = CodexSnapshot::default();
        q.observe_identity(Some("fixture-account-a".into()));
        q.apply(
            q.generation,
            Ok(UsageData {
                codex_plan_type: None,
                session: UsageSection {
                    used_percent: Some(0.),
                    resets_at: None,
                },
                weekly: UsageSection::default(),
            }),
            SystemTime::now(),
        );
        let mut selection = Selection::new();
        let events = task_events::Snapshot {
            tasks: vec![],
            health: Health::Unavailable,
        };
        let v = view(&q, &events, &mut selection, false);
        assert_eq!(v.current_remaining(), Some(100.));
        assert!(v.event_status.contains("失联"));
        assert!(v.quota_status.contains("已更新"));
        let previous = v.generation;
        q.observe_identity(Some("fixture-account-b".into()));
        let v = view(&q, &events, &mut selection, false);
        assert_ne!(previous, v.generation);
        assert_eq!(v.current_remaining(), None);
        assert!(v.rows.iter().all(|r| r.remaining.is_none()));
    }
}
