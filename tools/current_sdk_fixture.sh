#!/usr/bin/env bash
# A disposable, non-economic SDK fixture: this script requires a loopback-only
# network namespace and never uses a shared endpoint, wallet, or installation.
set -euo pipefail
cd "$1"
rnode="$2"
fixture="$3"
python="$4"
export RSURE_FIXTURE_NODE_COMMIT="$5" RSURE_FIXTURE_NODE_DIGEST="$6" RSURE_FIXTURE_SDK_COMMIT="$7"
export RSURE_FIXTURE_NODE=http://127.0.0.1:40403
test -z "$(ip route show default)"
test "$(ip -brief link show | wc -l)" = 1
"$rnode" --version 2>&1 | grep -F "$RSURE_FIXTURE_NODE_COMMIT"
test ! -e .devnet
umask 077
mkdir -p .devnet/genesis
"$python" - <<'PY'
from pathlib import Path
from hashlib import blake2b
from coincurve import PrivateKey
from Crypto.Hash import keccak

# Fresh synthetic-only key; no pre-existing credentials are accessed.
key = PrivateKey()
pub = key.public_key.format(compressed=False)
def hash256(data):
    h = keccak.new(digest_bits=256)
    h.update(data)
    return h.digest()

payload = bytes(4) + hash256(hash256(pub[1:])[-20:])
raw = payload + blake2b(payload, digest_size=32).digest()[:4]
alphabet = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"
number = int.from_bytes(raw, "big")
encoded = ""
while number:
    number, digit = divmod(number, 58)
    encoded = alphabet[digit] + encoded
address = "1" * (len(raw) - len(raw.lstrip(bytes(1)))) + encoded
directory = Path(".devnet/genesis")
(directory / "validator.key").write_text(key.secret.hex() + "\n")
(directory / "bonds.txt").write_text(pub.hex() + " 100\n")
(directory / "wallets.txt").write_text(address + ",1000000000000\n")
PY
export RSURE_FIXTURE_KEY="$(cat .devnet/genesis/validator.key)"
"$rnode" run -s --dev-mode --autopropose --no-upnp --host 127.0.0.1 --api-host 127.0.0.1 \
  --data-dir "$PWD/.devnet/node" --bonds-file "$PWD/.devnet/genesis/bonds.txt" \
  --wallets-file "$PWD/.devnet/genesis/wallets.txt" \
  --validator-private-key-path "$PWD/.devnet/genesis/validator.key" \
  --deployer-private-key "$RSURE_FIXTURE_KEY" > .devnet/node.log 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true' EXIT
for i in $(seq 1 90); do
  kill -0 "$pid"
  if curl -fsS "$RSURE_FIXTURE_NODE/api/blocks/0/0" | jq -e 'any(.[]; .blockNumber == 0 and (.blockHash | length) == 64)' >/dev/null; then break; fi
  sleep 2
done
export RSURE_FIXTURE_GENESIS="$(curl -fsS "$RSURE_FIXTURE_NODE/api/blocks/0/0" | jq -er '[.[] | select(.blockNumber == 0 and (.blockHash | test("^[0-9a-fA-F]{64}$"))) | .blockHash] | unique | if length == 1 then .[0] else error("genesis not unique") end')"
"$fixture" --ignored --nocapture --test-threads=1
