"""M2 evidence probe (Python stdlib only), not a production task monitor.

Raw rollout / hook / RPC payloads exist only in memory. Every persisted event is
constructed from a fixed allowlist; never serialize an input payload wholesale.
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import hmac
import json
import os
from pathlib import Path
import queue
import re
import secrets
import subprocess
import sys
import threading
import time
import uuid

VERSION = 1
MAX_LINE = 8 * 1024 * 1024
TERMINAL = {"completed", "failed", "interrupted"}
KINDS = {"started", "completed", "failed", "interrupted", "item_completed", "unknown", "source_lost"}
HOOKS = {"SessionStart", "SessionEnd", "UserPromptSubmit", "PermissionRequest", "PostToolUse", "Stop", "Interrupt"}


def now():
    return dt.datetime.now(dt.timezone.utc).isoformat()


def timestamp(value):
    if not isinstance(value, str):
        return None
    try:
        parsed = dt.datetime.fromisoformat(value.replace("Z", "+00:00"))
        return parsed.astimezone(dt.timezone.utc).isoformat() if parsed.tzinfo else None
    except ValueError:
        return None


def alias(value, key, prefix):
    if not isinstance(value, str) or not value or len(value) > 512:
        return None
    return prefix + "-" + hmac.new(key, value.encode(), hashlib.sha256).hexdigest()[:20]


def write_json(path, data):
    # Exclusive creation: never replace prior evidence or a user's configuration.
    with Path(path).open("x", encoding="utf-8") as out:
        json.dump(data, out, ensure_ascii=False, indent=2)
        out.write("\n")


def normalize_rollout(obj, thread, key, evidence):
    if not isinstance(obj, dict) or obj.get("type") != "event_msg":
        return None
    p = obj.get("payload")
    if not isinstance(p, dict):
        return None
    kind = {"task_started": "started", "task_complete": "completed", "turn_aborted": "interrupted", "item_completed": "item_completed"}.get(p.get("type"))
    if not kind:
        return None
    if kind == "completed" and p.get("error") is not None:
        error = p["error"]
        kind = "failed" if isinstance(error, dict) and (
            isinstance(error.get("message"), str) or "codex_error_info" in error
        ) else "unknown"
    # A mismatched explicit thread is not merged into the file's session.
    if p.get("thread_id") and p["thread_id"] != thread:
        return None
    turn = alias(p.get("turn_id"), key, "turn")
    if not thread or not turn:
        return None
    event = {"schema": VERSION, "source": "rollout", "evidence": evidence,
             "thread": alias(thread, key, "thread"), "turn": turn, "kind": kind,
             "timestamp": timestamp(obj.get("timestamp"))}
    if kind == "item_completed":
        item = p.get("item", {})
        if not isinstance(item, dict):
            return None
        item_kind = item.get("type")
        if item_kind not in {"CommandExecution", "FileChange", "AgentMessage", "UserMessage"}:
            return None
        event["item_kind"] = item_kind
        event["item"] = alias(item.get("id"), key, "item")
        if item.get("status") in {"completed", "failed", "declined", "inProgress"}:
            event["item_status"] = item["status"]
        # Only a boolean, never the command or its output.
        if item_kind == "CommandExecution" and type(item.get("exit_code")) is int:
            event["command_failed"] = item["exit_code"] != 0
    identity = {k: v for k, v in event.items() if k != "evidence"}
    event["event"] = hashlib.sha256(json.dumps(identity, sort_keys=True).encode()).hexdigest()[:24]
    return event


def normalize_hook(obj, key):
    if not isinstance(obj, dict) or obj.get("hook_event_name") not in HOOKS:
        return None
    return {"schema": VERSION, "source": "hook", "evidence": "hook_invocation_unattributed",
            "kind": obj["hook_event_name"], "received_at": now(),
            "thread": alias(obj.get("session_id"), key, "thread"),
            "turn": alias(obj.get("turn_id"), key, "turn")}


def normalize_rpc(obj, key):
    if not isinstance(obj, dict) or not isinstance(obj.get("params"), dict):
        return None
    p = obj["params"]
    method = obj.get("method")
    methods = {"turn/started", "turn/completed", "thread/status/changed",
               "item/commandExecution/requestApproval", "item/fileChange/requestApproval",
               "item/permissions/requestApproval", "item/tool/requestUserInput", "serverRequest/resolved"}
    if method not in methods:
        return None
    turn = p.get("turn") if isinstance(p.get("turn"), dict) else {}
    event = {"schema": VERSION, "source": "app_server", "evidence": "rpc_connection_unattributed",
             "kind": method, "thread": alias(p.get("threadId"), key, "thread"),
             "turn": alias(p.get("turnId", turn.get("id")), key, "turn"),
             "request": alias(str(p.get("requestId", obj.get("id", ""))), key, "request")}
    if turn.get("status") in TERMINAL | {"inProgress"}:
        event["turn_status"] = turn["status"]
    status = p.get("status")
    if isinstance(status, dict):
        if status.get("type") in {"active", "idle", "notLoaded", "systemError"}:
            event["thread_status"] = status["type"]
        event["active_flags"] = [s for s in status.get("activeFlags", [])
                                 if s in {"waitingOnApproval", "waitingOnUserInput"}]
    return event


class Replay:
    """Conservative test reducer. Historical evidence never raises a new alert.

    Only sequenced rollout start/terminal pairs are candidate states. Hook Stop,
    single-tool failures, silence, and mere process presence never mean success.
    """
    def __init__(self):
        self.seen = set()
        self.turns = {}
        self.duplicates = 0
        self.out_of_order = 0
        self.alerts = 0

    def feed(self, event):
        if event.get("kind") in {"source_lost", "unknown"}:
            for state in self.turns.values():
                state["state"] = "unknown"
                state["tainted"] = True
            return
        if event.get("source") != "rollout" or event.get("kind") not in KINDS:
            return
        key = (event.get("thread"), event.get("turn"))
        if not all(key) or not event.get("event"):
            return
        if event["event"] in self.seen:
            self.duplicates += 1
            return
        self.seen.add(event["event"])
        state = self.turns.setdefault(key, {"state": "unknown", "last": None, "started": False, "started_live": False, "tainted": False, "terminal": None})
        stamp = timestamp(event.get("timestamp"))
        if not stamp:
            state["state"] = "unknown"
            state["tainted"] = True
            return
        if state["last"] and stamp < state["last"]:
            self.out_of_order += 1
            state["state"] = "unknown"
            state["tainted"] = True
            return
        state["last"] = stamp
        kind = event["kind"]
        if state["tainted"]:
            return
        if kind == "started":
            if state["terminal"]:
                state["state"] = "unknown"
                state["tainted"] = True
                return
            state["started"] = True
            state["started_live"] = event.get("evidence") == "live_append"
            state["state"] = "running_candidate" if event.get("evidence") == "live_append" else "unknown"
        elif kind in TERMINAL:
            if state["terminal"]:
                if state["terminal"] != kind:
                    state["state"] = "unknown"
                    state["tainted"] = True
                return
            state["terminal"] = kind
            state["state"] = kind if state["started"] else "unknown"
            if state["state"] != "unknown" and state["started_live"] and event.get("evidence") == "live_append":
                self.alerts += 1
        # item_completed, even a failed command, never changes turn outcome.

    def report(self):
        return {"turns": [{"thread": t, "turn": r, "state": s["state"]}
                          for (t, r), s in sorted(self.turns.items())],
                "duplicates": self.duplicates, "out_of_order": self.out_of_order,
                "candidate_alerts": self.alerts}


def inspect_file(path, key, current_id=None):
    thread = None
    metadata = {"desktop_origin": False, "matches_current_thread": False}
    events, errors = [], 0
    with path.open("rb") as source:
        while True:
            line = source.readline(MAX_LINE + 1)
            if not line:
                break
            if len(line) > MAX_LINE:
                errors += 1
                while line and not line.endswith(b"\n"):
                    line = source.readline(MAX_LINE + 1)
                continue
            if not line.endswith(b"\n"):
                break  # In-progress trailing write, not a parse failure.
            try:
                obj = json.loads(line)
            except (ValueError, UnicodeError):
                errors += 1
                continue
            if not isinstance(obj, dict):
                continue
            if obj.get("type") == "session_meta":
                p = obj.get("payload", {})
                if not isinstance(p, dict):
                    errors += 1
                    continue
                thread = p.get("id")
                metadata = {"desktop_origin": p.get("originator") == "Codex Desktop",
                            "matches_current_thread": bool(current_id and thread == current_id),
                            "thread": alias(thread, key, "thread")}
                version = p.get("cli_version", "")
                if isinstance(version, str) and re.fullmatch(r"[0-9A-Za-z.+-]{1,64}", version):
                    metadata["creation_cli_version"] = version
            event = normalize_rollout(obj, thread, key, "historical")
            if event:
                events.append(event)
    return metadata, events, errors, thread


def sample(args):
    key = Path(args.key_file).read_bytes()
    root = Path(args.sessions)
    current = os.environ.get("CODEX_THREAD_ID") if args.current else None
    if args.current and not current:
        raise ValueError("current_thread_unavailable")
    paths = sorted(root.rglob("*.jsonl"), key=lambda p: p.stat().st_mtime, reverse=True)
    if current:
        paths = [p for p in paths if current in p.name]
    reports, events = [], []
    for path in paths[:args.limit]:
        metadata, batch, errors, _ = inspect_file(path, key, current)
        if not metadata["desktop_origin"]:
            continue
        reports.append({**metadata, "parse_errors": errors, "event_count": len(batch)})
        events.extend(batch)
    reducer = Replay()
    for event in events:
        reducer.feed(event)
    write_json(args.output, {"schema": VERSION, "evidence": "actual_desktop_history",
                            "captured_at": now(), "sessions": reports, "events": events,
                            "replay": reducer.report()})
    print(json.dumps({"sessions": len(reports), "events": len(events), "candidate_alerts": reducer.alerts}))


class TailCursor:
    """EOF-only cursor; replacement/truncation is a lost generation, never replay."""
    def __init__(self, path):
        self.path = path
        stat = path.stat()
        self.identity = (stat.st_dev, stat.st_ino)
        self.offset = stat.st_size
        self.pending = b""
        with path.open("rb") as source:
            if self.offset:
                source.seek(self.offset - 1)
                self.skip_partial = source.read(1) != b"\n"
            else:
                self.skip_partial = False

    def read(self):
        try:
            with self.path.open("rb") as source:
                stat = os.fstat(source.fileno())
                if (stat.st_dev, stat.st_ino) != self.identity or stat.st_size < self.offset:
                    return [], "source_reset"
                source.seek(self.offset)
                self.pending += source.read(MAX_LINE)
                self.offset = source.tell()
            records = []
            while b"\n" in self.pending:
                line, self.pending = self.pending.split(b"\n", 1)
                if self.skip_partial:
                    self.skip_partial = False
                    continue
                if len(line) > MAX_LINE:
                    return [], "invalid_record"
                try:
                    obj = json.loads(line)
                    if not isinstance(obj, dict):
                        return [], "invalid_record"
                    records.append(obj)
                except (ValueError, UnicodeError):
                    return [], "invalid_record"
            if len(self.pending) > MAX_LINE:
                return [], "invalid_record"
            return records, "readable_no_heartbeat"
        except OSError:
            return [], "source_lost"


def watch(args):
    key = Path(args.key_file).read_bytes()
    current = os.environ.get("CODEX_THREAD_ID")
    paths = [p for p in Path(args.sessions).rglob("*.jsonl") if current and current in p.name]
    if len(paths) != 1:
        raise ValueError("current_rollout_not_unique")
    path = paths[0]
    metadata, _, _, thread = inspect_file(path, key, current)
    if not metadata["desktop_origin"] or not metadata["matches_current_thread"]:
        raise ValueError("desktop_provenance_unconfirmed")
    # EOF baseline prevents old results being replayed as live after every restart.
    cursor = TailCursor(path)
    events = []
    health = "readable_no_heartbeat"
    deadline = time.monotonic() + args.seconds
    while time.monotonic() < deadline:
        records, health = cursor.read()
        if health != "readable_no_heartbeat":
            break
        for obj in records:
            event = normalize_rollout(obj, thread, key, "live_append")
            if event:
                events.append(event)
        time.sleep(0.2)
    write_json(args.output, {"schema": VERSION, "evidence": "actual_desktop_live_append",
                            "captured_at": now(), "session": metadata, "health": health,
                            "events": events, "history_replayed": False})
    print(json.dumps({"live_events": len(events), "health": health, "history_replayed": False}))


def prepare(args):
    root = Path(args.directory).resolve()
    root.mkdir(parents=True, exist_ok=False)
    home = root / "home"
    home.mkdir()
    (root / "hook-events").mkdir()
    (root / "workspace").mkdir()
    (root / "key.bin").write_bytes(secrets.token_bytes(32))
    (home / "config.toml").write_text('cli_auth_credentials_store = "file"\n[analytics]\nenabled = false\n[features]\nhooks = true\n', encoding="utf-8")
    command = subprocess.list2cmdline([sys.executable, str(Path(__file__).resolve()), "hook",
                                     "--output", str(root / "hook-events"), "--key-file", str(root / "key.bin")])
    hooks = {event: [{"hooks": [{"type": "command", "command": command, "commandWindows": command,
                                "async": True, "timeout": 1}]}] for event in sorted(HOOKS)}
    write_json(home / "hooks.json", {"hooks": hooks})
    print(json.dumps({"isolated_home_created": True, "credentials_copied": False,
                      "existing_config_changed": False, "hooks_trusted": False}))


def hook(args):
    # Observational only. Neutral JSON, success even if capture fails; no decisions.
    try:
        data = sys.stdin.buffer.read(MAX_LINE + 1)
        if len(data) <= MAX_LINE:
            event = normalize_hook(json.loads(data), Path(args.key_file).read_bytes())
            if event:
                write_json(Path(args.output) / (str(uuid.uuid4()) + ".json"), event)
    except (OSError, ValueError, TypeError):
        pass
    print("{}")


def isolated_rpc(args):
    root = Path(args.directory).resolve()
    if not (root / "home/config.toml").is_file() or (root / "home/auth.json").exists():
        raise ValueError("isolated_unauthenticated_home_required")
    allowed = {"PATH", "SYSTEMROOT", "WINDIR", "TEMP", "TMP", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "PROGRAMDATA", "PROGRAMFILES", "PROGRAMFILES(X86)", "HOMEDRIVE", "HOMEPATH"}
    env = {k: v for k, v in os.environ.items() if k.upper() in allowed}
    env["CODEX_HOME"] = str(root / "home")
    proc = subprocess.Popen([args.codex, "app-server", "--stdio"], cwd=root / "workspace", env=env,
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                            text=True, encoding="utf-8", creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    replies = queue.Queue(maxsize=64)

    def reader():
        for line in proc.stdout:
            try:
                obj = json.loads(line)
                if isinstance(obj, dict) and obj.get("id") in {1, 2, 3}:
                    replies.put(obj, timeout=1)
            except (ValueError, queue.Full):
                pass

    threading.Thread(target=reader, daemon=True).start()
    report = {"schema": VERSION, "evidence": "isolated_app_server_only", "captured_at": now(),
              "observes_existing_desktop": False, "turn_started": False, "credentials_copied": False}

    def send(obj):
        proc.stdin.write(json.dumps(obj) + "\n")
        proc.stdin.flush()

    def request(method, ident, params):
        send({"method": method, "id": ident, "params": params})
        end = time.monotonic() + 15
        while time.monotonic() < end:
            response = replies.get(timeout=max(0.1, end - time.monotonic()))
            if response.get("id") == ident:
                return response
        raise TimeoutError

    try:
        result = request("initialize", 1, {"clientInfo": {"name": "m2_readonly_probe", "version": "1"}, "capabilities": {"experimentalApi": False}})
        report["initialized"] = "result" in result
        send({"method": "initialized", "params": {}})
        loaded = request("thread/loaded/list", 2, {})
        report["loaded_list_ok"] = "result" in loaded
        report["loaded_count"] = len(loaded.get("result", {}).get("data", []))
        account = request("account/read", 3, {"refreshToken": False})
        report["account_read_ok"] = "result" in account
        report["has_account"] = account.get("result", {}).get("account") is not None
    except (OSError, queue.Empty, TimeoutError):
        report["probe_error"] = "transport_unavailable_or_timeout"
    finally:
        proc.stdin.close()
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.terminate()  # Only the isolated child created above.
            proc.wait(timeout=3)
    write_json(args.output, report)
    print(json.dumps(report))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="mode", required=True)
    p = sub.add_parser("prepare")
    p.add_argument("--directory", required=True)
    p.set_defaults(run=prepare)
    for mode, run in [("sample", sample), ("watch", watch)]:
        p = sub.add_parser(mode)
        p.add_argument("--sessions", required=True)
        p.add_argument("--key-file", required=True)
        p.add_argument("--output", required=True)
        if mode == "sample":
            p.add_argument("--current", action="store_true")
            p.add_argument("--limit", type=int, default=3)
        else:
            p.add_argument("--seconds", type=float, default=30)
        p.set_defaults(run=run)
    p = sub.add_parser("hook")
    p.add_argument("--key-file", required=True)
    p.add_argument("--output", required=True)
    p.set_defaults(run=hook)
    p = sub.add_parser("app-server")
    p.add_argument("--directory", required=True)
    p.add_argument("--codex", required=True)
    p.add_argument("--output", required=True)
    p.set_defaults(run=isolated_rpc)
    args = parser.parse_args()
    try:
        args.run(args)
    except Exception:
        # No exception strings: JSON errors and paths can include private content.
        print("probe_failed; no raw diagnostic payload retained", file=sys.stderr)
        raise SystemExit(1)


if __name__ == "__main__":
    main()
