"""Pure, no-network regression controls for the isolated insurance driver."""
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "harness"))
import current_fixture_driver as driver

GENESIS = "12" * 32
IDENTITY = {"networkId": "local-fixture", "shardId": "/root", "genesisHash": GENESIS}
GOOD = {
    "deployId": "ab" * 70, "genesisHash": GENESIS, "shardId": "/root",
    "blockHash": "34" * 32, "blockNumber": 6,
    "finalized": True, "errored": False, "result": [{"ExprInt": {"data": 1}}],
}


def responses():
    return {
        "status": {"networkId": "local-fixture", "shardId": "/root"},
        "v1/shards": {"primaryShard": "/root", "shards": [
            {"shardId": "/root", "primary": True, "genesisHash": GENESIS}]},
        "blocks/0/0": [{"blockNumber": 0, "blockHash": GENESIS, "shardId": "/root"}],
    }


class DriverTests(unittest.TestCase):
    def setUp(self):
        self.env = patch.dict(os.environ, {
            "RSURE_CURRENT_NETWORK": IDENTITY["networkId"],
            "RSURE_CURRENT_GENESIS": GENESIS,
        }, clear=True)
        self.env.start()
        self.addCleanup(self.env.stop)

    def test_current_identity_is_fresh_and_exact(self):
        self.assertTrue(driver.enabled())  # partial configuration cannot fall through
        base = responses()
        self.assertEqual(driver.identity(base.__getitem__), IDENTITY)
        for path, invalid in [
            ("status", {"networkId": "other", "shardId": "/root"}),
            ("v1/shards", {"primaryShard": "/root", "shards": []}),
            ("v1/shards", {"primaryShard": "/root", "shards": [
                {"shardId": "/root", "primary": True, "genesisHash": "ff" * 32}]}),
            ("blocks/0/0", [{"blockNumber": 0, "blockHash": "ff" * 32, "shardId": "/root"}]),
        ]:
            with self.subTest(path=path):
                with self.assertRaises(driver.CurrentFixtureError):
                    driver.identity({**base, path: invalid}.__getitem__)
        with self.assertRaises(driver.CurrentFixtureError):
            driver.require_endpoints("https://outside.invalid", driver.ADMIN)

    def test_nonfinal_or_wrong_chain_is_not_a_receipt(self):
        self.assertEqual(driver.receipt(GOOD, IDENTITY), (GOOD["deployId"], GOOD["result"]))
        for bad in ({"finalized": False}, {"errored": True}, {"blockNumber": True},
                    {"blockHash": "unknown"}, {"genesisHash": "ff" * 32},
                    {"shardId": "/other"}, {"result": None}, {"deployId": "unknown"}):
            with self.subTest(bad=bad), self.assertRaises(driver.CurrentFixtureError):
                driver.receipt({**GOOD, **bad}, IDENTITY)

    def test_no_helper_on_mismatch_and_no_replay_of_uncertain_response(self):
        with tempfile.TemporaryDirectory() as directory:
            helper = Path(directory) / "fixture-helper"
            helper.write_bytes(b"dummy, never executed")
            helper.chmod(0o700)
            os.environ["RSURE_CURRENT_RECEIPT_DRIVER"] = str(helper)
            ledger = Path(directory) / "receipts.jsonl"
            os.environ["RSURE_CURRENT_RECEIPT_LEDGER"] = str(ledger)
            os.environ["RSURE_CURRENT_DRIVER_SHA256"] = hashlib.sha256(helper.read_bytes()).hexdigest()
            calls = []
            def mock_run(args, **kwargs):
                calls.append(args)
                return subprocess.CompletedProcess(args, 0, json.dumps(GOOD), "")
            def mismatch(*_):
                raise driver.CurrentFixtureError("stale genesis")
            with self.assertRaises(driver.CurrentFixtureError):
                driver.submit(driver.NODE, driver.ADMIN, "Nil", "synthetic", 1, 1,
                              check=mismatch, run=mock_run)
            self.assertEqual(calls, [])
            self.assertEqual(driver.submit(driver.NODE, driver.ADMIN, "Nil", "synthetic", 1, 1,
                                           check=lambda *_: IDENTITY, run=mock_run),
                             (GOOD["deployId"], GOOD["result"]))
            self.assertEqual(len(calls), 1)
            evidence = json.loads(ledger.read_text())
            self.assertEqual(evidence["deployId"], GOOD["deployId"])
            self.assertNotIn("synthetic", ledger.read_text())
            def unknown(args, **kwargs):
                calls.append(args)
                return subprocess.CompletedProcess(args, 0, "not a receipt", "")
            with self.assertRaisesRegex(driver.CurrentFixtureError, "do not resubmit"):
                driver.submit(driver.NODE, driver.ADMIN, "Nil", "synthetic", 1, 1,
                              check=lambda *_: IDENTITY, run=unknown)
            self.assertEqual(len(calls), 2, "one attempt only")
            self.assertEqual(len(ledger.read_text().splitlines()), 1)
            os.environ["RSURE_CURRENT_DRIVER_SHA256"] = "ff" * 32
            with self.assertRaisesRegex(driver.CurrentFixtureError, "digest mismatch"):
                driver.submit(driver.NODE, driver.ADMIN, "Nil", "synthetic", 1, 1,
                              check=lambda *_: IDENTITY, run=mock_run)
            self.assertEqual(len(calls), 2)

    def test_rail_pin_rejects_stale_manifest_or_source(self):
        with tempfile.TemporaryDirectory() as directory:
            rail = Path(directory)
            manifest = rail / "manifest.json"
            root = "rho:id:synthetic"
            manifest.write_text(json.dumps({"root_uri": root}))
            source = "ab" * 20
            digest = hashlib.sha256(manifest.read_bytes()).hexdigest()
            os.environ.update(RSURE_CURRENT_RAIL_SHA=source,
                              RSURE_CURRENT_RAIL_ROOT=root,
                              RSURE_CURRENT_RAIL_MANIFEST_SHA256=digest)
            with patch.object(driver.subprocess, "run") as run:
                run.return_value.stdout = source + "\n"
                self.assertEqual(driver.rail_pin(rail, manifest)["source"], source)
                manifest.write_text(json.dumps({"root_uri": "rho:id:stale"}))
                with self.assertRaises(driver.CurrentFixtureError):
                    driver.rail_pin(rail, manifest)
                run.return_value.stdout = "00" * 20 + "\n"
                with self.assertRaises(driver.CurrentFixtureError):
                    driver.rail_pin(rail, manifest)


if __name__ == "__main__":
    unittest.main()
