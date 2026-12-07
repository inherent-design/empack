import Lean
import spec.publication.Contract
open Lean Empack.Spec.Publication
private structure Case where
  id : String
  phase : String
  position : String
  complete : Bool
  beforePinned : Bool
  afterPinned : Bool
  stored : Nat
  reserved : Nat
  limit : Nat
  request : Nat
  consume : Nat
  expected : List Bool
  deriving FromJson
private structure Input where
  schema : Nat
  cases : List Case
  deriving FromJson
private def phase (value : String) : Except String Phase :=
  match value with
  | "prepared" => .ok .prepared
  | "entered" => .ok .entered
  | "restoring" => .ok .restoring
  | "settled" => .ok .settled
  | "uncertain" => .ok .uncertain
  | _ => .error "Unknown publication phase."
private def position (value : String) : Except String Empack.Spec.Publication.Position :=
  match value with
  | "original" => .ok .original
  | "target" => .ok .target
  | "other" => .ok .other
  | "missing" => .ok .missing
  | _ => .error "Unknown observed position."
private def evaluate (c : Case) : Except String (List Bool) := do
  let p ← phase c.phase
  let observed ← position c.position
  if c.id.isEmpty || c.expected.length != 6 ||
      [c.stored,c.reserved,c.limit,c.request,c.consume].any (· > 65535) then
    throw "Publication case exceeds admitted bounds."
  let after := needsAfter p observed
  let before := needsBefore p
  let ledger : Ledger := ⟨c.stored,c.reserved,c.limit⟩
  return [after,before,c.complete && !after && !c.afterPinned,
    c.complete && !before && !c.beforePinned,
    (reserve ledger c.request).isSome,(consume ledger c.consume).isSome]
def main (args : List String) : IO UInt32 := do
  let [path] := args | IO.eprintln "Supply publication cases."; return 2
  match Json.parse (← IO.FS.readFile path) >>= fromJson? (α := Input) with
  | .error e => IO.eprintln e; return 2
  | .ok input =>
    unless input.schema == 1 && !input.cases.isEmpty && input.cases.length ≤ 64 &&
        (input.cases.map (·.id)).eraseDups.length == input.cases.length do
      IO.eprintln "Unsupported publication cases."; return 2
    match input.cases.mapM evaluate with
    | .error e => IO.eprintln e; return 2
    | .ok results => IO.println (toJson results).compress; return 0
