; jed's additions to tree-sitter-go's highlights.scm, for VS Code Dark+'s colours; the crate's
; query comes first (for the same node a later pattern wins).

; Control flow, `go` / `defer` / `select` and `import` are keyword.control (purple) in Dark+;
; declarations (`func`, `type`, `struct`, `package`, ...) stay plain keywords (blue).
[
  "if"
  "else"
  "for"
  "range"
  "switch"
  "case"
  "default"
  "select"
  "go"
  "defer"
  "return"
  "break"
  "continue"
  "goto"
  "fallthrough"
  "import"
] @keyword.control

; Predeclared types.
((type_identifier) @type.builtin
  (#match? @type.builtin "^(any|bool|byte|comparable|complex64|complex128|error|float32|float64|int|int8|int16|int32|int64|rune|string|uint|uint8|uint16|uint32|uint64|uintptr)$"))

; Type parameters (`[T, U any]`); their uses are type_identifiers, already types.
(type_parameter_declaration name: (identifier) @type)

; A package qualifying a type (`http.Client`), in the `package` clause and import aliases. The
; grammar cannot tell `fmt` in `fmt.Println` from a variable, so selectors stay variables.
(package_identifier) @namespace

; Parameters and method receivers.
(parameter_declaration name: (identifier) @variable.parameter)
(variadic_parameter_declaration name: (identifier) @variable.parameter)

; Labels (`outer:`, `goto outer`, `break outer`).
(label_name) @label

; The crate captures function names before its catch-all `(identifier) @variable` and
; `(field_identifier) @property`, which win here (the later pattern does), so name them again.
(function_declaration name: (identifier) @function)
(method_declaration name: (field_identifier) @function)
(call_expression function: (identifier) @function)
(call_expression function: (selector_expression field: (field_identifier) @function))
(call_expression
  function: (identifier) @function.builtin
  (#match? @function.builtin "^(append|cap|clear|close|complex|copy|delete|imag|len|make|max|min|new|panic|print|println|real|recover)$"))
