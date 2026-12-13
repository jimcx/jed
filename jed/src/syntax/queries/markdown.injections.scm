; Code in Markdown's block grammar: fenced code by its info string, and front matter. The
; grammar's own html and inline (`markdown_inline`) injections are left out (no html language;
; the inline grammar is not run).

(fenced_code_block
  (info_string
    (language) @injection.language)
  (code_fence_content) @injection.content)

((minus_metadata) @injection.content
  (#set! injection.language "yaml"))

((plus_metadata) @injection.content
  (#set! injection.language "toml"))
