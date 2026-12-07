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
type Driver is Data:
 DriverValue{value:Nat}
 DriverError{cause:Nat}
 DriverPanic{cause:Nat}
type Headline is Data:
 HeadlineValue{value:Nat}
 HeadlineError{cause:Nat}
type Terminal is Data:
 Terminal{driver:Driver,faults:List<&2,Nat>,primary:Headline}
def fault_headline(faults:List<&2,Nat>,fallback:Headline) -> Headline:
 match faults:
  case Nil{}: fallback
  case Con{head,tail}: fault_headline(tail,HeadlineError{head})
def headline(driver:Driver,faults:List<&2,Nat>) -> Headline:
 match driver:
  case DriverValue{value}: fault_headline(faults,HeadlineValue{value})
  case DriverError{cause}: HeadlineError{cause}
  case DriverPanic{cause}: fault_headline(faults,HeadlineError{cause})
def terminalize(+driver:Driver,+faults:List<&2,Nat>) -> Terminal:
 Terminal{driver,faults,headline(driver,faults)}
def driver_of(terminal:Terminal) -> Driver:
 match terminal:
  case Terminal{driver,faults,primary}: driver
def faults_of(terminal:Terminal) -> List<&2,Nat>:
 match terminal:
  case Terminal{driver,faults,primary}: faults
def primary_of(terminal:Terminal) -> Headline:
 match terminal:
  case Terminal{driver,faults,primary}: primary
law driver_fact_is_preserved:
 for driver:Driver
 for faults:List<&2,Nat>
 {driver_of(terminalize(driver,faults)) == driver : Driver}
def driver_fact_is_preserved(driver,faults): {==}
law all_worker_faults_are_preserved:
 for driver:Driver
 for faults:List<&2,Nat>
 {faults_of(terminalize(driver,faults)) == faults : List<&2,Nat>}
def all_worker_faults_are_preserved(driver,faults): {==}
law ordinary_driver_failure_has_priority:
 for cause:Nat
 for faults:List<&2,Nat>
 {primary_of(terminalize(DriverError{cause},faults)) == HeadlineError{cause} : Headline}
def ordinary_driver_failure_has_priority(cause,faults): {==}
law clean_driver_value_is_success:
 for value:Nat
 {primary_of(terminalize(DriverValue{value},Nil{})) == HeadlineValue{value} : Headline}
def clean_driver_value_is_success(value): {==}
law worker_failure_does_not_erase_driver_value:
 for value:Nat
 for cause:Nat
 {terminalize(DriverValue{value},Con{cause,Nil{}}) == Terminal{DriverValue{value},Con{cause,Nil{}},HeadlineError{cause}} : Terminal}
def worker_failure_does_not_erase_driver_value(value,cause): {==}
law driver_panic_without_worker_fault:
 for cause:Nat
 {primary_of(terminalize(DriverPanic{cause},Nil{})) == HeadlineError{cause} : Headline}
def driver_panic_without_worker_fault(cause): {==}
def main() -> IO(Unit): IO.write("Operation observation and terminal fact laws\n")
