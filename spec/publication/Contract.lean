namespace Empack.Spec.Publication

/-- Observations are produced by the real guarded filesystem adapter, not a
    journal's progress bit. OTHER/MISSING never imply that no effect entered. -/
inductive Position where
  | original | target | other | missing
  deriving BEq, ReflBEq, LawfulBEq, DecidableEq, Repr
inductive Phase where
  | prepared | entered | restoring | settled | uncertain
  deriving BEq, ReflBEq, LawfulBEq, DecidableEq, Repr

def needsAfter (phase : Phase) (position : Position) : Bool :=
  phase != .settled && position != .target && phase != .restoring
def needsBefore (phase : Phase) : Bool := phase != .settled

/-- Native reconciliation classifies ORIGINAL/TARGET before this projection.
    Preparing restoration verifies only an original image that must be copied;
    absence of an original can mean removing an entered creation instead. -/
def restorePreview (position : Position) (originalPresent originalValid : Bool) : Bool :=
  (position == .original || position == .target) &&
    (position != .target || !originalPresent || originalValid)
theorem noop_restore_needs_no_image (present valid : Bool) :
    restorePreview .original present valid = true := by simp [restorePreview]
theorem needed_corrupt_original_refuses : restorePreview .target true false = false := rfl
theorem removing_created_target_needs_no_original (valid : Bool) :
    restorePreview .target false valid = true := by simp [restorePreview]
theorem unknown_target_refuses_restore (present valid : Bool) :
    restorePreview .other present valid = false := by simp [restorePreview]
theorem unexplained_missing_target_refuses_restore (present valid : Bool) :
    restorePreview .missing present valid = false := by simp [restorePreview]

theorem forward_before_needs_candidate : needsAfter .entered .original = true := rfl
theorem target_needs_no_forward_copy (phase : Phase) : needsAfter phase .target = false := by
  simp [needsAfter]
theorem settled_needs_no_forward_copy (position : Position) :
    needsAfter .settled position = false := by simp [needsAfter]
theorem restoration_needs_original : needsBefore .restoring = true := rfl
theorem uncertainty_keeps_original : needsBefore .uncertain = true := rfl

structure Payload where
  id : Nat
  bytes : Nat
  deriving BEq, DecidableEq, Repr
structure Custody where
  phase : Phase
  position : Position
  original : List Nat
  candidate : List Nat
  current : List Nat
  rollback : List Nat
  pending : List Nat
  readers : List Nat
  recovery : List Nat
  complete : Bool
  receipt : Bool
  stored : List Payload
  deriving Repr

def roots (s : Custody) : List Nat :=
  s.current ++ s.rollback ++ s.pending ++ s.readers ++ s.recovery ++
    (if needsBefore s.phase then s.original else []) ++
    (if needsAfter s.phase s.position then s.candidate else [])
def coherent (s : Custody) : Prop :=
  ∀ id ∈ roots s, ∃ p ∈ s.stored, p.id = id
def retire (s : Custody) : Custody :=
  if s.complete then { s with stored := s.stored.filter (fun p => decide (p.id ∈ roots s)) }
  else s

theorem incomplete_coverage_holds (s : Custody) (h : s.complete = false) : retire s = s := by
  simp [retire, h]
theorem retirement_preserves_receipt (s : Custody) : (retire s).receipt = s.receipt := by
  simp [retire]; split <;> rfl
theorem retirement_preserves_roots (s : Custody) : roots (retire s) = roots s := by
  simp [retire]; split <;> rfl
theorem retaining_payload_survives (s : Custody) (p : Payload)
    (present : p ∈ s.stored) (needed : p.id ∈ roots s) : p ∈ (retire s).stored := by
  by_cases h : s.complete = true
  · simp [retire, h, present, needed]
  · simp [retire, h, present]
theorem retirement_preserves_coherence (s : Custody) (h : coherent s) : coherent (retire s) := by
  intro id needed
  rw [retirement_preserves_roots] at needed
  obtain ⟨p, present, same⟩ := h id needed
  exact ⟨p, retaining_payload_survives s p present (same ▸ needed), same⟩
theorem retirement_idempotent (s : Custody) : retire (retire s) = retire s := by
  by_cases h : s.complete = true
  · simp [retire, h, roots, List.filter_filter, Bool.and_self]
  · simp [retire, h]
theorem retired_payload_was_unneeded (s : Custody) (p : Payload) (present : p ∈ s.stored)
    (gone : p ∉ (retire s).stored) : p.id ∉ roots s := by
  intro needed
  exact gone (retaining_payload_survives s p present needed)

/-- A successful commit discharges only phase-local custody. Independent
    current/rollback/reader/recovery roots remain explicit retaining obligations. -/
def settle (s : Custody) : Custody := { s with phase := .settled, receipt := true }

theorem settlement_keeps_independent_roots (s : Custody) :
    (settle s).current = s.current ∧ (settle s).rollback = s.rollback ∧
    (settle s).pending = s.pending ∧ (settle s).readers = s.readers ∧
    (settle s).recovery = s.recovery := by simp [settle]
theorem settlement_discharges_phase_copies (s : Custody) :
    roots (settle s) = s.current ++ s.rollback ++ s.pending ++ s.readers ++ s.recovery := by
  simp [roots, settle, needsBefore, needsAfter]
theorem settlement_preserves_stored (s : Custody) : (settle s).stored = s.stored := rfl
theorem settlement_records_receipt (s : Custody) : (settle s).receipt = true := rfl

/-- A partial native cleanup can remove any admitted subset. A failed or
    interrupted attempt leaves its remainder rather than replaying publication.
    `selected` is a checked observation, not serialized deletion authority. -/
def retireSelected (s : Custody) (selected : List Nat) : Custody :=
  if s.complete then
    { s with stored := s.stored.filter (fun p =>
      decide (p.id ∈ roots s) || decide (p.id ∉ selected)) }
  else s

theorem partial_retirement_preserves_roots (s : Custody) (selected : List Nat) :
    roots (retireSelected s selected) = roots s := by
  simp [retireSelected]; split <;> rfl
theorem partial_retirement_preserves_receipt (s : Custody) (selected : List Nat) :
    (retireSelected s selected).receipt = s.receipt := by
  simp [retireSelected]; split <;> rfl
theorem partial_retirement_keeps_needed (s : Custody) (selected : List Nat) (p : Payload)
    (present : p ∈ s.stored) (needed : p.id ∈ roots s) :
    p ∈ (retireSelected s selected).stored := by
  by_cases h : s.complete = true
  · simp [retireSelected, h, present, needed]
  · simp [retireSelected, h, present]
theorem partial_retirement_preserves_coherence (s : Custody) (selected : List Nat)
    (h : coherent s) : coherent (retireSelected s selected) := by
  intro id needed
  rw [partial_retirement_preserves_roots] at needed
  obtain ⟨p, present, same⟩ := h id needed
  exact ⟨p, partial_retirement_keeps_needed s selected p present (same ▸ needed), same⟩
theorem partial_retirement_holds_unknown (s : Custody) (selected : List Nat)
    (h : s.complete = false) : retireSelected s selected = s := by
  simp [retireSelected, h]
theorem partial_retirement_idempotent (s : Custody) (selected : List Nat) :
    retireSelected (retireSelected s selected) selected = retireSelected s selected := by
  by_cases h : s.complete = true
  · simp [retireSelected, h, roots, List.filter_filter, Bool.and_self]
  · simp [retireSelected, h]

/-- Successful physical retirement discharges eligible work. Filesystem failure
    is an unchanged transition, so no unconditional liveness is claimed. -/
def garbage (s : Custody) := s.stored.filter (fun p => decide (p.id ∉ roots s))
theorem successful_retirement_discharges (s : Custody) (h : s.complete = true) :
    garbage (retire s) = [] := by
  unfold garbage
  rw [retirement_preserves_roots]
  simp only [retire, h, ↓reduceIte]
  apply List.filter_eq_nil_iff.mpr
  intro p present
  simp only [List.mem_filter, decide_eq_true_eq] at present
  simp [present.2]
theorem successful_retirement_progress (s : Custody) (complete : s.complete = true)
    (eligible : 0 < (garbage s).length) : (garbage (retire s)).length < (garbage s).length := by
  simpa [successful_retirement_discharges s complete] using eligible

/-- This ledger bounds retained-byte accounting, not heap, OS allocation, or
    complete inventory discovery. The Rust adapter must measure every charge. -/
structure Ledger where
  stored : Nat
  reserved : Nat
  limit : Nat
  deriving DecidableEq, Repr
def within (l : Ledger) := l.stored + l.reserved ≤ l.limit
def reserve (l : Ledger) (bytes : Nat) : Option Ledger :=
  if l.stored + (l.reserved + bytes) ≤ l.limit then
    some { l with reserved := l.reserved + bytes }
  else none
def consume (l : Ledger) (bytes : Nat) : Option Ledger :=
  if bytes ≤ l.reserved then
    some { l with stored := l.stored + bytes, reserved := l.reserved - bytes }
  else none
theorem reservation_preserves_bound (l next : Ledger) (n : Nat) (h : reserve l n = some next) :
    within next := by
  simp only [reserve] at h
  split at h
  · cases Option.some.inj h
    assumption
  · cases h
theorem exhausted_reservation_refuses (l : Ledger) (n : Nat)
    (h : l.limit < l.stored + (l.reserved + n)) : reserve l n = none := by
  simp [reserve, Nat.not_le_of_lt h]
theorem consume_preserves_charge (l next : Ledger) (n : Nat) (h : consume l n = some next) :
    next.stored + next.reserved = l.stored + l.reserved := by
  simp only [consume] at h
  split at h
  · cases Option.some.inj h
    dsimp
    omega
  · cases h
theorem consume_preserves_bound (l next : Ledger) (n : Nat)
    (safe : within l) (h : consume l n = some next) : within next := by
  simp only [consume] at h
  split at h
  · cases Option.some.inj h
    unfold within at *
    dsimp
    omega
  · cases h
theorem unreserved_charge_refuses (l : Ledger) (n : Nat) (h : l.reserved < n) :
    consume l n = none := by simp [consume, Nat.not_le_of_lt h]

/- One common private-state owner admits a peak, not a second charge for bytes
    already materialized within that peak. The native adapter must supply a
    complete observation, persistent root identity, an exclusive kernel owner,
    and worker holds. These propositions do not manufacture those witnesses. -/
namespace Budget
structure Claim where
  epoch : Nat
  peak : Nat
  workers : Nat
  deriving DecidableEq, Repr
structure State where
  actual : Nat
  limit : Nat
  nextEpoch : Nat
  claim : Option Claim
  deriving DecidableEq, Repr
def booked (s : State) : Nat :=
  match s.claim with
  | none => s.actual
  | some c => max s.actual c.peak
def admit (s : State) (request : Nat) : Option State :=
  if s.claim.isNone && decide (s.actual + request ≤ s.limit) then
    some { s with nextEpoch := s.nextEpoch + 1, claim := some ⟨s.nextEpoch, s.actual + request, 0⟩ }
  else none
def materialize (s : State) (bytes : Nat) : Option State :=
  match s.claim with
  | none => none
  | some c => if s.actual + bytes ≤ c.peak then some { s with actual := s.actual + bytes }
              else none
def release (s : State) (epoch : Nat) : Option State :=
  match s.claim with
  | none => none
  | some c => if c.epoch = epoch ∧ c.workers = 0 then some { s with claim := none }
              else none
/-- Losing an observer is deliberately not a retirement transition. -/
def observerLost (s : State) : State := s
/-- Reconciliation uses a newly observed complete inventory. It discharges only
    unused allowance after native worker closure, retaining all actual charges.
    Overruns remain visible; reconciliation does not pretend to repair them. -/
def reconcile (s : State) (epoch observed : Nat) : Option State :=
  (release s epoch).map fun next => { next with actual := observed }

theorem live_claim_refuses_second_admission (s : State) (c : Claim) (n : Nat)
    (h : s.claim = some c) : admit s n = none := by simp [admit, h]
theorem successful_admission_is_bounded (s next : State) (n : Nat)
    (h : admit s n = some next) : booked next ≤ s.limit := by
  simp only [admit] at h
  split at h
  next allowed =>
    cases Option.some.inj h
    simp only [Bool.and_eq_true, decide_eq_true_eq] at allowed
    simp only [booked, Nat.max_eq_right (Nat.le_add_right s.actual n)]
    exact allowed.2
  next => cases h
theorem materialization_never_double_charges (s next : State) (n : Nat)
    (h : materialize s n = some next) : booked next = booked s := by
  cases hc : s.claim with
  | none => simp [materialize, hc] at h
  | some c =>
    simp only [materialize, hc] at h
    split at h
    next capacity =>
      cases Option.some.inj h
      have old : s.actual ≤ c.peak := by omega
      simp [booked, hc, Nat.max_eq_right old, Nat.max_eq_right capacity]
    next => cases h
theorem wrong_epoch_cannot_release (s : State) (c : Claim) (epoch : Nat)
    (h : s.claim = some c) (wrong : c.epoch ≠ epoch) : release s epoch = none := by
  simp [release, h, wrong]
theorem live_worker_cannot_release (s : State) (c : Claim) (epoch : Nat)
    (h : s.claim = some c) (live : c.workers ≠ 0) : release s epoch = none := by
  simp [release, h, live]
theorem release_preserves_stored_charge (s next : State) (epoch : Nat)
    (h : release s epoch = some next) : next.actual = s.actual := by
  cases hc : s.claim with
  | none => simp [release, hc] at h
  | some c =>
    simp only [release, hc] at h
    split at h
    · cases Option.some.inj h; rfl
    · cases h
theorem repeated_release_refuses (s next : State) (epoch : Nat)
    (h : release s epoch = some next) : release next epoch = none := by
  cases hc : s.claim with
  | none => simp [release, hc] at h
  | some c =>
    simp only [release, hc] at h
    split at h
    · cases Option.some.inj h; rfl
    · cases h
theorem reconciliation_keeps_observed_charge (s next : State) (epoch observed : Nat)
    (h : reconcile s epoch observed = some next) : next.actual = observed := by
  unfold reconcile at h
  cases he : release s epoch with
  | none => simp [he] at h
  | some value =>
    simp only [he, Option.map_some] at h
    cases Option.some.inj h
    rfl
theorem observer_loss_preserves_claim (s : State) :
    (observerLost s).claim = s.claim ∧ booked (observerLost s) = booked s := by
  simp [observerLost]
end Budget

namespace Association
inductive Saved where
  | absent | invalid | complete (identity : Nat)
  deriving BEq, ReflBEq, LawfulBEq, DecidableEq, Repr
structure State where
  saved : Saved
  outside : List Nat
  unknown : Bool
  deriving BEq, DecidableEq, Repr
/-- Validation, exact root identity, the native lock and a complete synced record
    are admitted observations; this does not model filesystem durability. -/
def admitted (s : State) (expected : Nat) (owned ready : Bool) : Bool :=
  match s.saved with
  | .invalid => false
  | .complete identity => identity == expected
  | .absent => !s.unknown && owned && ready
def publishReady (s : State) (expected : Nat) (owned ready : Bool) : State :=
  if admitted s expected owned ready && s.saved == .absent then
    { s with saved := .complete expected } else s
def stage (s : State) (fragment : Nat) : State := { s with outside := s.outside ++ [fragment] }
theorem staging_does_not_authorize (s : State) (fragment expected : Nat) (owned ready : Bool) :
    admitted (stage s fragment) expected owned ready = admitted s expected owned ready := rfl
theorem staging_preserves_canonical_record (s : State) (fragment : Nat) :
    (stage s fragment).saved = s.saved := rfl
theorem initialization_preserves_all_orphans (s : State) (expected : Nat) (owned ready : Bool) :
    (publishReady s expected owned ready).outside = s.outside := by
  unfold publishReady
  split <;> rfl
theorem existing_record_is_never_rewritten (identity expected : Nat) (outside : List Nat)
    (unknown owned ready : Bool) :
    publishReady ⟨.complete identity,outside,unknown⟩ expected owned ready = ⟨.complete identity,outside,unknown⟩ := by
  simp [publishReady]
theorem invalid_record_is_held (expected : Nat) (outside : List Nat) (unknown owned ready : Bool) :
    publishReady ⟨.invalid,outside,unknown⟩ expected owned ready = ⟨.invalid,outside,unknown⟩ := by
  simp [publishReady, admitted]
theorem unknown_unassociated_state_is_held (expected : Nat) (outside : List Nat) (owned ready : Bool) :
    admitted ⟨.absent,outside,true⟩ expected owned ready = false := by simp [admitted]
theorem missing_owner_cannot_publish (expected : Nat) (outside : List Nat) (unknown ready : Bool) :
    publishReady ⟨.absent,outside,unknown⟩ expected false ready = ⟨.absent,outside,unknown⟩ := by
  simp [publishReady, admitted]
theorem partial_record_cannot_publish (expected : Nat) (outside : List Nat) (unknown owned : Bool) :
    publishReady ⟨.absent,outside,unknown⟩ expected owned false = ⟨.absent,outside,unknown⟩ := by
  simp [publishReady, admitted]
theorem ready_owner_can_publish_without_discarding_scratch (expected : Nat) (outside : List Nat) :
    publishReady ⟨.absent,outside,false⟩ expected true true = ⟨.complete expected,outside,false⟩ := by
  simp [publishReady, admitted]
theorem another_identity_never_gains_admission (identity expected : Nat) (outside : List Nat)
    (unknown owned ready : Bool) (different : identity ≠ expected) :
    admitted ⟨.complete identity,outside,unknown⟩ expected owned ready = false := by
  simp [admitted, different]
end Association

end Empack.Spec.Publication
