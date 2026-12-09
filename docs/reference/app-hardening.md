# App hardening and adversarial testing

> **Status:** Reference (advisory). Distilled from rhogov PRs #143, #144 and #145; no rule
> here is a checker gate. The contract gates and [Verification](verification.md) remain
> authoritative.

These rules apply to apps built in this ecosystem: browser clients, deploy tooling,
recovery harnesses and their tests. They describe failure modes the contract gates do not
see: a signature that does not commit to a chain, a write whose outcome is unknown, a
release that is not pinned, and a test that races its own fixture. Where a rule names a
browser object (page, context, server), read the equivalent process, connection or queue
for a non-browser client. The rule IDs are stable; add new rules in the numeric gaps and
never renumber.

Related chapters: [Verification](verification.md), [Invariants](invariants.md),
[Rholang match style](rholang-style.md), [Local reducer](local-reducer.md),
[Use the web client](../guides/use-the-web-client.md).

## Signed writes and chain identity

A signed write is only as safe as the identity it commits to.

| ID | Rule | Why |
|---|---|---|
| HW-001 | Bind the signed preimage to chain identity (network, shard, genesis). | A signature that omits identity is replayable on another chain. |
| HW-002 | Reject an identity mismatch before signing or POSTing, and assert no side effect. | A fail-closed test must prove nothing was signed, sent or persisted. |
| HW-003 | Pin a cross-implementation known-answer test (KAT) vector: exact signature bytes, plus a negative vector whose mutated genesis changes the signature. | Byte-level KATs catch preimage and signer drift that round-trip tests hide. |
| HW-004 | Gate a legacy path on exact endpoint and exact build, never endpoint alone. | The same build at a different endpoint must not take the legacy branch. |
| HW-005 | Tolerate older API responses only narrowly: a missing genesis field may fall back to block zero only for the primary shard and only on a real height-zero result. | A guessed identity is worse than an explicit failure. |

## Durable writes, ambiguous outcomes and finality

The dangerous interval is after the signature exists and before inclusion is final.

| ID | Rule | Why |
|---|---|---|
| HW-010 | Persist the receipt (signature and original chain identity) before the send; if persistence fails, do not send. | Fail closed on full storage; an unrecorded signed write cannot be recovered. |
| HW-011 | Classify timeout, 5xx, transport error and opaque refusal as UNKNOWN, not as not-carried. | Only a definite admission refusal with a known status and message class may clear the receipt. |
| HW-012 | Never advise a retry for an ambiguous write; resume the saved receipt instead. | A fresh retry can double-submit; receipt replay cannot. |
| HW-013 | Require finality of the inclusion block and read and cross-check the execution result for that exact block hash. | Accepted or included is not complete. |
| HW-014 | Treat a finalized execution error as terminal failed-with-fee. | Finality is irreversible and the fee is charged; do not retry or report success. |
| HW-015 | Keep receipts across reloads and chain changes; verify the original genesis before clearing, and keep unverifiable receipts pending with a warning. | A receipt from another genesis cannot prove the write was not carried. |
| HW-016 | Make recovery exactly-once: one POST across reload, ambiguous response, timeout, finalized error, storage refusal and review cancellation. | Every interruption class needs a test that counts POSTs and replayed ids. |

## Release pinning and evidence

A recovery test is meaningful only if every artifact under test is pinned.

| ID | Rule | Why |
|---|---|---|
| HW-020 | Verify pins before any side effect: source commit, served frontend digest and build version, node binary digest, served node source commit, and network, shard and genesis identity. | Refuse to run on any mismatch. |
| HW-021 | Require an explicit candidate record; fail closed on missing inputs and list the missing environment variables. | A runner with silent defaults is not a verification run. |
| HW-022 | Use a disposable loopback environment only, assert loopback hostnames, and fund throwaway keys. | Never point a recovery test at a public or shared endpoint. |
| HW-023 | Lose a real HTTP response on purpose: let the node accept, abort the response, reload, resume the saved signature, and assert finalized success, exactly one install POST, and recovered ids against the receipt from the same inclusion block. | This is the end-to-end proof of persistence and idempotency. |
| HW-024 | Emit one machine-checkable evidence JSON with pins, deploy id, block hash, stage, POST count and recovered ids; attach it and assert exactly one file. | Prose and screenshots are not reproducible evidence. |

## Test lifecycle and determinism

Most browser flakes are lifecycle or timing bugs in the test, not product bugs.

| ID | Rule | Why |
|---|---|---|
| HW-030 | Use fresh keys when the premise is no prior state, and verify the premise on-chain before asserting the UI. | Shared fixture keys may already own chain state. |
| HW-031 | Make every context, server, queue and page owned by the test that created it; tear down in two phases. | Mark stopping, drain in-flight work, skip queued and new work, dispose, then assert no double close. |
| HW-032 | Do not let background polling or schedulers outlive a test. | Leaked polling races later tests and turns assertions into flakes. |
| HW-033 | Pace and schedule only against loopback fixtures; never throttle a public endpoint. | Test traffic must not touch shared infrastructure. |
| HW-034 | Use a fake clock for timeouts and await the continuation that reads it. | An unawaited continuation can observe the pre-advance clock. |
| HW-035 | Leave a page idle before another actor mutates the state that page reads. | A periodic read can race an assertion. |
| HW-036 | Run focused regressions with retries=0 and fail-on-flaky; run the broad suite separately. | Retries hide nondeterminism in the exact path under repair. |

## Claim honesty and scope

Evidence can prove less than it appears to.

| ID | Rule | Why |
|---|---|---|
| HW-040 | Scope every claim to the environment, pins and fixture it was measured against. | A pass on a warm shared fixture is not a pass of the cold path. |
| HW-041 | State that local fixture evidence does not authorize a public or testnet rollout. | The runner proves a pinned candidate in a disposable environment, nothing more. |

## Edge-case and test matrix

Use this table when writing or reviewing an app test. The rule column points back to the
rationale above.

| Failure mode | Required assertion | Rules |
|---|---|---|
| Genesis, network or shard differs | Signer and POST refuse before any side effect; no receipt is persisted; the genesis-mutated KAT signature differs. | HW-001, HW-002, HW-003 |
| Same build at a different endpoint | The legacy path is not taken; both endpoint and build pins must match. | HW-004 |
| Older response omits the genesis field | Block-zero fallback only for the primary shard and only with a real height-zero result; otherwise explicit failure. | HW-005 |
| Receipt storage is full | No network POST occurs; an explicit fail-closed error is surfaced. | HW-010 |
| Timeout, 503, transport error or opaque refusal | Outcome stays UNKNOWN; the receipt is retained; no not-carried message or retry advice is shown. | HW-011, HW-012 |
| Definite admission refusal | Receipt cleared once; no duplicate POST. | HW-011, HW-016 |
| Included but not finalized | Not reported complete; the receipt remains until finality. | HW-013 |
| Execution result read for another block hash | Treated as inconclusive; the result is read again for the inclusion block hash. | HW-013 |
| Finalized execution error | Reported failed-with-fee; no retry; the fee is accounted. | HW-014 |
| Reload after send, before finality | The same receipt id resumes; exactly one POST; the original genesis is re-verified. | HW-015, HW-016 |
| Chain or genesis changes with a receipt pending | The receipt is not cleared; it stays pending with a warning. | HW-015 |
| Review cancelled mid-recovery | Recovery stops without a second POST; the receipt remains. | HW-016 |
| Shared fixture key already owns state | Fresh keys are used and the no-state premise is checked on-chain before the UI assertion. | HW-030 |
| Teardown with in-flight, queued or polling work | Stopping is marked, in-flight work drains, queued and new work is skipped, dispose happens once, and no polling survives. | HW-031, HW-032 |
| Fake clock advanced without awaiting the continuation | The continuation observes the advanced clock; otherwise the test fails deterministically. | HW-034 |
| Page holds a periodic read when another actor mutates | The page is quiesced before the mutation; the assertion is not raced. | HW-035 |
| Pin mismatch (commit, frontend, node, source or genesis) | The runner refuses before side effects and exits non-zero. | HW-020 |
| Missing candidate or environment input | The runner exits non-zero listing the missing variables; no side effects. | HW-021 |
| Test points at a public endpoint, or a focused gate is run with retries | Refuse non-loopback hosts; run the focused regression with retries=0 and fail-on-flaky. | HW-033, HW-036 |
| Lost HTTP response after the node accepts | After reload and resume there is exactly one install POST, finalized success, and recovered ids match the receipt from the same inclusion block. | HW-022, HW-023 |
| Evidence is emitted | Exactly one JSON file exists and its required fields match the run. | HW-024, HW-040, HW-041 |

## Provenance

The rules above are distilled from three hardening PRs in the sibling repository
`rhovision-org/rhogov`:

- [#143: bind browser deploy signatures to the shard genesis](https://github.com/rhovision-org/rhogov/pull/143)
- [#144: preserve signed writes until their inclusion finalizes](https://github.com/rhovision-org/rhogov/pull/144)
- [#145: verify browser recovery against a pinned release candidate](https://github.com/rhovision-org/rhogov/pull/145)

The PRs are the evidence for the failure modes. This chapter states only the reusable
rules and does not substitute for the contract gates.
