"""Run the exact qualified RGen installer on the existing synthetic node.

Only transport is adapted. Install order, RGen term bytes, root verification,
and manifest production remain the source-pinned installer implementation.
"""
import importlib
import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))
import current_fixture_driver as driver


def main():
    rgen = Path(os.environ["RGEN_DIR"]).resolve(strict=True)
    expected = os.environ["RSURE_CURRENT_RGEN_SHA"]
    source = subprocess.run(["git", "-C", str(rgen), "rev-parse", "HEAD"],
                            check=True, capture_output=True, text=True).stdout.strip()
    if source != expected:
        raise SystemExit("RGen source is not the exact qualified candidate")
    driver.checked_identity(driver.NODE, driver.ADMIN)
    os.chdir(rgen)
    os.environ["RGEN_NODE"] = driver.NODE
    os.environ["RGEN_ADMIN"] = driver.ADMIN
    os.environ["RGEN_SHARD"] = "/root"
    os.environ.pop("RGEN_REMOTE", None)
    sys.path.insert(0, str(rgen / "harness"))
    node = importlib.import_module("deploy")
    installer = importlib.import_module("install")
    for module in (node, installer):
        if not Path(module.__file__).resolve().is_relative_to(rgen / "harness"):
            raise SystemExit("unexpected RGen source module")

    def verified_deploy(term, secret, **kwargs):
        if kwargs.keys() - {"phlo_limit", "phlo_price"}:
            raise driver.CurrentFixtureError("RGen attempted an unsupported unverified deploy path")
        return driver.submit(driver.NODE, driver.ADMIN, term, secret,
                             kwargs.get("phlo_limit", node.PHLO_LIMIT),
                             kwargs.get("phlo_price", node.PHLO_PRICE))

    def prohibited(*args, **kwargs):
        raise driver.CurrentFixtureError("raw, legacy or external RGen submission refused")

    node.deploy_and_wait = verified_deploy
    node.deploy = prohibited
    node.docker_exec = prohibited
    node.propose = prohibited
    node.http_json = driver.http_json
    result = installer.main(["--node", driver.NODE, "--fresh"])
    if result != 0:
        return result
    manifest = rgen / "deployments" / "devnet.json"
    document = json.loads(manifest.read_text())
    if (not document.get("root_uri", "").startswith("rho:id:")
            or document.get("install", {}).get("status") != "complete"
            or not document.get("components")):
        raise SystemExit("RGen did not produce a complete verified fixture manifest")
    driver.checked_identity(driver.NODE, driver.ADMIN)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
