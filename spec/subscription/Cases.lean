import Lean
import spec.subscription.Contract
open Lean Empack.Spec.Subscription
private structure Case where
  id : String
  floor : String
  keys : String
  observed : Bool
  compatible : Bool
  incoming : Bool
  saved : Bool
  deriving FromJson
private structure Input where
  schema : Nat
  cases : List Case
  deriving FromJson
def main (args : List String) : IO UInt32 := do
  let [path] := args | IO.eprintln "Supply subscription contract cases."; return 2
  match Json.parse (← IO.FS.readFile path) >>= fromJson? (α := Input) with
  | .error e => IO.eprintln e; return 2
  | .ok input =>
    unless input.schema == 1 && !input.cases.isEmpty && input.cases.length ≤ 32 &&
        (input.cases.map (·.id)).eraseDups.length == input.cases.length do
      IO.eprintln "Unsupported subscription case schema or identities."; return 2
    let candidate : Floor := ⟨⟨1,1,1⟩,2,1⟩
    let mut out := #[]
    for c in input.cases do
      unless ["trusted","none","other"].contains c.keys do
        IO.eprintln "Unsupported key fixture."; return 2
      let floor ← match c.floor with
        | "none" => pure none
        | "exact" => pure (some candidate)
        | "older" => pure (some {candidate with sequence := 1})
        | "higher" => pure (some {candidate with sequence := 3})
        | "other-payload" => pure (some {candidate with payload := 2})
        | "other-origin" => pure (some {candidate with binding := ⟨1,2,1⟩})
        | "other-pack" => pure (some {candidate with binding := ⟨2,1,1⟩})
        | _ => IO.eprintln "Unsupported floor fixture."; return 2
      let auth := c.keys == "trusted"
      out := out.push (toJson [incoming auth c.compatible candidate floor,
        saved auth c.compatible c.observed candidate floor])
    IO.println (Json.arr out).compress
    return 0
