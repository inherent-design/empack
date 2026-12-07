namespace Empack.Spec.Migration

/-- Mode admission only; no claim about parsing, transport, or execution. -/
def allowed (json preview : Bool) : Bool := !json || preview

theorem structured_requires_preview (preview : Bool) : allowed true preview = preview := by
  simp [allowed]
theorem text_preserves_application (preview : Bool) : allowed false preview = true := by
  simp [allowed]
theorem preview_allows_both_formats (json : Bool) : allowed json true = true := by
  simp [allowed]
theorem placement_independent (json before after : Bool) (same_mode : before = after) :
    allowed json before = allowed json after := by rw [same_mode]

end Empack.Spec.Migration
