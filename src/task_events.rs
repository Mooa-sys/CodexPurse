//! Experimental read-only desktop rollout adapter. No hooks, RPC or process inference.
//! Live explicit starts and completions are actionable; old history is never replayed.
//! Raw payloads never leave this module.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LIMIT: usize = 4 * 1024 * 1024;
const QUIET: Duration = Duration::from_secs(60);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Started,
    Completed,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Reading,
    Quiet,
    Unavailable,
    Invalid,
}
#[derive(Clone, Debug)]
pub struct Task {
    pub key: String,
    pub label: String,
    /// Display-only local metadata. Never include in diagnostic logs.
    pub title: Option<String>,
    pub status: Status,
    pub at: SystemTime,
    /// First observed event time for this turn; never advanced by later activity.
    /// When the start was missed, the first observed terminal is the best available anchor.
    pub round_at: SystemTime,
    thread: String,
    stamp: String,
    tainted: bool,
    touched: Instant,
}
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub tasks: Vec<Task>,
    pub health: Health,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            tasks: Vec::new(),
            health: Health::Quiet,
        }
    }
}
fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

// UTC timestamps are normalized before comparison; no local clock inference.
fn stamp(s: &str) -> Option<String> {
    if !s.is_ascii() || s.len() < 20 || !s.ends_with('Z') {
        return None;
    }
    for (i, c) in s[..19].bytes().enumerate() {
        if let Some(expected) = match i {
            4 | 7 => Some(b'-'),
            10 => Some(b'T'),
            13 | 16 => Some(b':'),
            _ => None,
        } {
            if c != expected {
                return None;
            }
        } else if !c.is_ascii_digit() {
            return None;
        }
    }
    let fraction = &s[19..s.len() - 1];
    let digits = if fraction.is_empty() {
        ""
    } else {
        fraction.strip_prefix('.')?
    };
    if digits.len() > 9 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!("{}.{:0<9}Z", &s[..19], digits))
}

fn event_time(s: &str) -> Option<SystemTime> {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::SystemTimeToFileTime;
    let normalized = stamp(s)?;
    let utc = SYSTEMTIME {
        wYear: normalized[0..4].parse().ok()?,
        wMonth: normalized[5..7].parse().ok()?,
        wDay: normalized[8..10].parse().ok()?,
        wHour: normalized[11..13].parse().ok()?,
        wMinute: normalized[14..16].parse().ok()?,
        wSecond: normalized[17..19].parse().ok()?,
        wMilliseconds: normalized[20..23].parse().ok()?,
        ..Default::default()
    };
    let mut ft = FILETIME::default();
    unsafe {
        SystemTimeToFileTime(&utc, &mut ft).ok()?;
    }
    let ticks = ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
    let unix = ticks.checked_sub(116_444_736_000_000_000)?;
    UNIX_EPOCH.checked_add(Duration::from_nanos(unix.checked_mul(100)?))
}

struct Reducer {
    tasks: BTreeMap<String, Task>,
    seen: HashSet<String>,
    since: SystemTime,
    capacity_lost: bool,
}
impl Default for Reducer {
    fn default() -> Self {
        Self {
            tasks: BTreeMap::new(),
            seen: HashSet::new(),
            since: UNIX_EPOCH,
            capacity_lost: false,
        }
    }
}
impl Reducer {
    fn invalidate(&mut self, thread: Option<&str>) {
        for task in self
            .tasks
            .values_mut()
            .filter(|t| thread.is_none_or(|id| t.thread == id))
        {
            task.status = Status::Unknown;
            task.tainted = true;
        }
    }
    fn feed(&mut self, obj: &Value, thread: &str, now: Instant) {
        if self.capacity_lost {
            return;
        }
        if obj["type"] != "event_msg" {
            return;
        }
        let p = &obj["payload"];
        let Some(turn) = p["turn_id"]
            .as_str()
            .filter(|id| !id.is_empty() && id.len() <= 512)
        else {
            return;
        };
        if p["thread_id"]
            .as_str()
            .is_some_and(|id| digest(id) != thread)
        {
            self.invalidate(Some(thread));
            return;
        }
        let kind = p["type"].as_str().unwrap_or("");
        if !matches!(
            kind,
            "task_started" | "task_complete" | "item_completed" | "turn_aborted"
        ) {
            return;
        }
        let key = format!("{}:{}", thread, digest(turn));
        let Some(stamp) = obj["timestamp"].as_str().and_then(stamp) else {
            self.invalidate(Some(thread));
            return;
        };
        let Some(at) = event_time(&stamp) else {
            self.invalidate(Some(thread));
            return;
        };
        if at < self.since {
            return;
        } // A newly discovered old/copied file is never a fresh task.
        if self.since != UNIX_EPOCH && at > SystemTime::now() + Duration::from_secs(5) {
            self.invalidate(Some(thread));
            return;
        }
        // Item bodies, commands and replies are excluded from identity and storage.
        let event = digest(&format!(
            "{key}:{kind}:{stamp}:{}",
            p["item"]["id"].as_str().unwrap_or("")
        ));
        if !self.seen.insert(event) {
            return;
        }
        if self.seen.len() > 8192 {
            self.invalidate(None);
            self.capacity_lost = true;
            return;
        }
        if !self.tasks.contains_key(&key) && self.tasks.len() >= 128 {
            self.invalidate(None);
            self.capacity_lost = true;
            return;
        }
        let task = self.tasks.entry(key.clone()).or_insert_with(|| Task {
            label: format!("会话 {} · 轮 {}", &thread[..6], &digest(turn)[..6]),
            title: None,
            key,
            thread: thread.into(),
            status: Status::Unknown,
            stamp: String::new(),
            tainted: false,
            at: SystemTime::now(),
            round_at: at,
            touched: now,
        });
        if stamp < task.stamp || (kind == "task_started" && task.status == Status::Completed) {
            task.tainted = true;
        }
        if task.tainted {
            task.status = Status::Unknown;
            return;
        }
        task.stamp = stamp;
        task.touched = now;
        task.at = at;
        match kind {
            "task_started" => {
                task.status = Status::Started;
            }
            // An authoritative terminal observed after the EOF baseline stands on
            // its own. The observer may have joined while this turn was running.
            // Timestamp/identity, source loss and disorder checks still apply.
            "task_complete" => task.status = Status::Completed,
            "turn_aborted" => {
                task.status = Status::Unknown;
                task.tainted = true;
            } // M2 not verified
            _ => {} // A failed command is not a failed turn. Items never restore unknown.
        }
    }
    fn snapshot(&mut self, now: Instant, health: Health) -> Snapshot {
        for task in self.tasks.values_mut() {
            if task.status == Status::Started && now.duration_since(task.touched) >= QUIET {
                task.status = Status::Unknown; // Silence is not success; explicit terminal may still resolve it.
            }
        }
        Snapshot {
            tasks: self.tasks.values().cloned().collect(),
            health,
        }
    }
}

struct Cursor {
    offset: u64,
    created: u64,
    pending: Vec<u8>,
    skip: bool,
    thread: String,
}
impl Cursor {
    fn open(path: &Path, baseline: bool) -> std::io::Result<Option<Self>> {
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        let mut first = Vec::new();
        BufReader::new((&mut file).take(LIMIT as u64)).read_until(b'\n', &mut first)?;
        if !first.ends_with(b"\n") {
            return Ok(None);
        }
        let value: Value = serde_json::from_slice(&first).map_err(std::io::Error::other)?;
        if value["type"] != "session_meta" || value["payload"]["originator"] != "Codex Desktop" {
            return Ok(None);
        }
        let Some(id) = value["payload"]["id"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 512)
        else {
            return Ok(None);
        };
        let offset = if baseline {
            meta.len()
        } else {
            first.len() as u64
        };
        let mut last = [b'\n'];
        if baseline && offset > 0 {
            file.seek(SeekFrom::Start(offset - 1))?;
            file.read_exact(&mut last)?;
        }
        Ok(Some(Self {
            offset,
            created: meta.creation_time(),
            pending: vec![],
            skip: last[0] != b'\n',
            thread: digest(id),
        }))
    }
    fn poll(&mut self, path: &Path, reducer: &mut Reducer) -> std::io::Result<()> {
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        if meta.creation_time() != self.created || meta.len() < self.offset {
            return Err(std::io::Error::other("source generation changed"));
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut bytes = vec![];
        (&mut file).take(LIMIT as u64).read_to_end(&mut bytes)?;
        self.offset += bytes.len() as u64;
        self.pending.extend(bytes);
        let mut used = 0;
        for line in self.pending.split_inclusive(|b| *b == b'\n') {
            if !line.ends_with(b"\n") {
                break;
            }
            used += line.len();
            if self.skip {
                self.skip = false;
                continue;
            }
            if line.len() > LIMIT {
                return Err(std::io::Error::other("oversize record"));
            }
            let value: Value = serde_json::from_slice(line).map_err(std::io::Error::other)?;
            reducer.feed(&value, &self.thread, Instant::now());
        }
        self.pending.drain(..used);
        if self.pending.len() > LIMIT {
            return Err(std::io::Error::other("oversize record"));
        }
        Ok(())
    }
}

fn discover(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut dirs = vec![(root.to_owned(), 0)];
    let mut files = vec![];
    let mut visited = 0;
    while let Some((dir, depth)) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            visited += 1;
            if visited > 20000 {
                return Err(std::io::Error::other("scan limit"));
            }
            let kind = entry.file_type()?;
            if kind.is_dir() && depth < 4 {
                dirs.push((entry.path(), depth + 1));
            } else if kind.is_file() && entry.path().extension().is_some_and(|x| x == "jsonl") {
                files.push((entry.metadata()?.modified()?, entry.path()));
            }
        }
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(files.into_iter().take(32).map(|(_, p)| p).collect())
}

fn apply_titles(bytes: &[u8], tasks: &mut [Task]) {
    // Refresh from scratch so deletions/unreadable metadata cannot keep an old
    // title indefinitely. Metadata failure never changes task status.
    for task in tasks.iter_mut() {
        task.title = None;
    }
    if bytes.len() > LIMIT {
        return;
    }
    let relevant: HashSet<_> = tasks.iter().map(|t| t.thread.as_str()).collect();
    let mut titles: HashMap<String, (String, Option<String>)> = HashMap::new();
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        if !line.ends_with(b"\n") {
            continue;
        } // incomplete concurrent append
        let Ok(record) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let Some(id) = record["id"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 512)
        else {
            continue;
        };
        let key = digest(id);
        if !relevant.contains(key.as_str()) {
            continue;
        }
        let Some(updated) = record["updated_at"].as_str().and_then(stamp) else {
            continue;
        };
        let title = record["thread_name"]
            .as_str()
            .map(|text| {
                text.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .filter(|c| {
                        !c.is_control()
                            && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                    })
                    .take(160)
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty());
        if titles
            .get(&key)
            .is_none_or(|(previous, _)| updated >= *previous)
        {
            titles.insert(key, (updated, title));
        }
    }
    for task in tasks.iter_mut() {
        task.title = titles
            .get(&task.thread)
            .and_then(|(_, title)| title.clone());
    }
}

pub fn spawn(output: Arc<Mutex<Snapshot>>) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let control = stop.clone();
    std::thread::spawn(move || {
        let home = std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|p| p.join(".codex")));
        let Some(home) = home else {
            return;
        };
        let root = home.join("sessions");
        let index = home.join("session_index.jsonl");
        let mut cursors: HashMap<PathBuf, Cursor> = HashMap::new();
        let mut known = HashSet::new();
        let mut reducer = Reducer {
            since: SystemTime::now(),
            ..Default::default()
        };
        let mut initial = true;
        let mut fault = false;
        while !control.load(Ordering::Acquire) {
            let mut health = Health::Quiet;
            match discover(&root) {
                Ok(paths) => {
                    let active: HashSet<_> = paths.iter().cloned().collect();
                    cursors.retain(|path, c| {
                        if !active.contains(path) {
                            reducer.invalidate(Some(&c.thread));
                            false
                        } else {
                            true
                        }
                    });
                    for path in paths {
                        if !cursors.contains_key(&path) {
                            let baseline = initial || known.contains(&path);
                            match Cursor::open(&path, baseline) {
                                Ok(Some(cursor)) => {
                                    cursors.insert(path.clone(), cursor);
                                    known.insert(path.clone());
                                }
                                Ok(None) => continue,
                                Err(_) => {
                                    fault = true;
                                    continue;
                                }
                            }
                        }
                        let cursor = cursors.get_mut(&path).unwrap();
                        if cursor.poll(&path, &mut reducer).is_err() {
                            reducer.invalidate(Some(&cursor.thread));
                            cursors.remove(&path);
                            fault = true;
                        }
                    }
                    initial = false;
                    if reducer.tasks.values().any(|t| t.touched.elapsed() < QUIET) {
                        health = Health::Reading;
                    }
                    if fault || reducer.capacity_lost {
                        health = Health::Invalid;
                    } // Explicit restart is required after corrupted/lost records.
                }
                Err(_) => {
                    health = Health::Unavailable;
                    reducer.invalidate(None);
                    initial = true;
                    cursors.clear();
                }
            }
            if known.len() > 20000 {
                known.clear();
                initial = true;
                reducer.invalidate(None);
            }
            let mut snapshot = reducer.snapshot(Instant::now(), health);
            if !snapshot.tasks.is_empty() {
                let mut bytes = Vec::new();
                if File::open(&index)
                    .and_then(|file| file.take(LIMIT as u64 + 1).read_to_end(&mut bytes))
                    .is_ok()
                {
                    apply_titles(&bytes, &mut snapshot.tasks);
                }
            }
            if let Ok(mut slot) = output.lock() {
                *slot = snapshot;
            }
            for _ in 0..10 {
                if control.load(Ordering::Acquire) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
    stop
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event(kind: &str, turn: &str, second: u8) -> Value {
        serde_json::json!({"type":"event_msg","timestamp":format!("2026-09-24T10:00:{second:02}.000Z"),"payload":{"type":kind,"turn_id":turn}})
    }
    #[test]
    fn titles_match_full_thread_and_rename_without_changing_turn_status() {
        let mut r = Reducer::default();
        let now = Instant::now();
        r.feed(&event("task_complete", "one", 1), &digest("thread-a"), now);
        r.feed(&event("task_started", "two", 2), &digest("thread-b"), now);
        let mut tasks = r.snapshot(now, Health::Reading).tasks;
        let keys: Vec<_> = tasks.iter().map(|t| (t.key.clone(), t.status)).collect();
        let bytes = concat!(
            "{\"id\":\"thread-a\",\"thread_name\":\"新标题\",\"updated_at\":\"2026-09-24T10:01:00Z\"}\n",
            "{\"id\":\"thread-b\",\"thread_name\":\"另一个任务\",\"updated_at\":\"2026-09-24T10:01:00Z\"}\n",
            "{\"id\":\"thread-a\",\"thread_name\":\"旧标题\",\"updated_at\":\"2026-09-24T10:00:00Z\"}\n",
            "{\"id\":\"unrelated\",\"thread_name\":\"不应串台\",\"updated_at\":\"2026-09-24T10:02:00Z\"}\n"
        );
        apply_titles(bytes.as_bytes(), &mut tasks);
        assert_eq!(
            tasks
                .iter()
                .find(|t| t.thread == digest("thread-a"))
                .unwrap()
                .title
                .as_deref(),
            Some("新标题")
        );
        assert_eq!(
            tasks
                .iter()
                .find(|t| t.thread == digest("thread-b"))
                .unwrap()
                .title
                .as_deref(),
            Some("另一个任务")
        );
        assert_eq!(
            keys,
            tasks
                .iter()
                .map(|t| (t.key.clone(), t.status))
                .collect::<Vec<_>>()
        );
        apply_titles(b"invalid\n{\"id\":\"thread-a\"", &mut tasks);
        assert!(tasks.iter().all(|t| t.title.is_none()));
        assert_eq!(
            keys,
            tasks
                .iter()
                .map(|t| (t.key.clone(), t.status))
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn titles_are_bounded_single_line_and_empty_names_fall_back() {
        let mut r = Reducer::default();
        let now = Instant::now();
        r.feed(&event("task_started", "one", 1), &digest("thread-a"), now);
        let mut tasks = r.snapshot(now, Health::Reading).tasks;
        for name in [
            "\n  \t".into(),
            format!("\n标题\t{}\u{202e}", "长".repeat(300)),
        ] {
            let mut bytes = serde_json::to_vec(&serde_json::json!({
                "id":"thread-a","thread_name":name,"updated_at":"2026-09-24T10:01:00Z"
            }))
            .unwrap();
            bytes.push(b'\n');
            apply_titles(&bytes, &mut tasks);
            if name.trim().is_empty() {
                assert!(tasks[0].title.is_none());
            } else {
                let title = tasks[0].title.as_ref().unwrap();
                assert_eq!(title.chars().count(), 160);
                assert!(!title.contains(['\n', '\t', '\u{202e}']));
            }
        }
        apply_titles(&vec![b' '; LIMIT + 1], &mut tasks);
        assert!(tasks[0].title.is_none());
    }
    #[test]
    fn newest_turn_replaces_old_unread_results_and_never_returns_to_history() {
        use crate::production::{view, Selection};
        let mut r = Reducer::default();
        let now = Instant::now();
        let thread = digest("desktop");
        let quota = crate::models::CodexSnapshot::default();
        r.feed(&event("task_started", "first", 1), &thread, now);
        let mut selection = Selection::new();
        let v = view(&quota, &r.snapshot(now, Health::Reading), &mut selection);
        let first = v.task.unwrap().key;
        selection.acknowledge(&r.snapshot(now, Health::Reading).tasks);
        assert!(!view(&quota, &r.snapshot(now, Health::Reading), &mut selection,).seen);
        r.feed(&event("task_started", "second", 2), &thread, now);
        // An old turn completing later must not steal the new turn's display.
        r.feed(&event("task_complete", "first", 3), &thread, now);
        let snapshot = r.snapshot(now, Health::Reading);
        let v = view(&quota, &snapshot, &mut selection);
        assert_eq!(v.scene, 0);
        let second = v.task.unwrap().key;
        assert_ne!(second, first);
        selection.acknowledge(&snapshot.tasks);
        assert!(!view(&quota, &snapshot, &mut selection).seen);
        r.feed(&event("task_complete", "second", 4), &thread, now);
        let snapshot = r.snapshot(now, Health::Reading);
        let v = view(&quota, &snapshot, &mut selection);
        assert_eq!(v.scene, 3);
        assert!(!v.seen);
        assert_eq!(v.task.unwrap().key, second);
        selection.acknowledge(&snapshot.tasks);
        assert!(view(&quota, &snapshot, &mut selection).seen);
        assert_eq!(
            view(&quota, &snapshot, &mut selection).task.unwrap().key,
            second
        );
        // Cross-thread selection follows source time, not scan/insertion order.
        let other = digest("other-desktop-thread");
        r.feed(&event("task_started", "third", 6), &other, now);
        r.feed(&event("task_started", "late-old", 5), &thread, now);
        let v = view(&quota, &r.snapshot(now, Health::Reading), &mut selection);
        let newest = v.task.unwrap();
        assert_eq!(newest.thread, other);
        assert_eq!(
            newest.round_at,
            event_time(&stamp("2026-09-24T10:00:06.000Z").unwrap()).unwrap()
        );
        let quiet = r.snapshot(now + QUIET, Health::Quiet);
        let v = view(&quota, &quiet, &mut selection);
        assert_eq!(v.scene, 8);
        assert_eq!(v.task.unwrap().key, newest.key);
    }
    #[test]
    fn cursor_baseline_partial_restart_corruption_and_truncation() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!(
            "codexpurse-m3-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("synthetic.jsonl");
        let meta = serde_json::json!({"type":"session_meta","payload":{"id":"fixture-thread","originator":"Codex Desktop"}});
        fs::write(
            &path,
            format!("{meta}\n{}\n", event("task_started", "old", 1)),
        )
        .unwrap();
        let mut r = Reducer::default();
        let mut cursor = Cursor::open(&path, true).unwrap().unwrap();
        cursor.poll(&path, &mut r).unwrap();
        assert!(r.tasks.is_empty());
        let fresh = format!("{}\n", event("task_started", "fresh", 2));
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(&fresh.as_bytes()[..10]).unwrap();
        file.flush().unwrap();
        cursor.poll(&path, &mut r).unwrap();
        assert!(r.tasks.is_empty());
        file.write_all(&fresh.as_bytes()[10..]).unwrap();
        file.flush().unwrap();
        cursor.poll(&path, &mut r).unwrap();
        assert_eq!(r.tasks.len(), 1);
        let mut restarted = Cursor::open(&path, true).unwrap().unwrap();
        let mut after = Reducer::default();
        restarted.poll(&path, &mut after).unwrap();
        assert!(after.tasks.is_empty());
        file.write_all(b"not-json\n").unwrap();
        drop(file);
        assert!(cursor.poll(&path, &mut r).is_err());
        fs::write(&path, b"").unwrap();
        assert!(restarted.poll(&path, &mut after).is_err());
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
    #[test]
    fn old_newly_discovered_records_do_not_revive_tasks() {
        let mut r = Reducer {
            since: event_time("2026-09-24T10:00:02Z").unwrap(),
            ..Default::default()
        };
        r.feed(
            &event("task_started", "old", 1),
            &digest("t"),
            Instant::now(),
        );
        assert!(r.tasks.is_empty());
        assert!(event_time("2026-99-24T10:00:01Z").is_none());
        assert_eq!(
            stamp("2026-09-24T10:00:01Z"),
            stamp("2026-09-24T10:00:01.000Z")
        );
    }
    #[test]
    fn capacity_overflow_is_unknown_instead_of_forgetting_old_results() {
        let mut r = Reducer::default();
        let now = Instant::now();
        let thread = digest("fixture");
        for n in 0..129 {
            r.feed(&event("task_started", &n.to_string(), 1), &thread, now);
        }
        assert!(r.capacity_lost);
        assert_eq!(r.tasks.len(), 128);
        r.feed(&event("task_complete", "0", 2), &thread, now);
        assert!(r.tasks.values().all(|t| t.status == Status::Unknown));
    }
    #[test]
    fn duplicates_disorder_and_command_failure() {
        let mut r = Reducer::default();
        let now = Instant::now();
        let t = digest("t");
        r.feed(&event("task_started", "a", 1), &t, now);
        r.feed(&event("item_completed", "a", 2), &t, now);
        r.feed(&event("task_complete", "a", 3), &t, now);
        r.feed(&event("task_complete", "a", 3), &t, now);
        assert_eq!(r.tasks.values().next().unwrap().status, Status::Completed);
        r.feed(&event("item_completed", "a", 2), &t, now); // exact duplicate ignored
        assert_eq!(r.tasks.values().next().unwrap().status, Status::Completed);
        r.feed(&event("item_completed", "a", 0), &t, now);
        r.feed(&event("task_complete", "a", 4), &t, now);
        assert_eq!(r.tasks.values().next().unwrap().status, Status::Unknown);
    }
    #[test]
    fn late_join_accepts_explicit_completion_and_keeps_threads_isolated() {
        let mut r = Reducer::default();
        let now = Instant::now();
        r.feed(&event("task_complete", "a", 1), &digest("one"), now);
        r.feed(&event("task_started", "a", 1), &digest("two"), now);
        assert_eq!(r.tasks.len(), 2);
        assert_eq!(
            r.tasks
                .values()
                .filter(|t| t.status == Status::Started)
                .count(),
            1
        );
        r.snapshot(now + QUIET, Health::Quiet);
        assert_eq!(
            r.tasks
                .values()
                .filter(|t| t.status == Status::Completed)
                .count(),
            1
        );
        assert_eq!(
            r.tasks
                .values()
                .filter(|t| t.status == Status::Unknown)
                .count(),
            1
        );
    }
    #[test]
    fn observed_late_join_regression_and_old_completion_replay() {
        // Sanitized timing from the reported desktop turn (UTC). No body/IDs.
        let mut r = Reducer {
            since: event_time("2026-09-24T06:48:40Z").unwrap(),
            ..Default::default()
        };
        let thread = digest("desktop-fixture");
        let complete = serde_json::json!({"type":"event_msg","timestamp":"2026-09-24T06:49:15.938Z","payload":{"type":"task_complete","turn_id":"fixture-late-join"}});
        r.feed(&complete, &thread, Instant::now());
        r.feed(&complete, &thread, Instant::now());
        assert_eq!(r.tasks.len(), 1);
        assert_eq!(r.tasks.values().next().unwrap().status, Status::Completed);
        let mut restarted = Reducer {
            since: event_time("2026-09-24T06:50:00Z").unwrap(),
            ..Default::default()
        };
        restarted.feed(&complete, &thread, Instant::now());
        assert!(restarted.tasks.is_empty());
    }
    #[test]
    fn unsupported_interrupt_and_source_loss_never_succeed() {
        let mut r = Reducer::default();
        let now = Instant::now();
        let t = digest("t");
        r.feed(&event("task_started", "a", 1), &t, now);
        r.feed(&event("turn_aborted", "a", 2), &t, now);
        r.feed(&event("task_complete", "a", 3), &t, now);
        assert_eq!(r.tasks.values().next().unwrap().status, Status::Unknown);
        r.feed(&event("task_started", "b", 4), &t, now);
        r.invalidate(None);
        r.feed(&event("task_complete", "b", 5), &t, now);
        assert!(r.tasks.values().all(|t| t.status == Status::Unknown));
    }
}
