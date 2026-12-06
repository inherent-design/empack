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

end Empack.Spec.Publication
