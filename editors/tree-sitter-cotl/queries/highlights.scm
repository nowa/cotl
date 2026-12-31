; The highlighting of cotl, in the names of captures that Neovim documents under
; `:help treesitter-highlight-groups`. Where two patterns take the same node, the
; later one holds.

(comment) @comment @spell

; Names. A name is a variable until a pattern below says what else it is.

(name) @variable

(let name: (word) @variable)
(keep name: (word) @variable)
(set name: (word) @variable)
(for name: (word) @variable)
(each name: (word) @variable)
(built_list name: (word) @variable)
(built_record name: (word) @variable)
(search name: (word) @variable)
(as name: (word) @variable)

(use name: (word) @module)
(place place: (word) @module)

(function name: (word) @function)
(action name: (word) @function)
(declaration name: (word) @type.definition)
(call action: (name) @function.call)
(function_call function: (name) @function.call)

(parameter name: (word) @variable.parameter)
(function_given name: (word) @variable.parameter)
(argument name: (word) @variable.parameter)

(field key: (word) @property)
(field_access field: (word) @property)
(member name: (word) @property)

(trigger event: (name) @label)
(lines events: (name) @label)

(type
  [
    "text"
    "int"
    "num"
    "duration"
    "time"
    "bytes"
    "bool"
    "list"
    "words"
    "any"
    "record"
  ] @type.builtin)
(type (name (word) @type .))
(declaration one_of: (name (word) @type .))
(part case: (name (word) @type .))
(value_part case: (name (word) @type .))

; Values that are written.

(text) @string
(text_with_values) @string
(bytes) @string
(value_in_text
  "{" @punctuation.special
  "}" @punctuation.special)
(escape) @string.escape
(pattern) @string.regexp
(number) @number
(duration) @number
(true) @boolean
(false) @boolean
(none) @constant.builtin

; The words of the language.

[
  "place"
  "pack"
  "lines"
  "let"
  "keep"
  "set"
  "on"
  "held"
  "every"
  "mode"
  "single"
  "restart"
  "queue"
  "parallel"
  "when"
  "example"
  "given"
  "gives"
  "fails"
  "keeps"
  "wait"
  "until"
  "up"
  "to"
  "defer"
  "pass"
  "retry"
  "as"
  "concurrent"
] @keyword

[
  "fn"
  "action"
] @keyword.function

(declaration "record" @keyword.type)

"use" @keyword.import
(use "as" @keyword.import)
(only "only" @keyword.import)

[
  "if"
  "then"
  "else"
  "match"
] @keyword.conditional

[
  "for"
  "while"
  "each"
  "in"
  "where"
  "take"
  (break)
  (continue)
] @keyword.repeat

[
  "return"
  (stop)
] @keyword.return

"fail" @keyword.exception

[
  "and"
  "or"
  "not"
  "starts"
  "ends"
  "matches"
  "all"
  "count"
  "first"
] @keyword.operator

(search what: "any" @keyword.operator)
(test compare: "in" @keyword.operator)

; Marks.

[
  "=="
  "!="
  "<"
  "<="
  ">"
  ">="
  "??"
  "+"
  "-"
  "*"
  "/"
  "%"
  "="
  "+="
  "=>"
  "|"
] @operator

[
  "("
  ")"
  "["
  "]"
  "{"
  "}"
] @punctuation.bracket

[
  ","
  ":"
  ";"
  "."
] @punctuation.delimiter
