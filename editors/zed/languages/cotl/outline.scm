; The items of a file, for the outline: a function, a declared record, an action, a rule
; by the events that it is for, and a value that is kept.

(function
  "fn" @context
  name: (word) @name) @item

(declaration
  "record" @context
  name: (word) @name) @item

(action
  "action" @context
  name: (word) @name) @item

(rule
  "on" @context
  (trigger
    event: (name) @name)) @item

(keep
  "keep" @context
  name: (word) @name) @item
