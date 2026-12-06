import Base
# Opaque lock tokens compare complete structural records in the authored cases.
# Native decoding, freshness, grant ownership and the observed file plan are witnesses.
type Target is Data:
 Intent{}
 Bindings{}
 Lock{}
 Installed{key:Nat}
 Other{key:Nat}
def has(roots:List<&2,Nat>,+key:Nat) -> Bool:
 match roots:
  case Nil{}: False{}
  case Con{head,tail}: Bool.or(Nat.is_eq(head,key),has(tail,key))
def document(target:Target) -> Bool:
 match target:
  case Intent{}: True{}
  case Bindings{}: True{}
  case Lock{}: True{}
  case _: False{}
def documents_only(changes:List<&2,Target>) -> Bool:
 match changes:
  case Nil{}: True{}
  case Con{head,tail}: Bool.and(document(head),documents_only(tail))
def restore_allowed(root:Bool,retained:Bool,same:Bool,fresh:Bool,grant:Bool,documents:Bool) -> Bool:
 Bool.and(Bool.not(root),Bool.and(retained,Bool.and(same,Bool.and(fresh,Bool.and(grant,documents)))))
def and_false(value:Bool) -> {Bool.and(value,False{}) == False{} : Bool}:
 match value:
  case True{}: {==}
  case False{}: {==}
def removal(required:Bool,unknown:Bool,ack:Bool) -> Nat:
 Bool.pick(Nat,required,1n,Bool.pick(Nat,Bool.and(unknown,Bool.not(ack)),2n,0n))
law existing_root_refuses:
 for retained:Bool
 for same:Bool
 for fresh:Bool
 for grant:Bool
 for documents:Bool
 {restore_allowed(True{},retained,same,fresh,grant,documents) == False{} : Bool}
def existing_root_refuses(retained,same,fresh,grant,documents): {==}
law missing_selection_refuses:
 for root:Bool
 for same:Bool
 for fresh:Bool
 for grant:Bool
 for documents:Bool
 {restore_allowed(root,False{},same,fresh,grant,documents) == False{} : Bool}
def missing_selection_refuses(root,same,fresh,grant,documents): and_false(Bool.not(root))
law stale_refuses:
 for root:Bool
 for retained:Bool
 for same:Bool
 for grant:Bool
 for documents:Bool
 {restore_allowed(root,retained,same,False{},grant,documents) == False{} : Bool}
def stale_refuses(root,retained,same,grant,documents):
 match root:
  case True{}: {==}
  case False{}:
   match retained:
    case False{}: {==}
    case True{}: and_false(same)
law missing_grant_refuses:
 for root:Bool
 for retained:Bool
 for same:Bool
 for fresh:Bool
 for documents:Bool
 {restore_allowed(root,retained,same,fresh,False{},documents) == False{} : Bool}
def missing_grant_refuses(root,retained,same,fresh,documents):
 match root:
  case True{}: {==}
  case False{}:
   match retained:
    case False{}: {==}
    case True{}:
     match same:
      case False{}: {==}
      case True{}: and_false(fresh)
law installed_effect_refuses:
 for root:Bool
 for retained:Bool
 for same:Bool
 for fresh:Bool
 for grant:Bool
 {restore_allowed(root,retained,same,fresh,grant,False{}) == False{} : Bool}
def installed_effect_refuses(root,retained,same,fresh,grant):
 match root:
  case True{}: {==}
  case False{}:
   match retained:
    case False{}: {==}
    case True{}:
     match same:
      case False{}: {==}
      case True{}:
       match fresh:
        case False{}: {==}
        case True{}: and_false(grant)
law known_edge_cannot_be_acknowledged_away:
 for unknown:Bool
 for ack:Bool
 {removal(True{},unknown,ack) == 1n : Nat}
def known_edge_cannot_be_acknowledged_away(unknown,ack): {==}
law acknowledged_unknown_admitted:
 for unknown:Bool
 {removal(False{},unknown,True{}) == 0n : Nat}
def acknowledged_unknown_admitted(unknown):
 match unknown:
  case False{}: {==}
  case True{}: {==}
law unrelated_does_not_block:
 for ack:Bool
 {removal(False{},False{},ack) == 0n : Nat}
def unrelated_does_not_block(ack): {==}
