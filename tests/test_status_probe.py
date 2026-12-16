"""Synthetic contract tests; passing these does not prove desktop integration."""
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from status_probe import Replay, TailCursor, normalize_hook, normalize_rollout, normalize_rpc

KEY = b"synthetic-test-key"


def event(kind, second=1, thread="fixture-thread", turn="fixture-turn", evidence="live_append", **extra):
    return normalize_rollout({"type": "event_msg", "timestamp": f"2026-09-24T00:00:{second:02d}Z",
                              "payload": {"type": kind, "turn_id": turn, **extra}}, thread, KEY, evidence)


class StateTests(unittest.TestCase):
    def setUp(self):
        self.r = Replay()

    def state(self):
        return self.r.report()["turns"][0]["state"]

    def test_start_and_complete(self):
        self.r.feed(event("task_started"))
        self.assertEqual(self.state(), "running_candidate")
        self.r.feed(event("task_complete", 2))
        self.assertEqual((self.state(), self.r.alerts), ("completed", 1))

    def test_command_failure_not_turn_failure(self):
        self.r.feed(event("task_started"))
        self.r.feed(event("item_completed", 2, item={"type": "CommandExecution", "exit_code": 1}))
        self.assertEqual(self.state(), "running_candidate")
        self.r.feed(event("task_complete", 3))
        self.assertEqual(self.state(), "completed")

    def test_explicit_turn_error_is_failed_and_does_not_retain_error_body(self):
        self.r.feed(event("task_started"))
        failed = event("task_complete", 2, error={"message": "PRIVATE_ERROR", "codex_error_info": "server_overloaded"})
        self.assertEqual(failed["kind"], "failed")
        self.assertNotIn("PRIVATE_ERROR", json.dumps(failed))
        self.r.feed(failed)
        self.r.feed(failed)
        self.assertEqual((self.state(), self.r.alerts), ("failed", 1))
        self.assertEqual(event("task_complete", error=None)["kind"], "completed")
        self.assertEqual(event("task_complete", error={})["kind"], "unknown")

    def test_duplicate_across_history_and_live(self):
        self.r.feed(event("task_started"))
        self.r.feed(event("task_complete", 2, evidence="historical"))
        self.r.feed(event("task_complete", 2))
        self.assertEqual((self.r.duplicates, self.r.alerts), (1, 0))

    def test_terminal_repeat_and_conflict(self):
        for e in [event("task_started"), event("task_complete", 2), event("task_complete", 3)]:
            self.r.feed(e)
        self.assertEqual(self.r.alerts, 1)
        self.r.feed(event("turn_aborted", 4))
        self.assertEqual(self.state(), "unknown")

    def test_out_of_order_cannot_recover_from_terminal(self):
        for e in [event("task_started", 3), event("task_started", 1), event("task_complete", 4)]:
            self.r.feed(e)
        self.assertEqual((self.state(), self.r.alerts, self.r.out_of_order), ("unknown", 0, 1))

    def test_history_open_turn_not_current_running(self):
        self.r.feed(event("task_started", evidence="historical"))
        self.assertEqual((self.state(), self.r.alerts), ("unknown", 0))
        self.r.feed(event("task_complete", 2))
        self.assertEqual(self.r.alerts, 0)

    def test_missing_start_and_timestamp(self):
        self.r.feed(event("task_complete"))
        self.assertEqual(self.state(), "unknown")
        e = event("task_started", turn="other")
        e["timestamp"] = None
        self.r.feed(e)
        self.assertEqual(self.r.alerts, 0)

    def test_source_loss_invalidates_pending_turn(self):
        for e in [event("task_started"), {"kind": "source_lost"}, event("task_complete", 2)]:
            self.r.feed(e)
        self.assertEqual((self.state(), self.r.alerts), ("unknown", 0))

    def test_multisession_same_turn_id_isolated(self):
        for e in [event("task_started", thread="a"), event("task_started", thread="b"), event("task_complete", 2, thread="a")]:
            self.r.feed(e)
        self.assertEqual(sorted(s["state"] for s in self.r.report()["turns"]), ["completed", "running_candidate"])

    def test_stop_approval_and_rpc_do_not_assert_desktop_state(self):
        for name in ["Stop", "PermissionRequest", "Interrupt"]:
            self.r.feed(normalize_hook({"hook_event_name": name, "session_id": "a", "turn_id": "b"}, KEY))
        self.r.feed(normalize_rpc({"method": "turn/completed", "params": {"threadId": "a", "turn": {"id": "b", "status": "failed"}}}, KEY))
        self.assertEqual(self.r.report()["turns"], [])

    def test_privacy_allowlist_and_missing_identifiers(self):
        secret = "SENSITIVE_SENTINEL"
        inputs = json.loads((Path(__file__).parent / "fixtures/status-probe-synthetic.json").read_text(encoding="utf-8"))
        out = [normalize_rollout(inputs["rollout"], "fixture-thread", KEY, "historical"),
               normalize_hook(inputs["hook"], KEY), normalize_rpc(inputs["rpc"], KEY)]
        serialized = json.dumps(out)
        self.assertNotIn(secret, serialized)
        self.assertNotIn("fixture-thread", serialized)
        self.assertIsNone(event("task_started", turn=None))
        self.assertIsNone(event("task_started", thread_id="different"))


class CursorTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name) / "session.jsonl"
        self.path.write_bytes(b'{"old":true}\n')
        self.cursor = TailCursor(self.path)

    def append(self, data):
        with self.path.open("ab") as out:
            out.write(data)

    def test_restart_skips_history(self):
        self.append(b'{"new":true}\n')
        self.assertEqual(self.cursor.read()[0], [{"new": True}])
        self.assertEqual(TailCursor(self.path).read()[0], [])

    def test_partial_write(self):
        self.append(b'{"new":')
        self.assertEqual(self.cursor.read()[0], [])
        self.append(b'true}\n')
        self.assertEqual(self.cursor.read()[0], [{"new": True}])

    def test_start_during_partial_skips_old_record(self):
        self.append(b'{"oldpartial":')
        cursor = TailCursor(self.path)
        self.append(b'true}\n{"new":true}\n')
        self.assertEqual(cursor.read()[0], [{"new": True}])

    def test_truncation(self):
        self.path.write_bytes(b'')
        self.assertEqual(self.cursor.read()[1], "source_reset")

    def test_replacement(self):
        other = self.path.with_suffix(".new")
        other.write_bytes(b'{"different":true}\n')
        other.replace(self.path)
        self.assertEqual(self.cursor.read()[1], "source_reset")

    def test_missing_source(self):
        self.path.unlink()
        self.assertEqual(self.cursor.read()[1], "source_lost")

    def test_malformed_record(self):
        self.append(b'not-json\n')
        self.assertEqual(self.cursor.read()[1], "invalid_record")


if __name__ == "__main__":
    unittest.main()
