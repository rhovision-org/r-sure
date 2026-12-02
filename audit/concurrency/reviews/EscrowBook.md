# EscrowBook — concurrency and composition review

> **Status:** Internal review, 2026-12-02. Verdict: **safe-by-inspection**. This is a desk
> review, not an independent audit or a dynamic test.

## Ownership

- Deploy file: `contracts/src/deploy/20_escrow.rho`
- State cells: escrowBookState
- Cross-cell writers: none on the book contract; the per-object `Escrow` registration
  appends to `escrowBookState`
- Writers: create (through `escrowMake`)
- Readers: escrow, escrows, byProvider, byInsured, count, verify
- Replay guard: count (ids are `esc:<provider>:<count>`)
- Bundle publication: top-level, closed

## Review

`create` resolves the pause gate, the caller's owner id, the clock and the request checks
before it makes a purse or a state cell. It refuses `"paused"`, `"party"`, `"expiry"` and
the field reasons before any state or value effect. The body then calls `escrowMake`, which
creates the object, registers its bundle, takes `escrowBookState` once, appends the uri to the
provider and insured indexes, and reposts exactly once.

The book never holds a cell across an await: `escrowMake` reads `escrowBookState` only after
the per-object state is written and the bundle is registered. Ids are derived from the
book's count, so a concurrent create cannot collide; the underlying deploys are sequential.

## Await / value-move notes

- Awaits while holding state: `create` awaits Payments issuer/makeEmptyPurse, the clock and
  the admin gate before taking `escrowBookState`.
- Value moves: the purse is created empty; no value moves in the book contract.
- Refusals before effects: `"paused"`, `"party"`, `"expiry"`, `"fields"`, `"amount"`,
  `"asset"`, `"evidence"` all reply before a cell is taken.

## Evidence

- `contracts/src/deploy/20_escrow.rho`
- `tools/local_reducer/main.rs` (`check_escrow`)
- `harness/unit_escrow.py`
