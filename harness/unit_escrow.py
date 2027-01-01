#!/usr/bin/env python3
"""Escrow (Tier 0): funding, claim, agreement, settlement, refund and refusals."""

import json
import sys

import actors
import assertions as A
import placement_fixture as F
import preflight


def _create(p, book, *, insured, target=100, premium=0, asset="REV", key=None):
    now = actors.block_height()
    req = {"insured": insured, "assetId": asset, "target": target,
           "expiryHeight": now + 1000, "premium": premium,
           "evidencePolicy": "optional"}
    return actors.invoke(book, "create", f"*dId, {F._rl(req)}", key=key or p.insured)


def main() -> int:
    if not preflight.require_devnet("escrow"):
        print("not_run: devnet unavailable")
        return 2
    try:
        p = F.started("escrow")
        book = p.component("component:escrow-book")
        # A second key owns the insured position.
        actors.ensure_vault("escrow-payee")
        insured = actors.ensure_account("escrow-payee")
        actors.ensure_funds("escrow-payee", 100_000)

        A.cover('EscrowBook@"create"', "success")
        created = _create(p, book, insured=insured)
        A.expect_ok("escrow create", created)
        escrow_id, escrow_uri = created[1], created[2]

        A.cover('EscrowBook@"escrow"', "success")
        A.expect("escrow lookup", actors.invoke(book, "escrow", f'"{escrow_id}"'),
                 (True, escrow_uri))
        A.cover('EscrowBook@"escrows"', "success")
        A.expect("escrows contains the uri",
                 escrow_uri in actors.invoke(book, "escrows")[1].values(), True)
        A.cover('EscrowBook@"count"', "success")
        A.expect("escrow count", actors.invoke(book, "count")[1] >= 1, True)
        A.cover('EscrowBook@"byInsured"', "success")
        A.expect("byInsured", escrow_uri in actors.invoke(book, "byInsured", f'"{insured}"')[1],
                 True)
        A.cover('EscrowBook@"verify"', "success")
        # Decoding turns ExprUri into str. EscrowBook compares registry URIs by type.
        A.expect("verify", actors.invoke(book, "verify", f'`{escrow_uri}`'), True)

        A.cover('Escrow@"fund"', "success")
        A.expect_refusal("open escrow refuses more than its target",
                         actors.pay(escrow_uri, "fund", ["*dId", "$payment"], 101,
                                    key=p.insured), "amount")
        A.expect("fund the target",
                 actors.pay(escrow_uri, "fund", ["*dId", "$payment"], 100, key=p.insured),
                 (True, 100))
        A.expect("funded", actors.invoke(escrow_uri, "info")[1].get("status"), "funded")
        A.cover('Escrow@"fund"', "refusal")
        A.expect_refusal("funded escrow refuses further funding",
                         actors.pay(escrow_uri, "fund", ["*dId", "$payment"], 1,
                                    key=p.insured), "closed")

        A.cover('Escrow@"claim"', "success")
        A.expect_ok("insured claims", actors.invoke(
            escrow_uri, "claim", '*dId, 100, [{"kind":"loss","hash":"escrow"}]',
            key="escrow-payee"))
        A.cover('Escrow@"agree"', "success")
        A.expect_ok("provider agrees", actors.invoke(
            escrow_uri, "agree", "*dId, 100", key=p.insured))
        A.cover('Escrow@"settle"', "success")
        A.expect("settle pays the agreed amount",
                 actors.invoke(escrow_uri, "settle", None, key="escrow-payee"), (True, 100))
        info = actors.invoke(escrow_uri, "info")[1]
        A.expect("settled", info.get("status"), "settled")
        A.expect("paid", info.get("paid"), 100)
        A.expect("refunded", info.get("refunded"), 0)
        A.expect("funded", info.get("funded"), 100)
        A.cover('Escrow@"settle"', "refusal")
        A.expect_refusal("settle twice refused",
                         actors.invoke(escrow_uri, "settle", None), "closed")

        # Premium and cancellation on independent escrows.
        premium = _create(p, book, insured=insured, target=50, premium=5)
        A.expect_ok("premium escrow", premium)
        premium_uri = premium[2]
        A.cover('Escrow@"payPremium"', "success")
        A.expect("premium paid",
                 actors.pay(premium_uri, "payPremium", ["*dId", "$payment"], 5,
                            key="escrow-payee"), (True, 5))
        A.cover('Escrow@"payPremium"', "refusal")
        A.expect_refusal("premium paid once",
                         actors.pay(premium_uri, "payPremium", ["*dId", "$payment"], 5,
                                    key="escrow-payee"), "amount")

        cancel = _create(p, book, insured=insured, target=100)
        A.expect_ok("cancel escrow", cancel)
        cancel_uri = cancel[2]
        A.expect("partial fund",
                 actors.pay(cancel_uri, "fund", ["*dId", "$payment"], 40, key=p.insured),
                 (True, 40))
        A.cover('Escrow@"cancel"', "success")
        A.expect("provider cancels", actors.invoke(
            cancel_uri, "cancel", "*dId", key=p.insured), (True, 40))
        A.expect("cancelled", actors.invoke(cancel_uri, "info")[1].get("status"),
                 "cancelled")

        # Refusals: wrong role, wrong status and bad fields.
        A.cover('EscrowBook@"create"', "refusal")
        A.expect_refusal("provider cannot be the insured",
                         _create(p, book, insured=p.owner_id), "party")
        A.expect_refusal("unknown asset", _create(p, book, insured=insured, asset="NOPE"),
                         "asset")
        A.cover('Escrow@"claim"', "refusal")
        unfunded = _create(p, book, insured=insured)
        A.expect_ok("unfunded escrow", unfunded)
        A.expect_refusal("claim before funding",
                         actors.invoke(unfunded[2], "claim", '*dId, 1, []',
                                       key="escrow-payee"), "closed")
        A.cover('Escrow@"expire"', "refusal")
        A.expect_refusal("expire before expiry",
                         actors.invoke(unfunded[2], "expire", None), "not expired")
        A.cover('Escrow@"agree"', "refusal")
        A.expect_refusal("agree before claim",
                         actors.invoke(unfunded[2], "agree", "*dId, 1", key=p.insured),
                         "closed")
    except Exception as error:
        print(f"escrow suite failed: {error}", file=sys.stderr)
        A.finish("escrow")
        return 1
    return A.finish("escrow")


if __name__ == "__main__":
    raise SystemExit(main())
