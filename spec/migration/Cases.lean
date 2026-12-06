import Lean
import spec.migration.Contract
open Lean Empack.Spec.Migration
private structure Case where
  id : String
  json : Bool
  preview : Bool
  allowed : Bool
  deriving FromJson
private structure Input where
  schema : Nat
  cases : List Case
  deriving FromJson
def main (args : List String) : IO UInt32 := do
  let [path] := args | IO.eprintln "Supply migration mode cases."; return 2
  match Json.parse (← IO.FS.readFile path) >>= fromJson? (α := Input) with
  | .error e => IO.eprintln e; return 2
  | .ok input =>
    unless input.schema == 1 && input.cases.length == 4 &&
        (input.cases.map (·.id)).eraseDups.length == 4 do
      IO.eprintln "Unsupported migration cases."; return 2
    IO.println (toJson (input.cases.map fun c => allowed c.json c.preview)).compress
    return 0
