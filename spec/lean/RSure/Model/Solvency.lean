import RSure.Basic

/-!
The solvency ladder.

A syndicate declares `solvencyBps`: the capital it must hold per 10000 bps of written
exposure. `10000` is full (1:1) collateralization — the escrow-equivalent baseline. Lower
values are leverage: the same capital backs more exposure, at the price of shortfall risk.

`requiredCapital` rounds up, so a line is never under-collateralized by truncation;
`capacityLimit` rounds down, so a book is never over-extended. The variance cushion maps an
assessed variance rate to the minimum solvency ratio a carrier must declare: high variance
forces escrow-grade collateral, low variance admits leverage.
-/

namespace RSure.Model.Solvency

open RSure

/-- Floor division is monotone in the numerator. -/
theorem div_le_div_right_nat {a b k : Nat} (h : a ≤ b) : a / k ≤ b / k := by
  cases k with
  | zero => simp
  | succ k =>
      rw [Nat.le_div_iff_mul_le (Nat.succ_pos k)]
      exact Nat.le_trans (Nat.div_mul_le_self a (k + 1)) h

/-- Capital that must be held against `exposure` at `bps` per 10000, rounded up. -/
def requiredCapital (exposure bps : Nat) : Nat :=
  (exposure * bps + (BPS - 1)) / BPS

/-- Exposure a `capital` book may carry at `bps` per 10000, rounded down. -/
def capacityLimit (capital bps : Nat) : Nat :=
  capital * BPS / bps

/-- Minimum solvency ratio for an assessed variance rate: a linear ramp from `floorBps` at
    zero variance to `BPS` at variance `BPS`. -/
def requiredSolvency (varianceBps floorBps : Nat) : Nat :=
  floorBps + ((BPS - floorBps) * varianceBps) / BPS

theorem requiredCapital_nonneg (exposure bps : Nat) : 0 ≤ requiredCapital exposure bps :=
  Nat.zero_le _

theorem requiredCapital_zero (bps : Nat) : requiredCapital 0 bps = 0 := by
  unfold requiredCapital
  rw [Nat.zero_mul, Nat.zero_add, Nat.div_eq_of_lt (by unfold BPS; decide)]

theorem requiredCapital_mono_exposure {e1 e2 bps : Nat} (h : e1 ≤ e2) :
    requiredCapital e1 bps ≤ requiredCapital e2 bps := by
  unfold requiredCapital
  exact div_le_div_right_nat (Nat.add_le_add_right (Nat.mul_le_mul_right bps h) _)

theorem requiredCapital_mono_bps {e b1 b2 : Nat} (h : b1 ≤ b2) :
    requiredCapital e b1 ≤ requiredCapital e b2 := by
  unfold requiredCapital
  exact div_le_div_right_nat (Nat.add_le_add_right (Nat.mul_le_mul_left e h) _)

/-- At full collateralization the requirement is exactly the exposure. -/
theorem requiredCapital_full (exposure : Nat) :
    requiredCapital exposure BPS = exposure := by
  unfold requiredCapital
  rw [Nat.mul_comm exposure BPS,
      Nat.mul_add_div (by decide : 0 < BPS) exposure (BPS - 1),
      Nat.div_eq_of_lt (by unfold BPS; decide),
      Nat.add_zero]

/-- A ratio of at most 100% never requires more than the exposure itself. -/
theorem requiredCapital_le_exposure {exposure bps : Nat} (h : bps ≤ BPS) :
    requiredCapital exposure bps ≤ exposure := by
  unfold requiredCapital
  have hBPS : 0 < BPS := by decide
  have hlt : (exposure * bps + (BPS - 1)) / BPS < exposure + 1 := by
    rw [Nat.div_lt_iff_lt_mul hBPS, Nat.add_mul, Nat.one_mul]
    have hm : exposure * bps ≤ exposure * BPS := Nat.mul_le_mul_left exposure h
    omega
  omega

theorem capacityLimit_zero_bps (capital : Nat) : capacityLimit capital 0 = 0 := by
  simp [capacityLimit]

theorem capacityLimit_mono_capital {c1 c2 bps : Nat} (h : c1 ≤ c2) :
    capacityLimit c1 bps ≤ capacityLimit c2 bps := by
  unfold capacityLimit
  exact div_le_div_right_nat (Nat.mul_le_mul_right BPS h)

/-- At full collateralization capacity equals capital. -/
theorem capacityLimit_full (capital : Nat) : capacityLimit capital BPS = capital := by
  unfold capacityLimit
  exact Nat.mul_div_left capital (by decide : 0 < BPS)

/-- The variance cushion is monotone in the assessed variance. -/
theorem requiredSolvency_mono_variance {v1 v2 floorBps : Nat} (h : v1 ≤ v2) :
    requiredSolvency v1 floorBps ≤ requiredSolvency v2 floorBps := by
  unfold requiredSolvency
  exact Nat.add_le_add_left
    (div_le_div_right_nat (Nat.mul_le_mul_left (BPS - floorBps) h)) floorBps

theorem requiredSolvency_zero (floorBps : Nat) :
    requiredSolvency 0 floorBps = floorBps := by
  simp [requiredSolvency]

/-- At variance `BPS` the cushion is full collateralization. -/
theorem requiredSolvency_full {floorBps : Nat} (h : floorBps ≤ BPS) :
    requiredSolvency BPS floorBps = BPS := by
  unfold requiredSolvency
  rw [Nat.mul_div_left (BPS - floorBps) (by decide : 0 < BPS)]
  omega

/-- The cushion never falls below the floor and never exceeds 100% collateralization. -/
theorem requiredSolvency_bounds {varianceBps floorBps : Nat}
    (hv : varianceBps ≤ BPS) (hf : floorBps ≤ BPS) :
    floorBps ≤ requiredSolvency varianceBps floorBps ∧
      requiredSolvency varianceBps floorBps ≤ BPS := by
  unfold requiredSolvency
  constructor
  · exact Nat.le_add_right floorBps _
  · have hm : (BPS - floorBps) * varianceBps ≤ (BPS - floorBps) * BPS :=
      Nat.mul_le_mul_left (BPS - floorBps) hv
    have hdiv : (BPS - floorBps) * varianceBps / BPS ≤ BPS - floorBps := by
      calc
        (BPS - floorBps) * varianceBps / BPS
            ≤ (BPS - floorBps) * BPS / BPS := div_le_div_right_nat hm
        _ = BPS - floorBps := Nat.mul_div_left _ (by decide : 0 < BPS)
    omega

/-- Partial settlement: pay the least of the request, the purse and the member capital. -/
def settlePay (requested purse capital : Nat) : Nat :=
  Nat.min requested (Nat.min purse capital)

/-- The uncovered remainder of a partial settlement. -/
def settleShortfall (requested purse capital : Nat) : Nat :=
  requested - settlePay requested purse capital

theorem settlePay_le_requested (requested purse capital : Nat) :
    settlePay requested purse capital ≤ requested :=
  Nat.min_le_left _ _

theorem settlePay_le_capital (requested purse capital : Nat) :
    settlePay requested purse capital ≤ capital :=
  Nat.le_trans (Nat.min_le_right _ _) (Nat.min_le_right _ _)

/-- A partial payout plus its shortfall is exactly the request: leverage does not create
    or destroy the obligation, it only records who could not meet it. -/
theorem settlePartial_conserves (requested purse capital : Nat) :
    settlePay requested purse capital + settleShortfall requested purse capital = requested := by
  unfold settleShortfall
  have h := settlePay_le_requested requested purse capital
  omega

theorem settlePartial_sound (requested purse capital : Nat) :
    settlePay requested purse capital ≤ requested ∧
      settlePay requested purse capital ≤ capital ∧
      settlePay requested purse capital + settleShortfall requested purse capital = requested :=
  ⟨settlePay_le_requested requested purse capital,
   settlePay_le_capital requested purse capital,
   settlePartial_conserves requested purse capital⟩

/-- The full-collateral invariant implies the solvency-ratio invariant at every ratio at or
    below 100%: the old rule is the `bps = 10000` special case. -/
theorem requiredCapital_le_capital_of_full {committed written capital bps : Nat}
    (h : committed + written ≤ capital) (hb : bps ≤ BPS) :
    requiredCapital (committed + written) bps ≤ capital :=
  Nat.le_trans (requiredCapital_le_exposure hb) h

/-- A single soundness statement joining the two rungs: the quantity a line requires and
    the quantity a book can carry agree at full collateralization, while the variance
    cushion stays inside `[floorBps, BPS]`. -/
theorem solvency_sound (exposure capital varianceBps floorBps : Nat)
    (hv : varianceBps ≤ BPS) (hf : floorBps ≤ BPS) :
    requiredCapital exposure BPS = exposure ∧
      capacityLimit capital BPS = capital ∧
      floorBps ≤ requiredSolvency varianceBps floorBps ∧
      requiredSolvency varianceBps floorBps ≤ BPS := by
  exact ⟨requiredCapital_full exposure, capacityLimit_full capital,
         (requiredSolvency_bounds hv hf).1, (requiredSolvency_bounds hv hf).2⟩

end RSure.Model.Solvency
