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
end Empack.Spec.Operations
