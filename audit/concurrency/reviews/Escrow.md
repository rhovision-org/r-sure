# Escrow — concurrency and composition review

> **Status:** Internal review, 2026-12-02. Verdict: **safe-by-inspection**. This is a desk
> review, not an independent audit or a dynamic test.

## Ownership

- Deploy file: `contracts/src/deploy/20_escrow.rho`
- State cells: escrowState (one per object), escrowBookState (registration only)
- Cross-cell writers: escrowBookState (uri registration)
- Writers: fund, payPremium, claim, agree, settle, expire, cancel
- Readers: info, evidence, balance
- Replay guard: nonce and the status machine
- Bundle publication: per-object, closed

## Review

Every mutating arm consumes `escrowState` once, checks the status and role, performs at most
one value move, and reposts exactly once on every path; an unexpected branch calls `1/0` so a
failed move rolls the deploy back. The state machine is
`open → funded → claimed → agreed → settled`, with `open|funded|claimed → expired` and
`open → cancelled`.

`fund` and `payPremium` are pause-gated before the cell is taken. `claim` is not pause-gated:
a claim is a loss notice, and the insured must be able to notify during a pause. `agree`,
`settle`, `expire` and `cancel` are never pause-gated.

`settle` is permissionless but only runs in `agreed`; it pays the agreed amount to the
insured and refunds `funded - agreed` to the provider in one deploy. If either move fails,
`1/0` rolls the whole deploy back, so the state never records a partial settlement.
`expire` refuses `"agreed"` so an agreed claim can settle, and refunds `funded - paid` to the
provider. Repeating a terminal arm refuses `"closed"`.

`premium` is optional. `payPremium` is exactly-once (`premiumPaid`), requires the exact
premium amount, and pays the provider directly; it does not touch the escrow purse.

## Await / value-move notes

- Awaits while holding state: `fund`/`payPremium` await Payments issuer and depositFacet;
  `settle`/`expire`/`cancel` await Payments depositFacet and the purse move.
- Value moves: fund into the purse; premium to the provider; settle to insured and provider;
  expiry/cancel to the provider. The conservation identity is
  `paid + refunded + balance == funded`.
- Refusals before effects: `"paused"`, `"not provider"`, `"not insured"`, `"closed"`,
  `"amount"`, `"evidence"`, `"not expired"`, `"agreed"` all reply before a value move.

## Evidence

- `contracts/src/deploy/20_escrow.rho`
- `tools/local_reducer/main.rs` (`check_escrow` exercises fund, claim, agree, settle)
- `harness/unit_escrow.py`
