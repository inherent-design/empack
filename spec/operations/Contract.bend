import Base
type Observation is Data:
 Observation{closed:Bool,latest:Maybe<&2,Nat>,result:Maybe<&2,Nat>}
def report(s:Observation,work:Nat) -> Observation:
 match s:
  case Observation{closed,latest,result}:
   match closed:
    case True{}: Observation{True{},latest,result}
    case False{}: Observation{False{},Some{work},result}
def finish(s:Observation,value:Nat) -> Observation:
 match s:
  case Observation{closed,latest,result}:
   match closed:
    case True{}: Observation{True{},latest,result}
    case False{}: Observation{True{},None{},Some{value}}
def result_of(s:Observation) -> Maybe<&2,Nat>:
 match s:
  case Observation{closed,latest,result}: result
law closed_callback_is_ignored:
 for latest:Maybe<&2,Nat>
 for result:Maybe<&2,Nat>
 for work:Nat
 {report(Observation{True{},latest,result},work) == Observation{True{},latest,result} : Observation}
def closed_callback_is_ignored(latest,result,work): {==}
law live_work_coalesces:
 for latest:Maybe<&2,Nat>
 for result:Maybe<&2,Nat>
 for first:Nat
 for last:Nat
 {report(report(Observation{False{},latest,result},first),last) == Observation{False{},Some{last},result} : Observation}
def live_work_coalesces(latest,result,first,last): {==}
law finish_clears_provisional_work:
 for latest:Maybe<&2,Nat>
 for prior:Maybe<&2,Nat>
 for result:Nat
 {finish(Observation{False{},latest,prior},result) == Observation{True{},None{},Some{result}} : Observation}
def finish_clears_provisional_work(latest,prior,result): {==}
law terminal_result_is_not_replaced:
 for latest:Maybe<&2,Nat>
 for prior:Maybe<&2,Nat>
 for result:Nat
 {finish(Observation{True{},latest,prior},result) == Observation{True{},latest,prior} : Observation}
def terminal_result_is_not_replaced(latest,prior,result): {==}
law late_work_keeps_completed_result:
 for latest:Maybe<&2,Nat>
 for prior:Maybe<&2,Nat>
 for result:Nat
 for work:Nat
 {result_of(report(finish(Observation{False{},latest,prior},result),work)) == Some{result} : Maybe<&2,Nat>}
def late_work_keeps_completed_result(latest,prior,result,work): {==}
def main() -> IO(Unit): IO.write("Operation observation laws\n")
