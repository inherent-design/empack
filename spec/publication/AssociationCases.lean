import Lean
import spec.publication.Contract
open Lean Empack.Spec.Publication.Association
private structure Case where
  id : String
  saved : String
  identity : Nat
  expectedIdentity : Nat
  outside : List Nat
  unknown : Bool
  owned : Bool
  ready : Bool
  expected : List Bool
  deriving FromJson
private structure Input where
  schema : Nat
  cases : List Case
  deriving FromJson
private def evaluate (c : Case) : Except String (List Bool) := do
  if c.id.isEmpty || c.expected.length != 4 || c.outside.length > 128 ||
      (c.outside ++ [c.identity,c.expectedIdentity]).any (· > 65535) then
    throw "Association fixture exceeds admitted bounds."
  let saved ← match c.saved with
    | "absent" => pure Saved.absent
    | "invalid" => pure Saved.invalid
    | "valid" => pure (Saved.complete c.identity)
    | _ => throw "Unsupported association state."
  let before : State := ⟨saved,c.outside,c.unknown⟩
  let after := publishReady before c.expectedIdentity c.owned c.ready
  let known := after.saved == .complete c.expectedIdentity
  return [admitted before c.expectedIdentity c.owned c.ready,
    saved == .absent && known,known,after.saved == saved]
def main (args : List String) : IO UInt32 := do
  let [path] := args | IO.eprintln "Supply association cases."; return 2
  match Json.parse (← IO.FS.readFile path) >>= fromJson? (α := Input) with
  | .error e => IO.eprintln e; return 2
  | .ok input =>
    unless input.schema == 1 && !input.cases.isEmpty && input.cases.length ≤ 64 &&
        (input.cases.map (·.id)).eraseDups.length == input.cases.length do
      IO.eprintln "Unsupported association cases."; return 2
    match input.cases.mapM evaluate with
    | .error e => IO.eprintln e; return 2
    | .ok results => IO.println (toJson results).compress; return 0
