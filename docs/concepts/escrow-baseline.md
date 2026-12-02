# The escrow baseline

> **Status:** Implemented (source + static/parser gates). The full lifecycle is exercised by
> the local reducer; `unit_escrow` is the behavioural suite.

`Escrow` is the Tier-0 primitive and the floor of the ladder. It is deliberately smaller than
`Policy`: no subscription, no lines, no leverage, no central fund. A **provider** posts funds
that fully collateralize a **target**; an **insured** may claim up to that target; the
provider agrees an amount; settlement pays it and refunds the remainder; an unagreed escrow
refunds at expiry.

## Shape

`EscrowBook` is the singleton discovery contract and `Escrow` is one per object. The state is:

```text
{id, uri, provider, insured, assetId, target, funded, paid, refunded,
 premium, premiumPaid, status, expiryHeight, termsHash, evidencePolicy,
 claim, agreedAmount, evidence, createdAt, nonce}
```

The status machine is:

```text
open --fund--> funded --claim--> claimed --agree--> agreed --settle--> settled
  |               |                |
  +---------------+----------------+--expire--> expired
  |
  +--cancel--> cancelled              (open only, provider only)
```

## Arms

- `EscrowBook`: `create`, `escrow`, `escrows`, `byProvider`, `byInsured`, `count`, `verify`.
- `Escrow`: `info`, `evidence`, `balance`, `fund`, `payPremium`, `claim`, `agree`, `settle`,
  `expire`, `cancel`.

`create`, `fund` and `payPremium` are pause-gated: they create or extend a risk position.
`claim`, `agree`, `settle`, `expire` and `cancel` are not: a loss notice and a return of
capital must survive a pause.

## Conservation

The contract keeps one identity:

```text
paid + refunded + balance = funded
```

`settle` pays `agreedAmount` to the insured and refunds `funded − agreedAmount` to the
provider in one deploy. `expire` refunds `funded − paid` to the provider. `cancel` refunds the
funded amount while the escrow is still open. A terminal escrow cannot move value again;
every retry refuses `"closed"`.

The shallow `RSure.Model.Escrow` model proves the conservation and terminal-refusal
theorems (INV-16); the Payments purse and facet moves are exercised by the local reducer and
`unit_escrow`.

## What it is not

- **No underwriting.** The provider posts the full exposure; there is no assessment, load or
  leverage. That is Tier 1.
- **No adjudication.** Claims are mutual agreement. If the provider never agrees, the
  insured's remedy is a refund at expiry. r-gen adjudication for escrow is a documented
  extension, not part of v1.
- **No market.** There is no secondary market or cession price. The escrow is the fallback
  when there is no market, not a substitute for one.

The premium is optional. A zero-premium escrow is pure collateral; a premium-bearing escrow
pays the provider directly at `payPremium`, exactly once.
