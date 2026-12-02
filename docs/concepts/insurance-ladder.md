# The insurance ladder

> **Status:** Implemented for Tiers 0–2 and the solvency arithmetic. Tier 3 novation and the
> full Tier-4 chain are the next increments; the rungs are described here as a single model.

r-sure is often described as a Lloyd's market. Structurally it is: syndicates, a placing
slip, lead and following subscriptions, a claims process and a central fund. Economically,
though, the market has always been **fully collateralized**. INV-1 said a syndicate's written
exposure could never exceed its capital. That is an escrow, wearing a Lloyd's coat.

The ladder makes the economic rung explicit. It is not a set of separate products: it is one
capital model, parameterized by a **solvency ratio** and a **transferability** choice, with a
floor at escrow and a ceiling at the Lloyd's chain.

## Two axes

| Axis | Low end | High end |
|---|---|---|
| **Capital efficiency** | `solvencyBps = 10000`: one unit of capital per unit of exposure (escrow) | lower ratios: the same capital backs more exposure |
| **Transferability** | capacity is locked to run-off | a line can be **novated** to another carrier |

Liquidity is the combination: a rung is "more liquid" when less capital is locked and what is
locked can be moved. The cost is shortfall risk: leverage can leave a claim unpaid, and the
central fund is a discretionary backstop, not a guarantee.

## The rungs

| Tier | Pattern | What is enforced on-chain | What is only documented |
|---|---|---|---|
| **0 Escrow** | `EscrowBook`/`Escrow`: fully funded collateral, mutual claim/agree, refund at expiry | full funding, `paid + refunded + balance = funded`, terminal states | no underwriting; no r-gen adjudication in v1 |
| **1 Underwritten** | `Syndicate` with `solvencyBps < 10000`, single member/line | solvency ratio, variance cushion, impairment gate | underwriting quality |
| **2 Syndicated** | the subscription market: `Slip`, `LineGrant`, lead/follow | subscription, lead/second, solvency cushion | subscription demand |
| **3 Market-made** | novation frees written capacity before run-off | manager consent, policyholder orchestration, token oracle | **no cession price in v1** |
| **4 Lloyd's chain** | fund cover + lead/second + layered security | `SureFund` cover, lead/second claims | members' funds, central assets |

Tier is a **derived label**, not mutable state. `SureMath("ladderTier", facts)` classifies a
market from its members, lines, novations, fund cover and lead/second policy.

## Why a risk defaults to escrow

A risk does not get to choose the bottom of the ladder. The assessed variance sets a **cushion**:

```text
cushionBps = max(engineeringBps, insurerBps)
requiredSolvency(cushionBps) = 2500 + (10000 − 2500) × cushionBps / 10000
```

At zero variance the floor allows 4× leverage; at variance 10000 it demands escrow-grade
collateral. A risk with no assessment requires 10000. `Slip("subscribe")` passes the required
ratio to `Syndicate("quote")`, which refuses `"solvency"` when a carrier is too aggressive.
The market **falls back to escrow**
when no syndicate is willing or able to carry it at the required ratio, when there is no
surplus capital, or when there is no counterparty to novate to. That fallback is the point:
escrow is the baseline, not a failure mode.

## Climbing

A placement moves up when three things are present:

1. **An assessment** — the engineering and insurer variance estimates are recorded and
   accepted, so the cushion is below 10000.
2. **Capacity** — a syndicate with the required `solvencyBps` has free capacity.
3. **Transferability** — for Tier 3, a second carrier will take the line, or the ceding
   manager can run it off.

The contract enforces (1) and (2); (3) is the next increment. The mechanics are in
[Solvency and leverage](solvency-and-leverage.md), the Tier-0 primitive in
[The escrow baseline](escrow-baseline.md), the settlement trade-off in
[Settlement and the central fund](settlement.md), and the signal in
[Variance is risk](variance-is-risk.md).

## Worked contrast

The same 3000 of capital:

- at `solvencyBps = 10000` it backs 3000 of exposure — escrow economics, capital locked;
- at `solvencyBps = 2500` it backs 12000 of exposure — underwritten capacity, with real
  shortfall risk if a claim exceeds the 3000.

The ladder is the difference between those two sentences. The rest of the market — placing,
claims, the central fund — is how the upper rungs are organized.
