import Lean
import spec.publication.Contract
open Lean Empack.Spec.Publication
private structure Case where
  id : String
  active : Bool
  actual : Nat
  limit : Nat
  peak : Nat
  claimEpoch : Nat
  requestEpoch : Nat
  workers : Nat
  request : Nat
  write : Nat
  expected : List Bool
  deriving FromJson
private structure Input where
  schema : Nat
  cases : List Case
  deriving FromJson
private def evaluate (c : Case) : Except String (List Bool) := do
  if c.id.isEmpty || c.expected.length != 4 ||
      [c.actual,c.limit,c.peak,c.claimEpoch,c.requestEpoch,c.workers,c.request,c.write].any (· > 65535) then
    throw "Storage budget case exceeds admitted bounds."
  let claim := if c.active then some (⟨c.claimEpoch,c.peak,c.workers⟩ : Budget.Claim) else none
  let state : Budget.State := ⟨c.actual,c.limit,c.claimEpoch + 1,claim⟩
  return [(Budget.admit state c.request).isSome,
    (Budget.release state c.requestEpoch).isSome,
    (Budget.materialize state c.write).isSome, decide (Budget.booked state ≤ c.limit)]
def main (args : List String) : IO UInt32 := do
  let [path] := args | IO.eprintln "Supply storage budget cases."; return 2
  match Json.parse (← IO.FS.readFile path) >>= fromJson? (α := Input) with
  | .error e => IO.eprintln e; return 2
  | .ok input =>
    unless input.schema == 1 && !input.cases.isEmpty && input.cases.length ≤ 64 &&
        (input.cases.map (·.id)).eraseDups.length == input.cases.length do
      IO.eprintln "Unsupported storage budget cases."; return 2
    match input.cases.mapM evaluate with
    | .error e => IO.eprintln e; return 2
    | .ok results => IO.println (toJson results).compress; return 0
