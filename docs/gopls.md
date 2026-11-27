# Configuring gopls

jed starts [gopls](https://go.dev/gopls/) for Go files (`.go`), `go.mod` and `go.work` with no configuration: it runs `gopls` (no arguments; it speaks stdio by default) in the workspace root, one server for all three languages. It gives diagnostics, completion (unimported packages add their `import`), hover, go to definition, references, rename, formatting (gofmt) and code actions (quick fixes, `source.organizeImports`, refactorings); `go.mod` and `go.work` get gopls's diagnostics and hover. While it loads packages the status bar shows "Setting up workspace: Loading packages...". Everything below is optional.

## 1. Installing gopls

gopls needs the `go` command (it type-checks by running `go list`). Install it with Go:

```sh
go install golang.org/x/tools/gopls@latest
```

That puts `gopls` in `$GOBIN`, else `$GOPATH/bin`, else `~/go/bin`, which is often not on `PATH`. When `gopls` isn't on `PATH`, jed looks there itself, in that order (every entry of `$GOPATH` counts), and runs the first it finds; the Tools view log says "Not on PATH: using ...". It doesn't run `go env`, so a `GOBIN` set only with `go env -w` is not seen: put the directory on `PATH` for that.

If it isn't found, jed says "Language server gopls not found"; if it starts and then fails, the message ends with its last stderr line. To use another binary, set it in `.workspace` (used once you trust the workspace) or in `~/.config/jed/settings.toml` (always). `go.mod` and `go.work` are separate languages, so their ids need quotes:

```toml
[lsp.go]
command = "/opt/go/bin/gopls"

[lsp."go.mod"]
command = "/opt/go/bin/gopls"

[lsp."go.work"]
command = "/opt/go/bin/gopls"
```

Servers with the same command, arguments and root are shared, so setting all three the same keeps one server; `[lsp.go]` alone changes only `.go` files.

## 2. Modules, workspaces and single files

The root jed gives gopls is the workspace root; gopls finds each file's module itself from `go.mod` / `go.work` files at or under it (it accepts nested modules, which it asks you to list in a `go.work` to be treated as one workspace). So opening a folder with several modules works best with a `go.work` listing them.

A lone `.go` file with no `go.mod` above it, in a folder opened as the workspace, is an "ad hoc" package: gopls type-checks the folder's files together, so same-folder files and the standard library work, but imports of other packages don't resolve. In a subfolder of the workspace with no module, gopls may say it found no packages (or warn that the file isn't in any module of the workspace); put a `go.mod` (`go mod init example.com/alice/project`) or a `go.work` (`go work init`) there.

`GOPATH` mode (`GO111MODULE=off`, packages under `$GOPATH/src` with no `go.mod`): gopls treats them as ad hoc packages with limited support and jed does not test it; use a module.

## 3. Settings

jed sends gopls no settings: no `initializationOptions`, and `workspace/configuration` requests are answered empty, so gopls's defaults apply (those VS Code uses too). Formatting always runs gofmt and ignores jed's tab size and "insert spaces": Go uses tabs. Organize imports is in the Quick Fix list (Cmd+.) as "Organize Imports"; it behaves like goimports. jed has no format-on-save setting yet, so neither runs on save.
