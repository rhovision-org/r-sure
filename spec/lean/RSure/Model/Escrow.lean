import RSure.Basic

/-!
The Tier-0 escrow.

A provider posts `funded` into a contract-owned purse against a `target`; the insured may
claim up to the funded amount; the provider agrees an amount; settlement pays the agreed
amount and refunds the remainder, and an unagreed escrow refunds at expiry or cancellation.
The model is deliberately shallow: it proves the obligation and conservation, not the
Rholang wiring. `paid + refunded + balance = funded` is the identity the contract keeps.
-/

namespace RSure.Model.Escrow

inductive EscrowStatus where
  | open
  | funded
  | claimed
  | agreed
  | settled
  | expired
  | cancelled
  deriving DecidableEq, Repr

structure EscrowState where
  target : Nat
  funded : Nat
  paid : Nat
  refunded : Nat
  agreed : Nat
  status : EscrowStatus
  deriving DecidableEq, Repr

/-- The purse balance implied by the escrow's cash flows. -/
def balance (s : EscrowState) : Nat := s.funded - s.paid - s.refunded

/-- The escrow never over-funds its target and never pays or refunds more than it funded. -/
def EscrowWF (s : EscrowState) : Prop :=
  s.funded ≤ s.target ∧ s.paid + s.refunded ≤ s.funded ∧ s.agreed ≤ s.funded

def fund (s : EscrowState) (amount : Nat) : Option EscrowState :=
  if s.status = EscrowStatus.open ∧ 0 < amount ∧ s.funded + amount ≤ s.target then
    some { s with funded := s.funded + amount }
  else none

def claim (s : EscrowState) (amount : Nat) : Option EscrowState :=
  if s.status = EscrowStatus.open ∧ s.funded = s.target ∧ 0 < amount
      ∧ amount ≤ s.funded then
    some { s with status := EscrowStatus.claimed }
  else none

def agree (s : EscrowState) (amount : Nat) : Option EscrowState :=
  if s.status = EscrowStatus.claimed ∧ amount ≤ s.funded then
    some { s with agreed := amount, status := EscrowStatus.agreed }
  else none

def settle (s : EscrowState) : Option EscrowState :=
  if s.status = EscrowStatus.agreed then
    some { s with
      paid := s.paid + s.agreed
      refunded := s.refunded + (s.funded - s.agreed)
      status := EscrowStatus.settled }
  else none

def expire (s : EscrowState) : Option EscrowState :=
  if s.status = EscrowStatus.agreed then none
  else if s.status = EscrowStatus.settled ∨ s.status = EscrowStatus.expired
          ∨ s.status = EscrowStatus.cancelled then none
  else
    some { s with
      refunded := s.refunded + (s.funded - s.paid)
      status := EscrowStatus.expired }

def cancel (s : EscrowState) : Option EscrowState :=
  if s.status = EscrowStatus.open then
    some { s with refunded := s.refunded + s.funded, status := EscrowStatus.cancelled }
  else none

theorem escrow_balance_conserves (s : EscrowState) (h : s.paid + s.refunded ≤ s.funded) :
    s.paid + s.refunded + balance s = s.funded := by
  unfold balance
  omega

theorem escrow_fund_le_target (s s' : EscrowState) (amount : Nat)
    (h : fund s amount = some s') : s'.funded ≤ s'.target := by
  by_cases hc : s.status = EscrowStatus.open ∧ 0 < amount ∧ s.funded + amount ≤ s.target
  · simp [fund, hc] at h
    subst s'
    simpa using hc.2.2
  · simp [fund, hc] at h

theorem escrow_agree_le_funded (s s' : EscrowState) (amount : Nat)
    (h : agree s amount = some s') : s'.agreed ≤ s'.funded := by
  by_cases hc : s.status = EscrowStatus.claimed ∧ amount ≤ s.funded
  · simp [agree, hc] at h
    subst s'
    exact hc.2
  · simp [agree, hc] at h

/-- A settlement pays the agreed amount and refunds the rest: from an unfunded-cost state
    (`paid = refunded = 0`) the two cash flows sum to the funded amount. -/
theorem escrow_settle_conserves (s s' : EscrowState)
    (h : settle s = some s') (hp : s.paid = 0) (hr : s.refunded = 0)
    (ha : s.agreed ≤ s.funded) :
    s'.paid + s'.refunded = s.funded := by
  by_cases hc : s.status = EscrowStatus.agreed
  · simp [settle, hc] at h
    rcases h with ⟨_, _⟩
    simp [hp, hr]
    omega
  · simp [settle, hc] at h

/-- Expiry refunds the unclaimed balance: from `paid = refunded = 0` it returns the funding. -/
theorem escrow_expire_conserves (s s' : EscrowState)
    (h : expire s = some s') (hp : s.paid = 0) (hr : s.refunded = 0) :
    s'.paid + s'.refunded = s.funded := by
  by_cases h1 : s.status = EscrowStatus.agreed
  · simp [expire, h1] at h
  · by_cases h2 : s.status = EscrowStatus.settled ∨ s.status = EscrowStatus.expired
        ∨ s.status = EscrowStatus.cancelled
    · simp [expire, h1, h2] at h
    · simp [expire, h1, h2] at h
      rw [← h]
      simp [hp, hr]

theorem escrow_cancel_conserves (s s' : EscrowState)
    (h : cancel s = some s') (hp : s.paid = 0) (hr : s.refunded = 0) :
    s'.paid + s'.refunded = s.funded := by
  by_cases hc : s.status = EscrowStatus.open
  · simp [cancel, hc] at h
    rw [← h]
    simp [hp, hr]
  · simp [cancel, hc] at h

/-- Settlement is terminal: a second settle is refused. -/
theorem escrow_settle_once (s s' : EscrowState) (h : settle s = some s') :
    settle s' = none := by
  simp [settle] at h
  rcases h with ⟨_, h⟩
  rw [← h]
  simp [settle]

/-- Expiry is refused once the claim is agreed, so an agreed claim can still settle. -/
theorem escrow_expire_refuses_agreed (s : EscrowState)
    (h : s.status = EscrowStatus.agreed) : expire s = none := by
  simp [expire, h]

/-- A cancelled or settled escrow cannot be cancelled again. -/
theorem escrow_cancel_refuses_closed (s : EscrowState)
    (h : s.status ≠ EscrowStatus.open) : cancel s = none := by
  simp [cancel, h]

def freshEscrow : EscrowState where
  target := 100
  funded := 0
  paid := 0
  refunded := 0
  agreed := 0
  status := EscrowStatus.open

theorem escrow_reachable :
    ∃ s', fund freshEscrow 100 = some s' ∧ s'.funded = 100 := by
  refine ⟨{ freshEscrow with funded := 100 }, ?_⟩
  simp [fund, freshEscrow]

end RSure.Model.Escrow
