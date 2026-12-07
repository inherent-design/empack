import Base
# Adapted from rules' typed floor/saved-exact relations. Crypto, schema, URL,
# engine compatibility and host authority are not implemented by this model.
type Binding is Data:
 Binding{pack:Nat,origin:Nat,channel:Nat}
type Floor is Data:
 Floor{binding:Binding,sequence:Nat,payload:Nat}
def same_binding(a:Binding,b:Binding) -> Bool:
 match a b:
  case Binding{ap,ao,ac} Binding{bp,bo,bc}: Bool.and(Nat.is_eq(ap,bp),Bool.and(Nat.is_eq(ao,bo),Nat.is_eq(ac,bc)))
def same_floor(a:Floor,b:Floor) -> Bool:
 match a b:
  case Floor{ab,as,ap} Floor{bb,bs,bp}: Bool.and(same_binding(ab,bb),Bool.and(Nat.is_eq(as,bs),Nat.is_eq(ap,bp)))
def floor_admits(expected:Binding,+sequence:Nat,payload:Nat,f:Floor) -> Bool:
 match f:
  case Floor{binding,+old_sequence,old_payload}: Bool.and(same_binding(expected,binding),Bool.and(Nat.is_le(old_sequence,sequence),Bool.or(Bool.not(Nat.is_eq(old_sequence,sequence)),Nat.is_eq(old_payload,payload))))
def optional_floor(floor:Maybe<&2,Floor>,candidate:Floor) -> Bool:
 match floor:
  case None{}: True{}
  case Some{old}:
   match candidate:
    case Floor{binding,sequence,payload}: floor_admits(binding,sequence,payload,old)
def incoming(auth:Bool,compatible:Bool,candidate:Floor,floor:Maybe<&2,Floor>) -> Bool:
 Bool.and(auth,Bool.and(compatible,optional_floor(floor,candidate)))
def exact_floor(candidate:Floor,floor:Maybe<&2,Floor>) -> Bool:
 match floor:
  case None{}: False{}
  case Some{old}: same_floor(candidate,old)
def saved(auth:Bool,compatible:Bool,observed:Bool,+candidate:Floor,+floor:Maybe<&2,Floor>) -> Bool:
 Bool.and(incoming(auth,compatible,candidate,floor),Bool.and(observed,exact_floor(candidate,floor)))
def current() -> Floor:
 Floor{Binding{1n,1n,1n},2n,1n}
def bits(a:Bool,b:Bool) -> String:
 Bool.pick(String,a,"true","false") ++ "," ++ Bool.pick(String,b,"true","false")
# Sequence comparisons and exact authenticated hash equality are admitted
# observations here. Lean separately proves the arbitrary-Nat ordering relation.
def publisher_retry(advanced:Bool,same_sequence:Bool,exact_payload:Bool) -> Bool:
 Bool.or(advanced,Bool.and(same_sequence,exact_payload))
law same_sequence_uses_payload_identity:
 for exact:Bool
 {publisher_retry(False{},True{},exact) == exact : Bool}
def same_sequence_uses_payload_identity(exact): {==}
law older_sequence_cannot_retry:
 for exact:Bool
 {publisher_retry(False{},False{},exact) == False{} : Bool}
def older_sequence_cannot_retry(exact): {==}
law higher_sequence_may_change_payload:
 for exact:Bool
 {publisher_retry(True{},False{},exact) == True{} : Bool}
def higher_sequence_may_change_payload(exact): {==}
law no_authentication:
 for compatible: Bool
 for observed: Bool
 for candidate: Floor
 for floor: Maybe<&2,Floor>
 {saved(False{},compatible,observed,candidate,floor) == False{} : Bool}
def no_authentication(compatible,observed,candidate,floor): {==}
def and_false(value:Bool) -> {Bool.and(value,False{}) == False{} : Bool}:
 match value:
  case True{}: {==}
  case False{}: {==}
law no_observation:
 for auth: Bool
 for compatible: Bool
 for candidate: Floor
 for floor: Maybe<&2,Floor>
 {saved(auth,compatible,False{},candidate,floor) == False{} : Bool}
def no_observation(auth,compatible,candidate,floor):
 and_false(incoming(auth,compatible,candidate,floor))
law missing_floor:
 for auth: Bool
 for compatible: Bool
 for observed: Bool
 for candidate: Floor
 {saved(auth,compatible,observed,candidate,None{}) == False{} : Bool}
def missing_floor(auth,compatible,observed,candidate):
 match auth:
  case False{}: {==}
  case True{}:
   match compatible:
    case False{}: {==}
    case True{}:
     match observed:
      case False{}: {==}
      case True{}: {==}
law incoming_can_start:
 {incoming(True{},True{},current(),None{}) == True{} : Bool}
def incoming_can_start(): {==}
law exact_saved:
 {saved(True{},True{},True{},current(),Some{current()}) == True{} : Bool}
def exact_saved(): {==}
law incoming_advances:
 {incoming(True{},True{},current(),Some{Floor{Binding{1n,1n,1n},1n,2n}}) == True{} : Bool}
def incoming_advances(): {==}
law saved_does_not_advance:
 {saved(True{},True{},True{},current(),Some{Floor{Binding{1n,1n,1n},1n,2n}}) == False{} : Bool}
def saved_does_not_advance(): {==}
law newer_floor_refuses:
 {incoming(True{},True{},current(),Some{Floor{Binding{1n,1n,1n},3n,1n}}) == False{} : Bool}
def newer_floor_refuses(): {==}
law changed_payload_refuses:
 {incoming(True{},True{},current(),Some{Floor{Binding{1n,1n,1n},2n,2n}}) == False{} : Bool}
def changed_payload_refuses(): {==}
law other_origin_refuses:
 {incoming(True{},True{},current(),Some{Floor{Binding{1n,2n,1n},2n,1n}}) == False{} : Bool}
def other_origin_refuses(): {==}
