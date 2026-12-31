"""Explicit loopback-only current-node qualification driver.

The separately compiled Rust SDK helper signs each term with the reviewed
genesis and requires exact finalized inclusion. No real wallet or public
endpoint can be selected; the historical Docker harness is a separate path.
"""
from __future__ import annotations

import hashlib
import fcntl
from functools import lru_cache
import json
import os
import re
import subprocess
import urllib.request
from pathlib import Path
from typing import Callable

NODE = "http://127.0.0.1:40403"
ADMIN = "http://127.0.0.1:40405"
HEX64 = re.compile(r"[0-9a-f]{64}")
HEX40 = re.compile(r"[0-9a-f]{40}")
DEPLOY = re.compile(r"[0-9a-f]{100,300}")
CURRENT_VARS = (
    "RSURE_CURRENT_RECEIPT_DRIVER", "RSURE_CURRENT_DRIVER_SHA256",
    "RSURE_CURRENT_GENESIS", "RSURE_CURRENT_NETWORK",
    "RSURE_CURRENT_RAIL_SHA", "RSURE_CURRENT_RAIL_ROOT", "RSURE_CURRENT_RAIL_MANIFEST_SHA256",
    "RSURE_CURRENT_RGEN_SHA", "RSURE_CURRENT_RGEN_ROOT", "RSURE_CURRENT_RGEN_MANIFEST_SHA256",
    "RSURE_CURRENT_RECEIPT_LEDGER",
)


class CurrentFixtureError(RuntimeError):
    pass


def enabled() -> bool:
    # Partial explicit current settings are an error, never a silent legacy fallthrough.
    return any(name in os.environ for name in CURRENT_VARS)


def _required(name: str) -> str:
    value = os.environ.get(name, "")
    if not value:
        raise CurrentFixtureError(f"missing {name} for current isolated fixture")
    return value


def require_endpoints(node: str, admin: str) -> None:
    if node != NODE or admin != ADMIN:
        raise CurrentFixtureError("current fixture requires the exact loopback endpoints")


def require_namespace() -> None:
    links = subprocess.run(["ip", "-brief", "link", "show"], check=True,
                           text=True, capture_output=True).stdout.splitlines()
    routes = subprocess.run(["ip", "route", "show", "default"], check=True,
                            text=True, capture_output=True).stdout.strip()
    if len(links) != 1 or links[0].split()[0] != "lo" or routes:
        raise CurrentFixtureError("current fixture requires a disposable loopback-only namespace")


class _NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        raise CurrentFixtureError("current fixture refuses redirected requests")


def http_json(method: str, url: str, body=None, timeout: float = 30.0):
    if not (url.startswith(NODE + "/api/") or url.startswith(ADMIN + "/api/")):
        raise CurrentFixtureError("current fixture refuses non-loopback request")
    data = json.dumps(body).encode() if body is not None else None
    request = urllib.request.Request(url, data=data, method=method,
                                     headers={"Content-Type": "application/json"})
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), _NoRedirect())
    with opener.open(request, timeout=timeout) as response:
        raw = response.read().decode()
        return json.loads(raw) if raw.strip() else {}


def identity(read: Callable[[str], object]) -> dict:
    network = _required("RSURE_CURRENT_NETWORK")
    genesis = _required("RSURE_CURRENT_GENESIS")
    if network.startswith(("testnet", "playground")) or not HEX64.fullmatch(genesis):
        raise CurrentFixtureError("invalid synthetic fixture identity")
    status = read("status")
    topology = read("v1/shards")
    zero = read("blocks/0/0")
    if not isinstance(status, dict) or status.get("networkId") != network or status.get("shardId") != "/root":
        raise CurrentFixtureError("current fixture status does not match reviewed identity")
    if not isinstance(topology, dict) or topology.get("primaryShard") != "/root":
        raise CurrentFixtureError("current fixture primary shard mismatch")
    rows = topology.get("shards", [])
    if not isinstance(rows, list):
        raise CurrentFixtureError("current fixture topology is malformed")
    primary = [r for r in rows if isinstance(r, dict) and r.get("shardId") == "/root"]
    if len(primary) != 1 or primary[0].get("primary") is not True or primary[0].get("genesisHash") != genesis:
        raise CurrentFixtureError("current fixture topology genesis mismatch")
    if (not isinstance(zero, list) or len(zero) != 1 or not isinstance(zero[0], dict)
            or type(zero[0].get("blockNumber")) is not int or zero[0].get("blockNumber") != 0 or zero[0].get("blockHash") != genesis
            or zero[0].get("shardId") != "/root"):
        raise CurrentFixtureError("current fixture height-zero genesis mismatch")
    return {"networkId": network, "shardId": "/root", "genesisHash": genesis}


def checked_identity(node: str, admin: str) -> dict:
    require_endpoints(node, admin)
    require_namespace()
    return identity(lambda path: http_json("GET", NODE + "/api/" + path))


def receipt(value: object, expected: dict) -> tuple[str, list]:
    if not isinstance(value, dict):
        raise CurrentFixtureError("current receipt is malformed")
    deploy_id = value.get("deployId")
    block = value.get("blockHash")
    height = value.get("blockNumber")
    if (not isinstance(deploy_id, str) or not DEPLOY.fullmatch(deploy_id)
            or not isinstance(block, str) or not HEX64.fullmatch(block)
            or type(height) is not int or height < 1
            or value.get("finalized") is not True or value.get("errored") is not False
            or value.get("shardId") != expected["shardId"]
            or value.get("genesisHash") != expected["genesisHash"]
            or not isinstance(value.get("result"), list)):
        raise CurrentFixtureError(f"unverified current receipt: {deploy_id}")
    return deploy_id, value["result"]


@lru_cache(maxsize=4)
def _driver_digest(path: str, size: int, mtime_ns: int, inode: int) -> str:
    with open(path, "rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def submit(node: str, admin: str, term: str, secret: str, phlo_limit: int, phlo_price: int,
           *, check=checked_identity, run=subprocess.run) -> tuple[str, list]:
    expected = check(node, admin)
    helper = Path(_required("RSURE_CURRENT_RECEIPT_DRIVER")).resolve(strict=True)
    if not helper.is_file() or not os.access(helper, os.X_OK):
        raise CurrentFixtureError("current receipt helper is not executable")
    expected_digest = _required("RSURE_CURRENT_DRIVER_SHA256")
    stat = helper.stat()
    if (not HEX64.fullmatch(expected_digest)
            or _driver_digest(str(helper), stat.st_size, stat.st_mtime_ns, stat.st_ino) != expected_digest):
        raise CurrentFixtureError("current receipt helper digest mismatch")
    # Only synthetic, ephemeral key material; do not inherit service credentials.
    env = {
        "PATH": "/usr/local/bin:/usr/bin:/bin",
        "RSURE_CURRENT_NODE": NODE,
        "RSURE_CURRENT_GENESIS": expected["genesisHash"],
        "RSURE_CURRENT_NETWORK": expected["networkId"],
        "RSURE_CURRENT_SIGNER": secret,
        "RSURE_CURRENT_PHLO_LIMIT": str(phlo_limit),
        "RSURE_CURRENT_PHLO_PRICE": str(phlo_price),
    }
    result = run([str(helper)], input=term, text=True, capture_output=True, env=env, timeout=180)
    if result.returncode != 0:
        raise CurrentFixtureError("current SDK deploy failed/uncertain: " + result.stderr.strip()[:1500])
    try:
        value = json.loads(result.stdout)
    except ValueError as error:
        raise CurrentFixtureError("current SDK did not return a receipt; do not resubmit") from error
    checked = receipt(value, expected)
    if check(node, admin) != expected:
        raise CurrentFixtureError(f"current chain changed while verifying {checked[0]}")
    # Never log private keys or term/result payloads, only exact receipt metadata.
    ledger = Path(_required("RSURE_CURRENT_RECEIPT_LEDGER"))
    record = {
        "deployId": checked[0],
        "termSha256": hashlib.sha256(term.encode()).hexdigest(),
        "networkId": expected["networkId"],
        "genesisHash": expected["genesisHash"],
        "shardId": expected["shardId"],
        "blockHash": value["blockHash"],
        "blockNumber": value["blockNumber"],
        "verified": True,
    }
    try:
        with ledger.open("a", encoding="utf-8") as stream:
            fcntl.flock(stream, fcntl.LOCK_EX)
            stream.write(json.dumps(record, sort_keys=True) + "\n")
            stream.flush()
            os.fsync(stream.fileno())
    except OSError as error:
        raise CurrentFixtureError(f"receipt {checked[0]} proved but ledger write failed; do not resubmit") from error
    return checked


def dependency_pin(kind: str, rail: Path, manifest: Path) -> dict:
    if kind not in {"RAIL", "RGEN"}:
        raise CurrentFixtureError("unsupported dependency pin")
    sha = _required(f"RSURE_CURRENT_{kind}_SHA")
    root = _required(f"RSURE_CURRENT_{kind}_ROOT")
    digest = _required(f"RSURE_CURRENT_{kind}_MANIFEST_SHA256")
    if not HEX40.fullmatch(sha) or not HEX64.fullmatch(digest) or not root.startswith("rho:id:"):
        raise CurrentFixtureError(f"malformed qualified {kind} pin")
    actual = subprocess.run(["git", "-C", str(rail), "rev-parse", "HEAD"],
                            check=True, text=True, capture_output=True).stdout.strip()
    if actual != sha:
        raise CurrentFixtureError(f"{kind} checkout differs from qualified exact pin")
    subprocess.run(["git", "-C", str(rail), "diff", "--quiet", "HEAD", "--",
                    "contracts", "crates", "Cargo.toml", "Cargo.lock", "harness", "tools", "Makefile"],
                   check=True)
    if not manifest.resolve().is_relative_to(rail.resolve()):
        raise CurrentFixtureError(f"{kind} manifest is outside the qualified checkout")
    data = manifest.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest or json.loads(data).get("root_uri") != root:
        raise CurrentFixtureError(f"{kind} manifest differs from the verified isolated fixture")
    return {"source": sha, "rootUri": root, "manifestSha256": digest}


def rail_pin(rail: Path, manifest: Path) -> dict:
    return dependency_pin("RAIL", rail, manifest)


def rgen_pin(rgen: Path, manifest: Path) -> dict:
    return dependency_pin("RGEN", rgen, manifest)
