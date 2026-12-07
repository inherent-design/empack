namespace Empack.Spec.Subscription

/-- Opaque identity labels. Rust checks real pack names, origins, and channels. -/
structure Binding where
  pack : Nat
  origin : Nat
  channel : Nat
  deriving BEq, ReflBEq, LawfulBEq, DecidableEq, Repr
structure Floor where
  binding : Binding
  sequence : Nat
  payload : Nat
  deriving BEq, ReflBEq, LawfulBEq, DecidableEq, Repr

/-- Adopted floor relation: a new authenticated offer may advance. Equal
    sequence requires the same exact payload. The record's floor is not a
    signature, root-currentness, publication, or installation proof. -/
def floorAdmits (expected : Binding) (sequence payload : Nat) (floor : Floor) : Bool :=
  floor.binding == expected && decide (floor.sequence ≤ sequence) &&
    (floor.sequence != sequence || floor.payload == payload)
def incoming (authenticated compatible : Bool) (candidate : Floor) (floor : Option Floor) : Bool :=
  authenticated && compatible && floor.all (floorAdmits candidate.binding candidate.sequence candidate.payload)
/-- Saved revalidation consumes an observation and requires exact stored
    agreement. Authentication and compatibility remain independent witnesses. -/
def saved (authenticated compatible observed : Bool) (candidate : Floor) (floor : Option Floor) : Bool :=
  incoming authenticated compatible candidate floor && observed && floor == some candidate

/-- Publisher ordering authenticates the previous pointer without requiring its
    old engine requirement to remain eligible. At an equal sequence, exact payload
    identity, rather than decoded document equality, is the shared retry contract. -/
def publisherRetry (candidate prior : Floor) : Bool :=
  candidate.binding == prior.binding &&
    (decide (prior.sequence < candidate.sequence) ||
      (prior.sequence == candidate.sequence && prior.payload == candidate.payload))
theorem publisher_retry_matches_eligible_subscriber (candidate prior : Floor)
    (binding : prior.binding = candidate.binding) :
    publisherRetry candidate prior = incoming true true candidate (some prior) := by
  by_cases advanced : prior.sequence < candidate.sequence
  · simp [publisherRetry, incoming, floorAdmits, binding, advanced,
      Nat.le_of_lt advanced, Nat.ne_of_lt advanced]
  · by_cases equal : prior.sequence = candidate.sequence
    · simp [publisherRetry, incoming, floorAdmits, binding, equal]
    · have not_le : ¬prior.sequence ≤ candidate.sequence := by
        intro h
        exact advanced (Nat.lt_of_le_of_ne h equal)
      simp [publisherRetry, incoming, floorAdmits, binding, advanced, equal, not_le]
theorem equal_sequence_retry_requires_payload (candidate prior : Floor)
    (binding : prior.binding = candidate.binding) (sequence : prior.sequence = candidate.sequence) :
    publisherRetry candidate prior = (prior.payload == candidate.payload) := by
  simp [publisherRetry, binding, sequence]
theorem exact_publisher_retry (candidate : Floor) : publisherRetry candidate candidate = true := by
  simp [publisherRetry]
theorem publisher_may_advance (candidate prior : Floor)
    (binding : prior.binding = candidate.binding) (sequence : prior.sequence < candidate.sequence) :
    publisherRetry candidate prior = true := by simp [publisherRetry, binding, sequence]

theorem saved_has_exact_floor (auth compat observed : Bool) (candidate : Floor) (floor : Option Floor)
    (h : saved auth compat observed candidate floor = true) : floor = some candidate := by
  simp_all [saved]
theorem saved_needs_authentication (compat observed : Bool) (candidate : Floor) (floor : Option Floor) :
    saved false compat observed candidate floor = false := by simp [saved, incoming]
theorem saved_needs_observation (auth compat : Bool) (candidate : Floor) (floor : Option Floor) :
    saved auth compat false candidate floor = false := by simp [saved]
theorem saved_needs_compatibility (auth observed : Bool) (candidate : Floor) (floor : Option Floor) :
    saved auth false observed candidate floor = false := by simp [saved, incoming]
theorem saved_missing_floor_refuses (auth compat observed : Bool) (candidate : Floor) :
    saved auth compat observed candidate none = false := by simp [saved]
theorem exact_authenticated_saved_pair (candidate : Floor) :
    saved true true true candidate (some candidate) = true := by simp [saved, incoming, floorAdmits]
theorem incoming_without_floor (candidate : Floor) : incoming true true candidate none = true := rfl
theorem incoming_can_advance (candidate old : Floor)
    (binding : old.binding = candidate.binding) (seq : old.sequence < candidate.sequence) :
    incoming true true candidate (some old) = true := by
  simp [incoming, floorAdmits, binding, Nat.le_of_lt seq, Nat.ne_of_lt seq]
theorem older_offer_refuses (candidate old : Floor) (h : candidate.sequence < old.sequence) :
    incoming true true candidate (some old) = false := by simp [incoming, floorAdmits, Nat.not_le_of_lt h]
theorem stored_older_pair_refuses (candidate old : Floor) (h : old.sequence ≠ candidate.sequence) :
    saved true true true candidate (some old) = false := by
  have neq : old ≠ candidate := fun equal => h (congrArg Floor.sequence equal)
  simp [saved, neq]
theorem same_sequence_changed_bytes_refuse (candidate old : Floor)
    (seq : old.sequence = candidate.sequence) (bytes : old.payload ≠ candidate.payload) :
    incoming true true candidate (some old) = false := by simp [incoming, floorAdmits, seq, bytes]

end Empack.Spec.Subscription
