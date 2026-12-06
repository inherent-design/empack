import Base
# Reconciliation/classification and validity are native observations, not journal bits.
def restore_preview(original:Bool,+target:Bool,present:Bool,valid:Bool) -> Bool:
 Bool.and(Bool.or(original,target),Bool.or(Bool.not(target),Bool.or(Bool.not(present),valid)))
law noop_restore_skips_unused_image:
 for present:Bool
 for valid:Bool
 {restore_preview(True{},False{},present,valid) == True{} : Bool}
def noop_restore_skips_unused_image(present,valid): {==}
law needed_bad_original_blocks_preview:
 {restore_preview(False{},True{},True{},False{}) == False{} : Bool}
def needed_bad_original_blocks_preview(): {==}
law created_target_has_no_original_copy:
 for valid:Bool
 {restore_preview(False{},True{},False{},valid) == True{} : Bool}
def created_target_has_no_original_copy(valid): {==}
law unknown_restore_position_refuses:
 for present:Bool
 for valid:Bool
 {restore_preview(False{},False{},present,valid) == False{} : Bool}
def unknown_restore_position_refuses(present,valid): {==}
type Association is Data:
 NoAssociation{}
 InvalidAssociation{}
 ValidAssociation{identity:Nat}
def association_admitted(saved:Association,expected:Nat,unknown:Bool,owned:Bool,ready:Bool) -> Bool:
 match saved:
  case NoAssociation{}: Bool.and(Bool.not(unknown),Bool.and(owned,ready))
  case InvalidAssociation{}: False{}
  case ValidAssociation{identity}: Nat.is_eq(identity,expected)
def initialize_association(saved:Association,expected:Nat,unknown:Bool,owned:Bool,ready:Bool) -> Association:
 match saved:
  case NoAssociation{}:
   Bool.pick(Association,Bool.and(Bool.not(unknown),Bool.and(owned,ready)),ValidAssociation{expected},NoAssociation{})
  case InvalidAssociation{}: InvalidAssociation{}
  case ValidAssociation{identity}: ValidAssociation{identity}
def same_association(left:Association,right:Association) -> Bool:
 match left:
  case NoAssociation{}:
   match right:
    case NoAssociation{}: True{}
    case _: False{}
  case InvalidAssociation{}:
   match right:
    case InvalidAssociation{}: True{}
    case _: False{}
  case ValidAssociation{identity}:
   match right:
    case ValidAssociation{other}: Nat.is_eq(identity,other)
    case _: False{}
def association_known(saved:Association,expected:Nat) -> Bool:
 match saved:
  case ValidAssociation{identity}: Nat.is_eq(identity,expected)
  case _: False{}
def association_absent(saved:Association) -> Bool:
 match saved:
  case NoAssociation{}: True{}
  case _: False{}
law invalid_association_cannot_admit:
 for expected:Nat
 for unknown:Bool
 for owned:Bool
 for ready:Bool
 {association_admitted(InvalidAssociation{},expected,unknown,owned,ready) == False{} : Bool}
def invalid_association_cannot_admit(expected,unknown,owned,ready): {==}
law unknown_unassociated_cannot_admit:
 for expected:Nat
 for owned:Bool
 for ready:Bool
 {association_admitted(NoAssociation{},expected,True{},owned,ready) == False{} : Bool}
def unknown_unassociated_cannot_admit(expected,owned,ready): {==}
law existing_association_is_read_only:
 for identity:Nat
 for expected:Nat
 for unknown:Bool
 for owned:Bool
 for ready:Bool
 {initialize_association(ValidAssociation{identity},expected,unknown,owned,ready) == ValidAssociation{identity} : Association}
def existing_association_is_read_only(identity,expected,unknown,owned,ready): {==}
law association_without_owner_is_not_published:
 for expected:Nat
 for unknown:Bool
 for ready:Bool
 {initialize_association(NoAssociation{},expected,unknown,False{},ready) == NoAssociation{} : Association}
def association_without_owner_is_not_published(expected,unknown,ready):
 match unknown:
  case True{}: {==}
  case False{}: {==}
law incomplete_association_is_not_published:
 for expected:Nat
 for unknown:Bool
 for owned:Bool
 {initialize_association(NoAssociation{},expected,unknown,owned,False{}) == NoAssociation{} : Association}
def incomplete_association_is_not_published(expected,unknown,owned):
 match unknown:
  case True{}: {==}
  case False{}:
   match owned:
    case True{}: {==}
    case False{}: {==}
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

# One persistent owner. Observer loss is not physical worker retirement.
# Rust supplies native root/record identities and actual worker-owned holds.
type Reservation is Data:
 Idle{}
 Claimed{epoch:Nat,workers:Nat}
def admission_available(owner:Reservation) -> Bool:
 match owner:
  case Idle{}: True{}
  case Claimed{epoch,workers}: False{}
def release_allowed(owner:Reservation,epoch:Nat) -> Bool:
 match owner:
  case Idle{}: False{}
  case Claimed{claim_epoch,workers}: Bool.and(Nat.is_eq(claim_epoch,epoch),Nat.is_eq(workers,0n))
def observer_lost(owner:Reservation) -> Reservation:
 owner
def materialization_allowed(owner:Reservation,actual:Nat,peak:Nat,bytes:Nat) -> Bool:
 match owner:
  case Idle{}: False{}
  case Claimed{epoch,workers}: Nat.is_le(Nat.add(actual,bytes),peak)
def booked_within(owner:Reservation,actual:Nat,peak:Nat,+limit:Nat) -> Bool:
 match owner:
  case Idle{}: Nat.is_le(actual,limit)
  case Claimed{epoch,workers}: Bool.and(Nat.is_le(actual,limit),Nat.is_le(peak,limit))
law missing_claim_cannot_materialize:
 for actual: Nat
 for peak: Nat
 for bytes: Nat
 {materialization_allowed(Idle{},actual,peak,bytes) == False{} : Bool}
def missing_claim_cannot_materialize(actual,peak,bytes): {==}
law missing_claim_cannot_release:
 for epoch: Nat
 {release_allowed(Idle{},epoch) == False{} : Bool}
def missing_claim_cannot_release(epoch): {==}
law existing_claim_refuses_admission:
 for epoch: Nat
 for workers: Nat
 {admission_available(Claimed{epoch,workers}) == False{} : Bool}
def existing_claim_refuses_admission(epoch,workers): {==}
law observer_loss_preserves_owner:
 for owner: Reservation
 {observer_lost(owner) == owner : Reservation}
def observer_loss_preserves_owner(owner): {==}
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
