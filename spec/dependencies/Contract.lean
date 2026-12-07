namespace Empack.Spec.Dependencies

/-- An opaque complete retained lock value. Equality is structural, not a hash claim.
    Native decoding, canonical identity, and byte verification remain separate gates. -/
structure State where
  roots : List Nat
  lock : String
  deriving BEq, DecidableEq, Repr

inductive Target where
  | intent | bindings | lock
  | installed (key : Nat)
  | other (key : Nat)
  deriving BEq, DecidableEq, Repr

def document : Target → Bool
  | .intent | .bindings | .lock => true
  | .installed _ | .other _ => false
def documentsOnly (changes : List Target) : Bool := changes.all document

/-- Existing selections need both a semantic and a native footprint witness.
    Presence, freshness, and exact grant ownership are admitted native observations. -/
def restoreAllowed (s proposed : State) (key : Nat) (retained fresh grant : Bool)
    (changes : List Target) : Bool :=
  !s.roots.contains key && retained && (s.lock == proposed.lock) && fresh && grant && documentsOnly changes

def restore (s : State) (key : Nat) : State := ⟨s.roots ++ [key], s.lock⟩
def applyRestore (s proposed : State) (key : Nat) (retained fresh grant : Bool)
    (changes : List Target) : State :=
  if restoreAllowed s proposed key retained fresh grant changes then restore s key else s

theorem restoration_preserves_complete_lock (s : State) (key : Nat) :
    (restore s key).lock = s.lock := rfl
theorem refused_restoration_preserves_state (s proposed : State) (key : Nat)
    (retained fresh grant : Bool) (changes : List Target)
    (h : restoreAllowed s proposed key retained fresh grant changes = false) :
    applyRestore s proposed key retained fresh grant changes = s := by simp [applyRestore, h]
theorem any_restoration_preserves_lock (s proposed : State) (key : Nat)
    (retained fresh grant : Bool) (changes : List Target) :
    (applyRestore s proposed key retained fresh grant changes).lock = s.lock := by
  unfold applyRestore
  split <;> rfl
theorem direct_root_requires_existing_authorization (s proposed : State) (key : Nat)
    (h : s.roots.contains key = true) (retained fresh grant : Bool) (changes : List Target) :
    restoreAllowed s proposed key retained fresh grant changes = false := by
  have member : key ∈ s.roots := by simpa using h
  simp [restoreAllowed, member]
theorem missing_selection_cannot_be_restored (s proposed : State) (key : Nat)
    (fresh grant : Bool) (changes : List Target) :
    restoreAllowed s proposed key false fresh grant changes = false := by simp [restoreAllowed]
theorem different_lock_requires_update (s proposed : State) (key : Nat)
    (h : s.lock ≠ proposed.lock) (retained fresh grant : Bool) (changes : List Target) :
    restoreAllowed s proposed key retained fresh grant changes = false := by simp [restoreAllowed, h]
theorem stale_basis_refuses (s proposed : State) (key : Nat)
    (retained grant : Bool) (changes : List Target) :
    restoreAllowed s proposed key retained false grant changes = false := by simp [restoreAllowed]
theorem missing_grant_refuses (s proposed : State) (key : Nat)
    (retained fresh : Bool) (changes : List Target) :
    restoreAllowed s proposed key retained fresh false changes = false := by simp [restoreAllowed]
theorem installed_write_is_not_declaration_restoration (s proposed : State) (key target : Nat)
    (retained fresh grant : Bool) (rest : List Target) :
    restoreAllowed s proposed key retained fresh grant (.installed target :: rest) = false := by
  simp [restoreAllowed, documentsOnly, document]
theorem installed_write_anywhere_refuses (s proposed : State) (key target : Nat)
    (retained fresh grant : Bool) (before after : List Target) :
    restoreAllowed s proposed key retained fresh grant (before ++ .installed target :: after) = false := by
  simp [restoreAllowed, documentsOnly, document]
theorem unrelated_roots_preserved (s : State) (key other : Nat) (different : other ≠ key) :
    (restore s key).roots.contains other = s.roots.contains other := by
  simp [restore, different]
theorem restoration_is_not_implicit_collection (s : State) (key : Nat) :
    (restore s key).roots.length = s.roots.length + 1 := by simp [restore]

inductive Refusal where
  | required | incomplete | none
  deriving BEq, DecidableEq, Repr

/-- Retained required edges and potentially relevant unknown evidence differ.
    Proven-unrelated issues do not occur in either input list. -/
def removal (required unknown : List Nat) (ack : Bool) : Refusal :=
  if !required.isEmpty then .required
  else if !unknown.isEmpty && !ack then .incomplete
  else .none
theorem known_requirements_win (key : Nat) (required unknown : List Nat) (ack : Bool) :
    removal (key :: required) unknown ack = .required := by simp [removal]
theorem acknowledgement_accepts_only_unknown (unknown : List Nat) :
    removal [] unknown true = .none := by simp [removal]
theorem unknown_without_acknowledgement_refuses (key : Nat) (unknown : List Nat) :
    removal [] (key :: unknown) false = .incomplete := by simp [removal]
theorem complete_unrelated_evidence_does_not_block (ack : Bool) :
    removal [] [] ack = .none := by simp [removal]

end Empack.Spec.Dependencies
