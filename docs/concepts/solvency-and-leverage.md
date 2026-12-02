# Solvency and leverage

> **Status:** Implemented (source + static/parser gates; exercised by the local reducer).
> The behavioural suite `unit_solvency` is registered; run it on a devnet to claim Tested.

r-sure has always been **fully collateralized**: INV-1 says a syndicate's committed and
written exposure never exceeds its capital. That is the safe end of the capital-liquidity
spectrum — the same economics as an escrow. A syndicate may look like a Lloyd's carrier, but
at 100% collateral its capital is dead until run-off.

This chapter introduces the one parameter that moves a syndicate along that spectrum.

## The ratio

Each syndicate declares `solvencyBps`: the capital it must hold per 10000 bps of written
exposure.

| `solvencyBps` | Capital per 1000 of exposure | Leverage | Pattern |
|---|---|---|---|
| 10000 | 1000 | 1× | full collateral — the escrow baseline and the default |
| 5000 | 500 | 2× | conservative underwriting |
| 2500 | 250 | 4× | the most aggressive rung v1 permits |

The pure arithmetic is in `SureMath`:

```text
requiredCapital(exposure, bps) = ceil(exposure × bps / 10000)
capacityLimit(capital, bps)    = floor(capital × 10000 / bps)
freeCapacity                   = capacityLimit − committed − written
requiredCapital(book)          = requiredCapital(committed + written, bps)
freeCapital                    = capital − requiredCapital(book)
deadMoneyBps                   = requiredCapital(book) × 10000 / capital
capitalEfficiencyBps           = written × 10000 / capital
```

`10000` reproduces the old invariant exactly: `requiredCapital = exposure`,
`capacityLimit = capital`, `freeCapacity = capital − committed − written`.

## Two "frees"

Under leverage the two are different, and confusing them is a bug:

- **`freeCapacity`** is additional **exposure** room. At 2500 bps a 3000-capital book can
  write 12000 of exposure, so `freeCapacity` can be much larger than its capital.
- **`freeCapital`** is **withdrawable** capital: `capital − requiredCapital`. A withdrawal
  may never take a member's capital below the cushion the book still needs.

`Syndicate@"capacity"` returns both, plus `deadMoneyBps` (the locked share of capital) and
`capitalEfficiencyBps` (exposure per unit of capital). `deadMoneyBps = 10000` is the escrow
baseline; lower is more liquid.

## Worked example

A syndicate has 3000 capital and declares 2500 bps. It may write up to 12000 of exposure:

```text
capacityLimit = 3000 × 10000 / 2500 = 12000
```

It quotes 2000 of a slip:

```text
committed      = 2000
requiredCapital = ceil(2000 × 2500 / 10000) = 500
freeCapacity   = 12000 − 2000 = 10000
freeCapital    = 3000 − 500 = 2500
deadMoneyBps   = 500 × 10000 / 3000 = 1666
```

The member may withdraw at most 2500. Withdrawing 2001 of the remaining 2500 would leave
1000 capital against a 500 requirement — still solvent, so it is allowed; withdrawing the
whole 2500 would breach the 500 cushion and is refused `"capacity"`. Note that the member's
own contributed capital is the outer bound, and the cushion is the inner one.

## Ratio changes

`Syndicate@"setSolvency"` is owner-only.

- **Raising** the ratio is allowed while the book remains solvent:
  `requiredCapital(committed + written, newBps) <= capital`.
- **Lowering** the ratio is allowed only on an **empty book** (`committed == 0 &&
  written == 0`). Otherwise an owner could cure an impairment by weakening the rule that
  defines it.

The floor is 2500 bps (at most 4× leverage). A syndicate created without a
`solvencyBps` defaults to 10000, so every existing placement keeps its current meaning.

## The price of liquidity

Leverage is not free. A claim can exceed the member capital behind a line, and settlement
then pays what exists, records a **shortfall** and marks the syndicate **impaired**; new
quotes, line opening and resumption are refused until the book is recapitalized. The
rules are in [Settlement and the central fund](settlement.md). The central fund is a
discretionary, capped, 2-of-3-gated backstop, not a guarantee.

That trade-off is the ladder: the escrow rung has no shortfall risk and no liquidity; each
rung upward buys capacity by accepting more of it.

## The variance cushion

Which rung a risk may use is not a free choice. The assessed variance rate sets a minimum
solvency ratio:

```text
cushionBps = max(engineeringBps, insurerBps)          (unassessed => 10000)
requiredSolvency(cushionBps) = 2500 + (10000 − 2500) × cushionBps / 10000
```

High variance forces escrow-grade collateral; low variance admits leverage. The subscribe
gate applies this rule: `Slip("subscribe")` passes the required ratio to `Syndicate("quote")`,
which refuses `"solvency"` when the syndicate is too aggressive. A live quote cannot be
weakened, because `setSolvency` refuses a decrease while a book has commitments, so bind
inherits the check. The rule is also described in [Variance is risk](variance-is-risk.md).

## What is proved

`RSure.Model.Solvency` proves the ceiling and floor bounds, monotonicity in exposure and in
the ratio, the `10000` special case, and that the cushion stays inside
`[floorBps, 10000]`. INV-15 and INV-18 are partial: the arithmetic is proved; the
`Syndicate` and `Slip` gates that apply it are contract behaviour, exercised by the local
reducer and the `unit_solvency` suite.
