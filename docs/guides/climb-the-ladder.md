# Climb the ladder

> **Status:** Implemented for the escrow and solvency paths; the novation step is described.

This guide maps one risk from the escrow floor to the upper rungs. It is the operational
counterpart of [The insurance ladder](../concepts/insurance-ladder.md).

## 1. Start at escrow

Use `EscrowBook("create")` when there is no assessed risk, no eligible carrier, or no time to
place a subscription. The provider (the caller) names the insured, the asset, the target and
an expiry height. The provider funds the target; the insured may claim.

```text
provider --create--> Escrow(open)
provider --fund target--> Escrow(funded)
insured --claim amount + evidence--> Escrow(claimed)
provider --agree amount--> Escrow(agreed)
anyone --settle--> insured paid, provider refunded
```

If the provider does not agree, `expire` after the expiry height refunds the provider.

## 2. Get an assessment

A risk that is to leave escrow needs an assessment: `Risk("assess")` records the insurer's
variance estimate and the engineering estimate, and `Risk("accept")` acknowledges any gap.
The cushion is `requiredSolvency(max(engineeringBps, insurerBps))`; an unassessed risk
requires 10000.

## 3. Use a leveraged syndicate

Create or use a syndicate with the required `solvencyBps`. The `Slip("subscribe")` and
`Slip("bind")` gates refuse `"solvency"` when the syndicate is too aggressive for the risk.
A syndicate at 2500 bps can carry 4× its capital; a syndicate at 10000 is the escrow
equivalent.

## 4. Syndicate the placement

`Slip` accepts several `LineGrant`s; the first subscriber is the lead, the largest remaining
is the second. Standard and complex claims are agreed by the lead, or the lead and second.
This is Tier 2, and it is the current upper reach of the implemented market.

## 5. Free the capital (next)

Tier 3 lets a carrier **novate** a line to another syndicate before run-off. The ceding and
assuming managers consent, the policyholder orchestrates, and the policy token authenticates
the new line. v1 targets zero-consideration transfer: it frees capital but does not price the
cession. A `NovationBook` with a cession premium is the next increment.

## Where to read next

- [Solvency and leverage](../concepts/solvency-and-leverage.md)
- [The escrow baseline](../concepts/escrow-baseline.md)
- [Settlement and the central fund](../concepts/settlement.md)
- [Variance is risk](../concepts/variance-is-risk.md)
