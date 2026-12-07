namespace Empack.Spec.Operations
/- Latest work is provisional. Closure is admitted only after the owning runtime
   has retired its workers; neither this model nor an observer proves retirement. -/
structure Observation where
  closed : Bool
  latest : Option Nat
  result : Option Nat
  deriving DecidableEq
def report (s : Observation) (work : Nat) : Observation :=
  if s.closed then s else {s with latest := some work}
def finish (s : Observation) (result : Nat) : Observation :=
  if s.closed then s else ⟨true, none, some result⟩
def reports (s : Observation) : List Nat → Observation
  | [] => s
  | work :: rest => reports (report s work) rest
theorem work_never_changes_result (s : Observation) (work : Nat) :
    (report s work).result = s.result := by simp [report]; split <;> rfl
theorem work_never_changes_closure (s : Observation) (work : Nat) :
    (report s work).closed = s.closed := by simp [report]; split <;> rfl
theorem closed_observation_cannot_revive (latest result : Option Nat) (work : Nat) :
    report ⟨true,latest,result⟩ work = ⟨true,latest,result⟩ := by simp [report]
theorem live_observations_are_coalesced (latest result : Option Nat) (first last : Nat) :
    report (report ⟨false,latest,result⟩ first) last = ⟨false,some last,result⟩ := by simp [report]
theorem terminal_transition_hides_work (latest old : Option Nat) (result : Nat) :
    finish ⟨false,latest,old⟩ result = ⟨true,none,some result⟩ := by simp [finish]
theorem terminal_result_cannot_be_replaced (latest old : Option Nat) (result : Nat) :
    finish ⟨true,latest,old⟩ result = ⟨true,latest,old⟩ := by simp [finish]
theorem arbitrary_late_trace_preserves_terminal (latest result : Option Nat) (work : List Nat) :
    reports ⟨true,latest,result⟩ work = ⟨true,latest,result⟩ := by
  induction work with
  | nil => rfl
  | cons head tail ih => simpa [reports, report] using ih
theorem finished_result_survives_arbitrary_callbacks (latest old : Option Nat)
    (result : Nat) (work : List Nat) :
    reports (finish ⟨false,latest,old⟩ result) work = ⟨true,none,some result⟩ := by
  simp [finish, arbitrary_late_trace_preserves_terminal]
/- Result and worker faults are independent facts. Opaque natural identities
   do not encode Rust values, permissions, receipts, or native retirement. -/
inductive Driver where
  | returned (value : Nat)
  | failed (cause : Nat)
  | panicked (cause : Nat)
  deriving DecidableEq
inductive Headline where
  | returned (value : Nat)
  | failed (cause : Nat)
  deriving DecidableEq
def headline (driver : Driver) (faults : List Nat) : Headline :=
  match driver with
  | .failed cause => .failed cause
  | .returned value => match faults.getLast? with
    | some cause => .failed cause
    | none => .returned value
  | .panicked cause => .failed (faults.getLast?.getD cause)
structure Terminal where
  driver : Driver
  faults : List Nat
  primary : Headline
  deriving DecidableEq
def terminalize (driver : Driver) (faults : List Nat) : Terminal :=
  ⟨driver, faults, headline driver faults⟩
def retire (prior observed : List Nat) : List Nat := prior ++ observed
theorem terminal_keeps_driver (driver : Driver) (faults : List Nat) :
    (terminalize driver faults).driver = driver := rfl
theorem terminal_keeps_all_faults (driver : Driver) (faults : List Nat) :
    (terminalize driver faults).faults = faults := rfl
theorem driver_failure_priority (cause : Nat) (faults : List Nat) :
    (terminalize (.failed cause) faults).primary = .failed cause := rfl
theorem clean_return_is_success (value : Nat) :
    (terminalize (.returned value) []).primary = .returned value := rfl
theorem last_retirement_fault_is_headline (value cause : Nat) (prior : List Nat) :
    (terminalize (.returned value) (prior ++ [cause])).primary = .failed cause := by
  simp [terminalize, headline]
theorem panic_and_retirement_priority (driver cause : Nat) (prior : List Nat) :
    (terminalize (.panicked driver) (prior ++ [cause])).primary = .failed cause := by
  simp [terminalize, headline]
theorem panic_without_worker_fault (cause : Nat) :
    (terminalize (.panicked cause) []).primary = .failed cause := rfl
theorem prior_fault_survives (cause : Nat) (prior observed : List Nat)
    (present : cause ∈ prior) : cause ∈ retire prior observed := by
  simp only [retire, List.mem_append]; exact Or.inl present
theorem new_fault_survives (cause : Nat) (prior observed : List Nat)
    (present : cause ∈ observed) : cause ∈ retire prior observed := by
  simp only [retire, List.mem_append]; exact Or.inr present
theorem retirement_conserves_fault_count (prior observed : List Nat) :
    (retire prior observed).length = prior.length + observed.length := by simp [retire]
end Empack.Spec.Operations
