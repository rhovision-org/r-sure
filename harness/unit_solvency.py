#!/usr/bin/env python3
"""Solvency ratio: leverage capacity, the withdrawal cushion and ratio changes."""

import json
import sys

import actors
import assertions as A
import placement_fixture as F
import preflight


def main() -> int:
    if not preflight.require_devnet("solvency"):
        print("not_run: devnet unavailable")
        return 2
    try:
        # The default is full collateralization: the ratio changes nothing.
        full = F.started("solvfull", capital=7000)
        fcap = full.syndicate_capacity()
        A.cover('Syndicate@"capacity"', "success")
        A.expect("default solvency", fcap.get("solvencyBps"), 10000)
        A.expect("default capacity equals capital", fcap.get("capacityLimit"),
                 fcap.get("capital"))
        A.expect("default free capacity", fcap.get("freeCapacity"), fcap.get("free"))
        A.expect("default required capital", fcap.get("requiredCapital"),
                 fcap.get("committed") + fcap.get("written"))

        # Leverage: 2500 bps lets 3000 of capital carry 12000 of exposure.
        p = F.started("solvlev", capital=3000, aggregate=2000, per_claim=1000,
                      solvency_bps=2500)
        syn = p.syndicate_uri
        cap = p.syndicate_capacity()
        A.expect("levered capacity", cap.get("capacityLimit"), 12000)
        A.expect("levered required capital", cap.get("requiredCapital"), 0)
        A.expect("levered free capacity", cap.get("freeCapacity"), 12000)
        A.expect("levered dead money", cap.get("deadMoneyBps"), 0)
        A.expect("levered solvent", cap.get("solvent"), True)

        p.subscribe()
        committed = p.syndicate_capacity()
        A.expect("commitment reserves exposure", committed.get("committed"), p.aggregate)
        A.expect("required capital rounds up", committed.get("requiredCapital"), 500)
        A.expect("free capacity after quote", committed.get("freeCapacity"), 10000)
        A.expect("dead money share", committed.get("deadMoneyBps"), 1666)
        A.expect("book remains solvent", committed.get("solvent"), True)

        A.cover('Syndicate@"setSolvency"', "refusal")
        A.expect_refusal("ratio cannot fall on a live book",
                         actors.invoke(syn, "setSolvency", "*dId, 2000", key=p.insured),
                         "book")
        A.cover('Syndicate@"setSolvency"', "success")
        A.expect_ok("ratio can rise while solvent",
                    actors.invoke(syn, "setSolvency", "*dId, 5000", key=p.insured))
        raised = p.syndicate_capacity()
        A.expect("raised ratio", raised.get("solvencyBps"), 5000)
        A.expect("raised requirement", raised.get("requiredCapital"), 1000)
        A.expect_refusal("ratio cannot fall after raising",
                         actors.invoke(syn, "setSolvency", "*dId, 2500", key=p.insured),
                         "book")

        A.cover('Syndicate@"withdrawCapital"', "refusal")
        A.expect_refusal("withdrawal cannot breach the cushion",
                         actors.invoke(syn, "withdrawCapital", "*dId, 2001",
                                       key=p.insured),
                         "capacity")
        A.cover('Syndicate@"withdrawCapital"', "success")
        A.expect_ok("withdrawal above the cushion succeeds",
                    actors.invoke(syn, "withdrawCapital", "*dId, 2000", key=p.insured))
        tighter = p.syndicate_capacity()
        A.expect("withdrawal leaves exactly the cushion", tighter.get("capital"), 1000)
        A.expect("book still solvent", tighter.get("solvent"), True)

        # A leveraged syndicate cannot write a risk whose cushion exceeds its ratio.
        cushion = F.started("solvcushion", capital=3000, aggregate=2000, per_claim=1000,
                            solvency_bps=2500)
        cushion.assess_risk()
        cushion.accept_risk()
        A.cover('Slip@"subscribe"', "refusal")
        A.expect_refusal("cushion refuses a too-aggressive syndicate",
                         actors.invoke(cushion.slip_uri, "subscribe",
                                       f'*dId, "{cushion.syndicate_uri}", 10000',
                                       key=cushion.insured),
                         "solvency")

        # An invalid ratio is refused at creation.
        r = F.started_refusals("solvrefusals", actor="sender")
        profile = {"name": "solvency-refusal", "assetId": "REV",
                   "riskAppetite": ["property"], "solvencyBps": 2000}
        A.cover('SyndicateBook@"create"', "refusal")
        A.expect_refusal("ratio below the floor", r.invoke(
            r.component("component:syndicate-book"), "create",
            f"*dId, {json.dumps(profile, separators=(',', ':'), sort_keys=True)}"),
            "solvency")
    except Exception as error:
        print(f"solvency suite failed: {error}", file=sys.stderr)
        A.finish("solvency")
        return 1
    return A.finish("solvency")


if __name__ == "__main__":
    raise SystemExit(main())
