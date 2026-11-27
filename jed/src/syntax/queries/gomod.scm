; go.mod highlights for VS Code Dark+'s colours (tree-sitter-gomod-orchard; its own query colours
; versions as strings and has no module paths, so this one replaces it): directives are keywords,
; module paths and file paths strings, versions numbers.
[
  "module"
  "go"
  "toolchain"
  "require"
  "replace"
  "exclude"
  "retract"
  "godebug"
  "tool"
  "ignore"
] @keyword

"=>" @operator

(comment) @comment

[
  (module_path)
  (file_path)
  (tool)
  (raw_string_literal)
  (interpreted_string_literal)
] @string

(escape_sequence) @escape

[
  (version)
  (go_version)
] @number

(toolchain_name) @string

(godebug_spec key: (godebug_str) @property value: (godebug_str) @string)
