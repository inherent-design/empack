import Lean
import spec.dependencies.Contract
open Lean Empack.Spec.Dependencies
private structure Case where
  id : String
  roots : List Nat
  key : Nat
  retained : Bool
  original : String
  proposed : String
  fresh : Bool
  grant : Bool
  changes : List String
  required : List Nat
  unknown : List Nat
  ack : Bool
  expected : List Bool
  deriving FromJson
private structure Input where
  schema : Nat
  cases : List Case
  deriving FromJson
private def evaluate (c : Case) : Except String (List Bool) := do
  if c.id.isEmpty || c.expected.length != 5 || c.original.length > 1024 || c.proposed.length > 1024 ||
      (c.roots ++ c.required ++ c.unknown ++ [c.key]).any (· > 65535) ||
      [c.roots.length,c.required.length,c.unknown.length,c.changes.length].any (· > 128) then
    throw "Dependency case exceeds admitted bounds."
  let changes ← c.changes.mapM fun name => match name with
    | "intent" => pure Target.intent
    | "bindings" => pure Target.bindings
    | "lock" => pure Target.lock
    | "installed" => pure (Target.installed c.key)
    | "other" => pure (Target.other c.key)
    | _ => throw "Unsupported native target."
  let state : State := ⟨c.roots,c.original⟩
  let proposed : State := ⟨c.roots,c.proposed⟩
  let allowed := restoreAllowed state proposed c.key c.retained c.fresh c.grant changes
  let after := applyRestore state proposed c.key c.retained c.fresh c.grant changes
  let refusal := removal c.required c.unknown c.ack
  return [allowed,after.roots.contains c.key,
    refusal == .none,refusal == .required,refusal == .incomplete]
def main (args : List String) : IO UInt32 := do
  let [path] := args | IO.eprintln "Supply dependency cases."; return 2
  match Json.parse (← IO.FS.readFile path) >>= fromJson? (α := Input) with
  | .error e => IO.eprintln e; return 2
  | .ok input =>
    unless input.schema == 1 && !input.cases.isEmpty && input.cases.length ≤ 64 &&
        (input.cases.map (·.id)).eraseDups.length == input.cases.length do
      IO.eprintln "Unsupported dependency cases."; return 2
    match input.cases.mapM evaluate with
    | .error e => IO.eprintln e; return 2
    | .ok results => IO.println (toJson results).compress; return 0
