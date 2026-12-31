#!/usr/bin/env bash
# One exact, disposable current-node campaign: no public endpoint, real funds,
# source mutation, legacy D-1 fallback, or reuse of a historical installation.
set -euo pipefail
rsure=$(realpath "$1")
rail=$(realpath "$2")
rgen=$(realpath "$3")
rnode=$(realpath "$4")
driver=$(realpath "$5")
rail_pin="$6"
rgen_pin="$7"
rsure_pin="$8"
export RCASH_DIR="$rail" RGEN_DIR="$rgen"
test "$(git -C "$rail" rev-parse HEAD)" = "$rail_pin"
test "$(git -C "$rgen" rev-parse HEAD)" = "$rgen_pin"
test "$(git -C "$rsure" rev-parse HEAD)" = "$rsure_pin"
test -x "$driver"
test "$(ip -brief link show | wc -l)" = 1
test -z "$(ip route show default)"
"$rnode" --version 2>&1 | grep -F 54bcb4c041f63dd7fbd5042de56acbf610bf3f8d
echo "7c11b0bc8115936120c70489d4bfc0d4f319d0c776ed5e4616335a42016e848c  $rnode" | sha256sum -c -
umask 077
for repo in "$rsure" "$rail" "$rgen"; do
  test ! -e "$repo/.devnet"
  mkdir -p "$repo/.devnet"
done
mkdir -p "$rail/.devnet/genesis"
(
  cd "$rail"
  .venv/bin/python tools/keygen.py --out .devnet/keys.json --count 22
  # Preserve the existing named and numbered actors; add the distinct escrow fixture role.
  .venv/bin/python tools/keygen.py --out .devnet/keys.json --names escrow-payee --count 1
)
(
  cd "$rgen"
  .venv/bin/python tools/keygen.py --out .devnet/keys.json
)
(
  cd "$rail"
  .venv/bin/python - "$rgen/.devnet/keys.json" <<'PY'
import json, sys
from pathlib import Path
from tools.keygen import DEPLOYER_KEY, DEPLOYER_ADDR, public_key
genesis = Path(".devnet/genesis")
(genesis / "validator.key").write_text(DEPLOYER_KEY + "\n")
(genesis / "bonds.txt").write_text(public_key(DEPLOYER_KEY).hex() + " 100\n")
rail = json.loads(Path(".devnet/keys.json").read_text())
rgen = json.loads(Path(sys.argv[1]).read_text())
assert rail["deployer"]["address"] == DEPLOYER_ADDR == rgen["deployer"]["address"]
# Dedicated fresh syndicate owners and the separate insured must be funded at genesis.
roles = ["business", "deployer", "escrow-payee", "key15", "key16", "key17"]
assert len({rail[name]["address"] for name in roles}) == len(roles)
addresses = sorted({key["address"] for keys in (rail, rgen) for key in keys.values()})
(genesis / "wallets.txt").write_text("".join(address + ",1000000000000\n" for address in addresses))
PY
)
export RCASH_NET=devnet RCASH_REMOTE=1 RCASH_NODE=http://127.0.0.1:40403 RCASH_SHARD=/root
export RCASH_DEPLOY_TIMEOUT=120 RCASH_FINALITY_TIMEOUT=120 RCASH_REQUIRE_VERIFIED_RECEIPT=1
unset RCASH_SIGNING RCASH_GENESIS RCASH_NETWORK_ID
"$rnode" run -s --dev-mode --autopropose --network-id rsure-current-fixture --no-upnp --host 127.0.0.1 --api-host 127.0.0.1 --api-port-admin-http 40405 \
  --data-dir "$rail/.devnet/node" --bonds-file "$rail/.devnet/genesis/bonds.txt" \
  --wallets-file "$rail/.devnet/genesis/wallets.txt" \
  --validator-private-key-path "$rail/.devnet/genesis/validator.key" \
  --deployer-private-key "$(cat "$rail/.devnet/genesis/validator.key")" > "$rsure/.devnet/node.log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true' EXIT
for i in $(seq 1 90); do
  kill -0 "$pid"
  if curl -fsS "$RCASH_NODE/api/blocks/0/0" | jq -e 'any(.[]; .blockNumber == 0 and (.blockHash | length) == 64)' >/dev/null; then break; fi
  sleep 2
done
export RCASH_GENESIS="$(curl -fsS "$RCASH_NODE/api/blocks/0/0" | jq -er '[.[] | select(.blockNumber == 0 and (.blockHash | test("^[0-9a-f]{64}$"))) | .blockHash] | unique | if length == 1 then .[0] else error("genesis not unique") end')"
export RCASH_NETWORK_ID="$(curl -fsS "$RCASH_NODE/api/status" | jq -er 'select(.shardId == "/root") | .networkId | select(length > 0)')"
export RSURE_CURRENT_NETWORK="$RCASH_NETWORK_ID" RSURE_CURRENT_GENESIS="$RCASH_GENESIS"
export RSURE_CURRENT_RECEIPT_DRIVER="$driver"
export RSURE_CURRENT_DRIVER_SHA256="$(sha256sum "$driver" | cut -d' ' -f1)"
export RSURE_CURRENT_RECEIPT_LEDGER="$rsure/.devnet/current-receipts.jsonl"
export RSURE_CURRENT_RAIL_SHA="$rail_pin" RSURE_CURRENT_RGEN_SHA="$rgen_pin"
(
  cd "$rsure"
  .venv/bin/python - <<'PY'
from harness import current_fixture_driver as driver
print(driver.checked_identity(driver.NODE, driver.ADMIN))
PY
)
(
  cd "$rail"
  .venv/bin/python harness/install_testnet.py --node "$RCASH_NODE" --keys .devnet/keys.json \
    --admin-keys .devnet/keys.json --ops .devnet/ops --state .devnet/v3-install.json \
    --manifest deployments/devnet-v4.json --min-lock-blocks 10 --fresh
  jq -e '.steps | .["51_lock"] as $lock | .["51_pool"] as $pool |
    ($lock.deploy_id | type == "string" and length > 0) and
    ($pool.deploy_id | type == "string" and length > 0) and
    ($lock.block | type == "string" and length == 64) and
    ($pool.block | type == "string" and length == 64)' .devnet/v3-install.json >/dev/null
)
export RSURE_CURRENT_RAIL_ROOT="$(jq -er '.root_uri | select(startswith("rho:id:"))' "$rail/deployments/devnet-v4.json")"
export RSURE_CURRENT_RAIL_MANIFEST_SHA256="$(sha256sum "$rail/deployments/devnet-v4.json" | cut -d' ' -f1)"
export RGEN_KEYS="$rgen/.devnet/keys.json"
export RGEN_NETWORK_ID="$RCASH_NETWORK_ID" RGEN_GENESIS="$RCASH_GENESIS"
"$rgen/.venv/bin/python" "$rsure/tools/current_rgen_install.py"
export RSURE_CURRENT_RGEN_MANIFEST="$rgen/deployments/devnet.json"
export RSURE_CURRENT_RGEN_ROOT="$(jq -er 'select(.install.status=="complete") | .root_uri | select(startswith("rho:id:"))' "$RSURE_CURRENT_RGEN_MANIFEST")"
export RSURE_CURRENT_RGEN_MANIFEST_SHA256="$(sha256sum "$RSURE_CURRENT_RGEN_MANIFEST" | cut -d' ' -f1)"
test "$RSURE_CURRENT_RAIL_ROOT" != "$RSURE_CURRENT_RGEN_ROOT"
(
  cd "$rsure"
  .venv/bin/python tools/keygen.py --from-path "$rail/.devnet/keys.json" --out .devnet/keys.json
  export RSURE_NODE=http://127.0.0.1:40403 RSURE_ADMIN=http://127.0.0.1:40405 RSURE_SHARD=/root
  export RSHARE_NODE="$RSURE_NODE" RSHARE_ADMIN="$RSURE_ADMIN" RSHARE_SHARD="$RSURE_SHARD"
  export RSURE_KEYS="$PWD/.devnet/keys.json" RSHARE_KEYS="$PWD/.devnet/keys.json"
  .venv/bin/python harness/install.py --node "$RSURE_NODE"
  jq -e --arg genesis "$RSURE_CURRENT_GENESIS" --arg rail "$rail_pin" --arg rgen "$rgen_pin" '
    .chainIdentity.genesisHash == $genesis and .railQualification.source == $rail and .rgenQualification.source == $rgen
  ' deployments/devnet.json >/dev/null
  RSURE_CURRENT_NODE="$RSURE_NODE" "$driver" --verify-manifest deployments/devnet.json \
    | tee .devnet/verified-installation.json \
    | jq -e --arg genesis "$RSURE_CURRENT_GENESIS" '.genesisHash == $genesis and .verifiedComponents == 21' >/dev/null
  # One run covers all 41 suites, including the three integrated journeys.
  # Keep the historical aggregate in the source tree out of this fresh run.
  test ! -e deployments/suite-results.json
  test -z "$(find deployments -name 'suite-result-*.json' -print -quit)"
  RSURE_SUITE_TIMEOUT=2400 make unit-all PY=.venv/bin/python
  jq -e '[.results[] | .status == "pass"] | length == 41 and all' deployments/suite-results.json
  .venv/bin/python - <<'PY'
import json, os
from pathlib import Path
from harness.run_suites import SUITES
results = json.loads(Path("deployments/suite-results.json").read_text())["results"]
assert [row["suite"] for row in results] == list(SUITES)
assert all(row["returncode"] == row["failed"] == 0 and
           row["passed"] == row["assertions"] > 0 for row in results)
ledger = Path(".devnet/current-receipts.jsonl")
rows = [json.loads(line) for line in ledger.read_text().splitlines()]
assert rows and all(row["verified"] and row["genesisHash"] == os.environ["RSURE_CURRENT_GENESIS"] for row in rows)
assert len({row["deployId"] for row in rows}) == len(rows)
print(json.dumps({"verifiedReceiptCount": len(rows), "genesisHash": os.environ["RSURE_CURRENT_GENESIS"],
                  "railSource": os.environ["RSURE_CURRENT_RAIL_SHA"], "rgenSource": os.environ["RSURE_CURRENT_RGEN_SHA"]}))
PY
)
