# Data schemas

> **Status:** Implemented (source + static/parser gates).

The canonical state shapes are in the contract sources. The important fields:

## Syndicate

`id`, `uri`, `ownerId`, `managerId`, `managerPubKey`, `name`, `assetId`, `capital`,
`committed`, `written`, `premiums`, `claimsPaid`, `members`, `quotes`, `lines`,
`riskAppetite`, `solvencyBps`, `status`, `nonce`.

`solvencyBps` is the capital required per 10000 bps of written exposure: `10000` is full
(1:1) collateralization — the escrow-equivalent baseline and the default — and lower values
are leverage. `free = capital - committed - written` remains the `10000` special case.

The `capacity` read projects the book at its ratio:
`{capital, committed, written, solvencyBps, capacityLimit, freeCapacity, requiredCapital,
freeCapital, capitalShortfall, deadMoneyBps, capitalEfficiencyBps, solvent}`, where
`requiredCapital = ceil((committed + written) * solvencyBps / 10000)`,
`capacityLimit = floor(capital * 10000 / solvencyBps)`, `freeCapacity = capacityLimit -
committed - written`, `deadMoneyBps` is the locked share of capital (10000 = all locked), and
`capitalEfficiencyBps` is exposure per unit of capital.

## LineGrant

`grantId`, `syndicateId`, `slipId`, `class`, `shareBps`, `exposure`, `expiryHeight`,
`status` (`open|consumed|revoked|expired`). The slip token is in closure, not state.

## Risk

`id`, `insured`, `broker`, `class`, `assetRef` (`kind`, `hash`, optional `uri`),
`declaredValue`, `requestedLimit`, `requestedDeductible`, `periodStart`, `periodEnd`,
`evidence`, `triTest`, `varianceAttestation`, `variance`, `gapAcknowledged`, `assessment`,
`status`, `nonce`.

The optional submission `variance` attestation is
`{source:"attested", kassetUri, varianceBps 0..10000, evidenceHash}` and must match an
`rgen:kasset` evidence entry `{kind, uri, hash}`. The assessment (written by `Risk.assess`)
carries `quotedPremium`, `expectedLoss`, `varianceBps`, `loadBps`, `basisHash`,
`toleranceBps`, optional `shapeToleranceBps` and optional `lossCurve`, plus `engineering`,
`eval`, `gapBps`, `gapFlag`, `minimumPremium`, `by` and `at`. The `variance` read returns
`{engineeringBps, insurerBps, gapBps, flagged, acknowledged, source, minimumPremium,
expectedLoss, pricingBps, rateClamped, curveDelta, curveFlagged, curveSource,
engineeringCurve, engineeringCurveStats, lossCurve, lossCurveStats, kassetUri,
declaredSummaryBps}`; a flagged gap is visible before acceptance and acceptance sets
`acknowledged`.

`risk-curve/v1` is `{kind:"quantiles", unit:"bpsOfDeclaredValue", n:16, points:[...]}`:
16 nondecreasing integers `0..10000`, sum positive. The curve delta is
`{relativeVarianceGapBps, rateGapBps, meanGapBps, shapeL1Bps, maxPointGapBps,
maxDevGapBps, rateFlagged, varianceFlagged, shapeFlagged, tailFlagged, curveFlagged,
denominatorZero, toleranceBps, shapeToleranceBps, engineering, insurer}`.

## VarianceSignalBook

`varianceSignalBookState` is `{signals, summary, nonce}`. `signals` is keyed by `riskId`
and holds one current signal per risk: `{riskId, riskUri, nonce, insured, broker, class,
assetHash, assetUri, kassetUri, declaredValue, valueSource, lossSource, source, sign,
variance, assessmentBy, registeredAt, registeredBy}`. `summary` carries `count`, the signed
and absolute gap sums, the shape and maximum-deviation sums, and positive/negative/zero,
rateFlagged and curveFlagged counts. `register` versions by the Risk nonce: same → duplicate,
lower → stale, higher → replace.

## Escrow

`escrowBookState` is `{escrows, byProvider, byInsured, count, nonce}`. `escrows` maps an id
`esc:<provider>:<count>` to the object URI; `byProvider` and `byInsured` are owner-indexed
lists of URIs.

A per-object `escrowState` is `{id, uri, provider, insured, assetId, target, funded, paid,
refunded, premium, premiumPaid, status, expiryHeight, termsHash, evidencePolicy, claim,
agreedAmount, evidence, createdAt, nonce}`. `status` is
`open|funded|claimed|agreed|settled|expired|cancelled`. `claim` is
`{amount, evidence, proposedAt}` or `Nil`. The conservation identity is
`paid + refunded + balance = funded`.

## Slip

`id`, `riskId`, `insured`, `broker`, `brokerOwner`, `class`, `assetId`, `terms`, `termsHash`,
`premiumTotal`, `funded`, `shares` (keyed by syndicate), `lead`, `second`,
`insuredAccepted`, `expiryHeight`, `status`, `policyUri`.

## Policy

`id`, `slipId`, `riskId`, `insured`, `broker`, `brokerOwner`, `class`, `assetId`, `terms`,
`termsHash`, `premiumTotal`, `lines`, `aggregateLimit`, `aggregatePaid`,
`aggregateRemaining`, `perClaimLimit`, `deductible`, `claims`, `distributed`, `status`.

## Claim

`id`, `policyId`, `policyUri`, `insured`, `broker`, `lossHeight`, `claimedAmount`,
`evidence`, `classification`, `assessment`, `agreement`, `leadManager`, `secondManager`,
`status`, `agreedAmount`, `paid`, `oracleRef`.

## Line

`lineId`, `policy`, `syndicate`, `shareBps`, `exposure`, `status`, `credited`, `paid`,
`paidFor`.

## Distribution and fund

`Distribution`: `assetId`, `base`, `plan`, `status`, `paid`. `SureFund`: `assetId`, `balance`,
`levyBps`, `maxCoverPerClaim`, `maxCoverBps`, `contributions`, `covers`.
