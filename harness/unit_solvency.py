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
        # SyndicateBook indexes by owner. Placement may reuse an owner's book,
        # including its existing capital and open quotes, across named scenarios.
        full = F.started("solvfull", insured="key15", capital=7000)
        fcap = full.syndicate_capacity()
        A.cover('Syndicate@"capacity"', "success")
        A.expect("isolated full capital", fcap.get("capital"), 7000)
        A.expect("default solvency", fcap.get("solvencyBps"), 10000)
        A.expect("default capacity equals capital", fcap.get("capacityLimit"),
                 fcap.get("capital"))
        A.expect("default free capacity", fcap.get("freeCapacity"), fcap.get("free"))
        A.expect("default required capital", fcap.get("requiredCapital"),
                 fcap.get("committed") + fcap.get("written"))

        # Leverage: 2500 bps lets 3000 of capital carry 12000 of exposure.
        p = F.started("solvlev", insured="key16", capital=3000,
                      aggregate=1992, per_claim=1000, solvency_bps=2500,
                      engineering_bps=0)
        syn = p.syndicate_uri
        cap = p.syndicate_capacity()
        A.expect("distinct full and levered books", syn != full.syndicate_uri, True)
        A.expect("isolated levered capital", cap.get("capital"), 3000)
        A.expect("levered ratio", cap.get("solvencyBps"), 2500)
        A.expect("fresh commitments", (cap.get("committed"), cap.get("written")), (0, 0))
        A.expect("levered capacity", cap.get("capacityLimit"), 12000)
        A.expect("levered required capital", cap.get("requiredCapital"), 0)
        A.expect("levered free capacity", cap.get("freeCapacity"), 12000)
        A.expect("levered dead money", cap.get("deadMoneyBps"), 0)
        A.expect("levered solvent", cap.get("solvent"), True)

        # Before assessment the risk requires full collateral. The exact floor
        # of 2500 is reachable only when both estimates are zero.
        A.expect_refusal("unassessed risk requires full collateral", actors.invoke(
            p.slip_uri, "subscribe", f'*dId, "{syn}", 10000', key=p.insured), "solvency")
        p.assess_risk(insurer_bps=0)
        p.accept_risk()
        variance = actors.invoke(p.risk_uri, "variance")[1]
        A.expect("zero variance assessment",
                 (variance["engineeringBps"], variance["insurerBps"]), (0, 0))
        p.subscribe()
        committed = p.syndicate_capacity()
        # Slip reserves the quoted share plus eight units of rounding headroom.
        # Use 1992 of cover to exercise the documented 2000 exposure example.
        A.expect("full share quote includes headroom", p.quote_info()["exposure"],
                 p.aggregate + 8)
        A.expect("commitment reserves exposure", committed.get("committed"), 2000)
        A.expect("required capital rounds up", committed.get("requiredCapital"), 500)
        A.expect("free capacity after quote", committed.get("freeCapacity"), 10000)
        A.expect("dead money share", committed.get("deadMoneyBps"), 1666)
        A.expect("book remains solvent", committed.get("solvent"), True)

        A.cover('Syndicate@"setSolvency"', "refusal")
        # The range guard precedes the live-book guard. Test both separately.
        A.expect_refusal("ratio below floor is invalid even with a live book",
                         actors.invoke(syn, "setSolvency", "*dId, 2000", key=p.insured),
                         "bps")
        A.cover('Syndicate@"setSolvency"', "success")
        A.expect_ok("ratio can rise while solvent",
                    actors.invoke(syn, "setSolvency", "*dId, 5000", key=p.insured))
        raised = p.syndicate_capacity()
        A.expect("raised ratio", raised.get("solvencyBps"), 5000)
        A.expect("raised requirement", raised.get("requiredCapital"), 1000)
        A.expect_refusal("ratio cannot fall on a live book",
                         actors.invoke(syn, "setSolvency", "*dId, 4000", key=p.insured),
                         "book")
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
        cushion = F.started("solvcushion", insured="key17", capital=3000,
                            aggregate=2000, per_claim=1000,
                            solvency_bps=2500)
        A.expect("three independent syndicates",
                 len({full.syndicate_uri, syn, cushion.syndicate_uri}), 3)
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
