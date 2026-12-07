import Base
# Mode admission; parser propagation and absence of writes are native obligations.
def allowed(json:Bool,preview:Bool) -> Bool:
 Bool.or(Bool.not(json),preview)
law structured_requires_preview:
 for preview: Bool
 {allowed(True{},preview) == preview : Bool}
def structured_requires_preview(preview): {==}
law text_preserves_application:
 for preview: Bool
 {allowed(False{},preview) == True{} : Bool}
def text_preserves_application(preview): {==}
law preview_allows_both_formats:
 for json: Bool
 {allowed(json,True{}) == True{} : Bool}
def preview_allows_both_formats(json):
 match json:
  case True{}: {==}
  case False{}: {==}
