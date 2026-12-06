import Base
# Pure payload-need/admission projection. Exact identities, complete root
# discovery, physical unlink, native locks, and u64 charge observations are Rust
# obligations. Lean separately proves list-root safety, progress and accounting.
type Phase is Data:
 Prepared{}
 Entered{}
 Restoring{}
 Settled{}
 Uncertain{}
type Position is Data:
 Original{}
 Target{}
 Other{}
 Missing{}
def needs_after(phase:Phase,position:Position) -> Bool:
 match phase:
  case Settled{}: False{}
  case Restoring{}: False{}
  case _:
   match position:
    case Target{}: False{}
    case _: True{}
def needs_before(phase:Phase) -> Bool:
 match phase:
  case Settled{}: False{}
  case _: True{}
def eligible(complete:Bool,needed:Bool,pinned:Bool) -> Bool:
 Bool.and(complete,Bool.and(Bool.not(needed),Bool.not(pinned)))
def reserve_allowed(stored:Nat,reserved:Nat,limit:Nat,request:Nat) -> Bool:
 Nat.is_le(Nat.add(stored,Nat.add(reserved,request)),limit)
def consume_allowed(reserved:Nat,request:Nat) -> Bool:
 Nat.is_le(request,reserved)
law settled_after_unneeded:
 for position: Position
 {needs_after(Settled{},position) == False{} : Bool}
def settled_after_unneeded(position): {==}
law restoring_uses_original:
 {needs_before(Restoring{}) == True{} : Bool}
def restoring_uses_original(): {==}
law uncertain_keeps_original:
 {needs_before(Uncertain{}) == True{} : Bool}
def uncertain_keeps_original(): {==}
law target_needs_no_forward_copy:
 for phase: Phase
 {needs_after(phase,Target{}) == False{} : Bool}
def target_needs_no_forward_copy(phase):
 match phase:
  case Prepared{}: {==}
  case Entered{}: {==}
  case Restoring{}: {==}
  case Settled{}: {==}
  case Uncertain{}: {==}
law incomplete_holds:
 for needed: Bool
 for pinned: Bool
 {eligible(False{},needed,pinned) == False{} : Bool}
def incomplete_holds(needed,pinned): {==}
law needed_holds:
 for complete: Bool
 for pinned: Bool
 {eligible(complete,True{},pinned) == False{} : Bool}
def needed_holds(complete,pinned):
 match complete:
  case True{}: {==}
  case False{}: {==}
law pinned_holds:
 for complete: Bool
 for needed: Bool
 {eligible(complete,needed,True{}) == False{} : Bool}
def pinned_holds(complete,needed):
 match complete:
  case False{}: {==}
  case True{}:
   match needed:
    case False{}: {==}
    case True{}: {==}

# A partial cleanup must keep both independently pinned bytes and everything
# outside the selected set. Failure/partial effects do not erase publication.
def keep_payload(complete:Bool,needed:Bool,pinned:Bool,selected:Bool) -> Bool:
 Bool.or(Bool.not(selected),Bool.not(eligible(complete,needed,pinned)))
law unselected_payload_survives:
 for complete: Bool
 for needed: Bool
 for pinned: Bool
 {keep_payload(complete,needed,pinned,False{}) == True{} : Bool}
def unselected_payload_survives(complete,needed,pinned): {==}
law independent_pin_survives_settlement:
 for complete: Bool
 for selected: Bool
 {keep_payload(complete,False{},True{},selected) == True{} : Bool}
def independent_pin_survives_settlement(complete,selected):
 match complete:
  case False{}:
   match selected:
    case False{}: {==}
    case True{}: {==}
  case True{}:
   match selected:
    case False{}: {==}
    case True{}: {==}
law needed_survives_partial_cleanup:
 for complete: Bool
 for pinned: Bool
 for selected: Bool
 {keep_payload(complete,True{},pinned,selected) == True{} : Bool}
def needed_survives_partial_cleanup(complete,pinned,selected):
 match complete:
  case False{}:
   match selected:
    case False{}: {==}
    case True{}: {==}
  case True{}:
   match selected:
    case False{}: {==}
    case True{}: {==}
