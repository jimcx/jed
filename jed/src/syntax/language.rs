//! Language detection: `.workspace` associations, then file name / extension, then the shebang.

use std::collections::BTreeMap;
use std::path::Path;

use globset::{Glob, GlobMatcher};

use super::Scope;
use super::plugin::PluginId;

/// A buffer's language mode. `id()` is the LSP `languageId` (VS Code's ids).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Language {
    #[default]
    PlainText,
    C,
    Cpp,
    /// Objective-C (`.m`): tree-sitter-objc.
    ObjC,
    /// Objective-C++ (`.mm`): tree-sitter-objc too (no grammar of its own).
    ObjCpp,
    /// Swift (`.swift`): tree-sitter-swift.
    Swift,
    /// Go (`.go`): tree-sitter-go.
    Go,
    /// Go module file (`go.mod`): tree-sitter-gomod-orchard.
    GoMod,
    /// Go workspace file (`go.work`): the same grammar (it has no `use`: those lines are ERROR nodes, painted by `highlight::gowork_use_lines`).
    GoWork,
    /// JavaScript (`.js`, `.mjs`, `.cjs`, `.es6`): tree-sitter-javascript.
    JavaScript,
    /// JavaScript JSX (`.jsx`): tree-sitter-javascript, which parses JSX.
    JavaScriptReact,
    /// TypeScript (`.ts`, `.mts`, `.cts`, `.d.ts`): tree-sitter-typescript.
    TypeScript,
    /// TypeScript JSX (`.tsx`): tree-sitter-typescript's TSX grammar.
    TypeScriptReact,
    Python,
    Rust,
    Markdown,
    Yaml,
    Json,
    /// JSON with comments (`tsconfig.json`, `.vscode/*.json`, …): JSON's grammar (which accepts
    /// comments) with a `//` line comment.
    Jsonc,
    Xml,
    Toml,
    /// `.conf` / `.config` / `.ini` / `.cfg` (VS Code's `ini`): tree-sitter-ini plus a line pass.
    Ini,
    /// Bash and other POSIX-like shells (VS Code's `shellscript`).
    ShellScript,
    CMake,
    Makefile,
    Dockerfile,
    /// `COMMIT_EDITMSG`, `MERGE_MSG`, … (VS Code's `git-commit`): tree-sitter-gitcommit.
    GitCommit,
    /// `git-rebase-todo`: `#` comments, no grammar (tree-sitter-git-rebase isn't on crates.io).
    GitRebase,
    /// A syntax plugin's language (`plugin.rs`): its names and rules are in the registry.
    Plugin(PluginId),
}

impl Language {
    /// The languages compiled in (plugins are in the registry: `all()`).
    pub const BUILT_IN: [Language; 28] = [
        Language::PlainText,
        Language::C,
        Language::Cpp,
        Language::ObjC,
        Language::ObjCpp,
        Language::Swift,
        Language::Go,
        Language::GoMod,
        Language::GoWork,
        Language::JavaScript,
        Language::JavaScriptReact,
        Language::TypeScript,
        Language::TypeScriptReact,
        Language::Python,
        Language::Rust,
        Language::Markdown,
        Language::Yaml,
        Language::Json,
        Language::Jsonc,
        Language::Xml,
        Language::Toml,
        Language::Ini,
        Language::ShellScript,
        Language::CMake,
        Language::Makefile,
        Language::Dockerfile,
        Language::GitCommit,
        Language::GitRebase,
    ];

    /// The built-in languages, then the registered plugins'.
    pub fn all() -> Vec<Language> {
        let mut all = Self::BUILT_IN.to_vec();
        all.extend(PluginId::all().into_iter().map(Language::Plugin));
        all
    }

    /// `scope_of` for a node of this language: a plugin's `comment_kinds` / `string_kinds` /
    /// `code_kinds` first, then the name rule.
    pub fn scope_of(self, kind: &str) -> Option<Scope> {
        if let Language::Plugin(p) = self
            && let Some(scope) = p.scope_of(kind)
        {
            return Some(scope);
        }
        super::scope_of(kind)
    }

    /// VS Code's language id (also LSP's `languageId`, and the value `.workspace` associations name).
    pub fn id(self) -> &'static str {
        match self {
            Language::PlainText => "plaintext",
            Language::C => "c",
            Language::Cpp => "cpp",
            Language::ObjC => "objective-c",
            Language::ObjCpp => "objective-cpp",
            Language::Swift => "swift",
            Language::Go => "go",
            Language::GoMod => "go.mod",
            Language::GoWork => "go.work",
            Language::JavaScript => "javascript",
            Language::JavaScriptReact => "javascriptreact",
            Language::TypeScript => "typescript",
            Language::TypeScriptReact => "typescriptreact",
            Language::Python => "python",
            Language::Rust => "rust",
            Language::Markdown => "markdown",
            Language::Yaml => "yaml",
            Language::Json => "json",
            Language::Jsonc => "jsonc",
            Language::Xml => "xml",
            Language::Toml => "toml",
            Language::Ini => "ini",
            Language::ShellScript => "shellscript",
            Language::CMake => "cmake",
            Language::Makefile => "makefile",
            Language::Dockerfile => "dockerfile",
            Language::GitCommit => "git-commit",
            Language::GitRebase => "git-rebase",
            Language::Plugin(p) => p.get().id,
        }
    }

    /// The status bar's language mode (VS Code's names).
    pub fn name(self) -> &'static str {
        match self {
            Language::PlainText => "Plain Text",
            Language::C => "C",
            Language::Cpp => "C++",
            Language::ObjC => "Objective-C",
            Language::ObjCpp => "Objective-C++",
            Language::Swift => "Swift",
            Language::Go => "Go",
            Language::GoMod => "Go Module File",
            Language::GoWork => "Go Work File",
            Language::JavaScript => "JavaScript",
            Language::JavaScriptReact => "JavaScript JSX",
            Language::TypeScript => "TypeScript",
            Language::TypeScriptReact => "TypeScript JSX",
            Language::Python => "Python",
            Language::Rust => "Rust",
            Language::Markdown => "Markdown",
            Language::Yaml => "YAML",
            Language::Json => "JSON",
            Language::Jsonc => "JSON with Comments",
            Language::Xml => "XML",
            Language::Toml => "TOML",
            Language::Ini => "INI",
            Language::ShellScript => "Shell Script",
            Language::CMake => "CMake",
            Language::Makefile => "Makefile",
            Language::Dockerfile => "Dockerfile",
            Language::GitCommit => "Git Commit Message",
            Language::GitRebase => "Git Rebase Message",
            Language::Plugin(p) => p.get().name,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::BUILT_IN
            .into_iter()
            .find(|l| l.id() == id)
            .or_else(|| PluginId::find(id).map(Language::Plugin))
    }

    /// The injection queries (`injections.scm`: `@injection.content`, `@injection.language`,
    /// `#set! injection.language`), if the built-in language has any. A plugin's is read by
    /// `plugin::load` (not yet).
    pub fn injection_queries(self) -> &'static [&'static str] {
        const MARKDOWN: &str = include_str!("queries/markdown.injections.scm");
        match self {
            Language::Markdown => &[MARKDOWN],
            _ => &[],
        }
    }

    /// The language an injection names (a Markdown fence's info string, `#set! injection.language`),
    /// case-insensitively: an id, a name, an alias (`c++`, `rs`, `sh`, `yml`, …), then a file
    /// extension (`hpp`). Plugins are found by id, name and their manifest's `aliases` (before the built-in aliases).
    pub fn from_injection_name(name: &str) -> Option<Self> {
        let lower = name.trim().to_lowercase();
        if lower.is_empty() {
            return None;
        }
        let all = Self::all();
        if let Some(l) = all.iter().find(|l| l.id().eq_ignore_ascii_case(&lower)) {
            return Some(*l);
        }
        if let Some(l) = all.iter().find(|l| l.name().eq_ignore_ascii_case(&lower)) {
            return Some(*l);
        }
        if let Some(l) = all
            .iter()
            .find(|l| matches!(l, Language::Plugin(p) if p.get().aliases.contains(&lower)))
        {
            return Some(*l);
        }
        if let Some((_, l)) = INJECTION_ALIASES.iter().find(|(a, _)| *a == lower) {
            return Some(*l);
        }
        Self::from_injection_extension(&lower)
    }

    /// The language a file extension names (`hpp`), for `from_injection_name`.
    fn from_injection_extension(lower: &str) -> Option<Self> {
        if lower.contains(['/', '\\', ' ']) {
            return None;
        }
        by_name(Path::new(&format!("x.{lower}")))
    }

    /// The tree-sitter grammar, if the language has one (a plugin's is installed by `plugin::load`: none until then).
    pub fn grammar(self) -> Option<tree_sitter::Language> {
        Some(match self {
            Language::PlainText => return None,
            Language::Plugin(p) => return p.get().grammar.get().cloned(),
            Language::C => tree_sitter_c::LANGUAGE.into(),
            Language::Cpp => tree_sitter_cpp::LANGUAGE.into(),
            Language::ObjC | Language::ObjCpp => tree_sitter_objc::LANGUAGE.into(),
            Language::Swift => tree_sitter_swift::LANGUAGE.into(),
            Language::Go => tree_sitter_go::LANGUAGE.into(),
            Language::GoMod | Language::GoWork => tree_sitter_gomod_orchard::LANGUAGE.into(),
            Language::JavaScript | Language::JavaScriptReact => tree_sitter_javascript::LANGUAGE.into(),
            Language::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Language::TypeScriptReact => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Language::Python => tree_sitter_python::LANGUAGE.into(),
            Language::Rust => tree_sitter_rust::LANGUAGE.into(),
            // The block grammar only: inline text (emphasis, links, code spans) is one leaf.
            Language::Markdown => tree_sitter_md::LANGUAGE.into(),
            Language::Yaml => tree_sitter_yaml::LANGUAGE.into(),
            Language::Json | Language::Jsonc => tree_sitter_json::LANGUAGE.into(),
            Language::Xml => tree_sitter_xml::LANGUAGE_XML.into(),
            Language::Toml => tree_sitter_toml_ng::LANGUAGE.into(),
            Language::Ini => tree_sitter_ini::LANGUAGE.into(),
            Language::ShellScript => tree_sitter_bash::LANGUAGE.into(),
            Language::CMake => tree_sitter_cmake::LANGUAGE.into(),
            Language::Makefile => tree_sitter_make::LANGUAGE.into(),
            Language::Dockerfile => tree_sitter_containerfile::LANGUAGE.into(),
            // git-rebase has no grammar of its own: gitcommit's parses the `#` comments and
            // `highlight::git_rebase_lines` paints the todo lines.
            Language::GitCommit | Language::GitRebase => tree_sitter_gitcommit::LANGUAGE.into(),
        })
    }

    /// The highlight queries, in order (for the same node a later pattern wins): the grammar's
    /// `highlights.scm` (C++'s extends C's: C's first), then jed's additions (`queries/*.scm`:
    /// control keywords, built-in types, parameters, … for Dark+'s colours). Rust starts with
    /// `(identifier) @variable` (its grammar colours no plain identifiers, Dark+ does). CMake's
    /// and TOML's grammar queries are replaced by jed's own (CMake's relies on Neovim's
    /// `#lua-match?`; TOML's captures each whole `pair`).
    pub fn highlight_queries(self) -> &'static [&'static str] {
        const C: &str = include_str!("queries/c.scm");
        const CPP: &str = include_str!("queries/cpp.scm");
        const OBJC: &str = include_str!("queries/objc.scm");
        const SWIFT: &str = include_str!("queries/swift.scm");
        const GO: &str = include_str!("queries/go.scm");
        const GOMOD: &str = include_str!("queries/gomod.scm");
        const JAVASCRIPT: &str = include_str!("queries/javascript.scm");
        const JAVASCRIPT_ONLY: &str = include_str!("queries/javascript-only.scm");
        const JSX: &str = include_str!("queries/jsx.scm");
        const TYPESCRIPT: &str = include_str!("queries/typescript.scm");
        const PYTHON: &str = include_str!("queries/python.scm");
        const RUST_FIRST: &str = "(identifier) @variable\n";
        const RUST: &str = include_str!("queries/rust.scm");
        const MARKDOWN: &str = include_str!("queries/markdown.scm");
        const YAML: &str = include_str!("queries/yaml.scm");
        const JSON: &str = include_str!("queries/json.scm");
        const XML: &str = include_str!("queries/xml.scm");
        const TOML: &str = include_str!("queries/toml.scm");
        const INI: &str = include_str!("queries/ini.scm");
        const SHELL: &str = include_str!("queries/shell.scm");
        const CMAKE: &str = include_str!("queries/cmake.scm");
        const MAKE: &str = include_str!("queries/make.scm");
        const DOCKER: &str = include_str!("queries/dockerfile.scm");
        const GIT_REBASE: &str = include_str!("queries/git-rebase.scm");
        const GIT_COMMIT: &str = include_str!("queries/git-commit.scm");
        match self {
            Language::PlainText | Language::Plugin(_) => &[],
            Language::GitRebase => &[GIT_REBASE],
            Language::C => &[tree_sitter_c::HIGHLIGHT_QUERY, C],
            Language::Cpp => &[tree_sitter_c::HIGHLIGHT_QUERY, tree_sitter_cpp::HIGHLIGHT_QUERY, C, CPP],
            Language::ObjC | Language::ObjCpp => &[
                tree_sitter_c::HIGHLIGHT_QUERY,
                tree_sitter_objc::HIGHLIGHTS_QUERY,
                C,
                OBJC,
            ],
            Language::Swift => &[tree_sitter_swift::HIGHLIGHTS_QUERY, SWIFT],
            Language::Go => &[tree_sitter_go::HIGHLIGHTS_QUERY, GO],
            Language::GoMod => &[GOMOD],
            Language::GoWork => &[GOMOD],
            Language::JavaScript => &[tree_sitter_javascript::HIGHLIGHT_QUERY, JAVASCRIPT, JAVASCRIPT_ONLY],
            Language::JavaScriptReact => &[
                tree_sitter_javascript::HIGHLIGHT_QUERY,
                tree_sitter_javascript::JSX_HIGHLIGHT_QUERY,
                JAVASCRIPT,
                JAVASCRIPT_ONLY,
                JSX,
            ],
            Language::TypeScript => &[
                tree_sitter_javascript::HIGHLIGHT_QUERY,
                tree_sitter_typescript::HIGHLIGHTS_QUERY,
                JAVASCRIPT,
                TYPESCRIPT,
            ],
            Language::TypeScriptReact => &[
                tree_sitter_javascript::HIGHLIGHT_QUERY,
                tree_sitter_javascript::JSX_HIGHLIGHT_QUERY,
                tree_sitter_typescript::HIGHLIGHTS_QUERY,
                JAVASCRIPT,
                TYPESCRIPT,
                JSX,
            ],
            Language::Python => &[tree_sitter_python::HIGHLIGHTS_QUERY, PYTHON],
            Language::Rust => &[RUST_FIRST, tree_sitter_rust::HIGHLIGHTS_QUERY, RUST],
            Language::Markdown => &[tree_sitter_md::HIGHLIGHT_QUERY_BLOCK, MARKDOWN],
            Language::Yaml => &[tree_sitter_yaml::HIGHLIGHTS_QUERY, YAML],
            Language::Json | Language::Jsonc => &[tree_sitter_json::HIGHLIGHTS_QUERY, JSON],
            Language::Xml => &[tree_sitter_xml::XML_HIGHLIGHT_QUERY, XML],
            Language::Toml => &[TOML],
            Language::Ini => &[INI],
            Language::ShellScript => &[tree_sitter_bash::HIGHLIGHT_QUERY, SHELL],
            Language::CMake => &[CMAKE],
            Language::Makefile => &[tree_sitter_make::HIGHLIGHTS_QUERY, MAKE],
            Language::Dockerfile => &[tree_sitter_containerfile::HIGHLIGHTS_QUERY, DOCKER],
            Language::GitCommit => &[tree_sitter_gitcommit::HIGHLIGHTS_QUERY, GIT_COMMIT],
        }
    }
}

/// `.workspace` `[files] associations`: glob → language id. A glob with a `/` matches the path
/// relative to the workspace root, else the file name (as VS Code's `files.associations`).
#[derive(Debug, Default)]
pub struct Associations {
    rules: Vec<(GlobMatcher, bool, Language)>,
}

impl Associations {
    /// Compiles the map; returns the entries it couldn't use (bad glob, unknown language id).
    pub fn new(map: &BTreeMap<String, String>) -> (Self, Vec<String>) {
        let mut rules = Vec::new();
        let mut errors = Vec::new();
        for (pattern, id) in map {
            let Some(lang) = Language::from_id(id) else {
                errors.push(format!("unknown language \"{id}\" for \"{pattern}\""));
                continue;
            };
            match Glob::new(pattern.trim_start_matches('/')) {
                Ok(g) => rules.push((g.compile_matcher(), pattern.contains('/'), lang)),
                Err(e) => errors.push(format!("bad pattern \"{pattern}\": {e}")),
            }
        }
        (Self { rules }, errors)
    }

    fn lookup(&self, path: &Path, root: &Path) -> Option<Language> {
        let name = path.file_name()?;
        let rel = path.strip_prefix(root).unwrap_or(path);
        self.rules
            .iter()
            .find(|(glob, whole, _)| {
                if *whole {
                    glob.is_match(rel)
                } else {
                    glob.is_match(name)
                }
            })
            .map(|r| r.2)
    }
}

/// The language of the file at `path` (absolute) whose text starts with `first_line`.
pub fn detect(path: &Path, root: &Path, first_line: &str, associations: &Associations) -> Language {
    detect_path(path, root, associations).unwrap_or_else(|| detect_shebang(first_line))
}

/// `detect`'s first steps (associations, then the name), without the text: `None` when the
/// shebang decides (a diff tab of a file not open reads its text off the UI thread).
pub fn detect_path(path: &Path, root: &Path, associations: &Associations) -> Option<Language> {
    associations.lookup(path, root).or_else(|| by_name(path))
}

/// `detect`'s last step: the language a text's first line names (a shebang), else plain text.
pub fn detect_shebang(first_line: &str) -> Language {
    by_shebang(first_line).unwrap_or_default()
}

/// File names and extensions, as VS Code's defaults (`.h` is C++, as there: the C++ grammar
/// parses C headers, the C grammar not C++ ones). SCons files are Python; jed's `.workspace` is
/// TOML. Exact names first (`Makefile`, `CMakeLists.txt`, `Cargo.lock`, `.bashrc`, …), then name
/// patterns (`Dockerfile.*`, `tsconfig.*.json`, `.vscode/*.json`), then the extension (a
/// dotfile's name isn't one: `.c` is plain text), multi-dot ones (`.js.map`) included.
fn by_name(path: &Path) -> Option<Language> {
    let name = path.file_name()?.to_str()?;
    if let Some(l) = built_in_named(path, name) {
        return Some(l);
    }
    let lower = name.to_ascii_lowercase();
    // Plugins: their file names, then their extensions (a plugin claiming `h` wins over C++).
    let plugins = PluginId::all();
    let claims = |ext: &String| lower.len() > ext.len() + 1 && lower.ends_with(&format!(".{ext}"));
    plugins
        .iter()
        .find(|p| p.get().filenames.iter().any(|f| f == name))
        .or_else(|| plugins.iter().find(|p| p.get().extensions.iter().any(claims)))
        .map(|&p| Language::Plugin(p))
        .or_else(|| built_in_extension(path, &lower))
}

/// The built-in exact names and name patterns of `by_name`.
fn built_in_named(path: &Path, name: &str) -> Option<Language> {
    use Language::*;
    let exact = match name {
        "SConstruct" | "SConscript" | "Sconstruct" | "sconstruct" => Some(Python),
        "Makefile" | "makefile" | "GNUmakefile" | "OCamlMakefile" => Some(Makefile),
        "CMakeLists.txt" => Some(CMake),
        "go.mod" => Some(GoMod),
        "go.work" => Some(GoWork),
        "Dockerfile" | "Containerfile" => Some(Dockerfile),
        "COMMIT_EDITMSG" | "MERGE_MSG" | "SQUASH_MSG" | "TAG_EDITMSG" | "EDIT_DESCRIPTION" | "NOTES_EDITMSG" => {
            Some(GitCommit)
        }
        "git-rebase-todo" => Some(GitRebase),
        "Cargo.lock" | "Pipfile" | "poetry.lock" | "uv.lock" | ".workspace" => Some(Toml),
        "composer.lock" | ".watchmanconfig" => Some(Json),
        "tsconfig.json" | "jsconfig.json" | "babel.config.json" | ".babelrc" | ".babelrc.json" | ".eslintrc"
        | ".eslintrc.json" | ".jshintrc" | ".jsfmtrc" | ".swcrc" | ".hintrc" | ".ember-cli" | "typedoc.json"
        | ".devcontainer.json" | "devcontainer.json" => Some(Jsonc),
        ".editorconfig" | ".gitconfig" | ".gitmodules" | ".npmrc" | ".pylintrc" | ".flake8" => Some(Ini),
        ".clang-format" | "_clang-format" | ".clang-tidy" | ".clangd" => Some(Yaml),
        ".bashrc"
        | ".bash_aliases"
        | ".bash_profile"
        | ".bash_login"
        | ".bash_logout"
        | ".profile"
        | ".xprofile"
        | ".xsession"
        | ".xsessionrc"
        | ".Xsession"
        | ".zshrc"
        | ".zprofile"
        | ".zlogin"
        | ".zlogout"
        | ".zshenv"
        | ".cshrc"
        | ".tcshrc"
        | ".kshrc"
        | ".yashrc"
        | ".yash_profile"
        | ".envrc"
        | ".hushlogin"
        | "zshrc"
        | "zshenv"
        | "zlogin"
        | "zprofile"
        | "zlogout"
        | "bashrc_Apple_Terminal"
        | "zshrc_Apple_Terminal"
        | "APKBUILD"
        | "PKGBUILD" => Some(ShellScript),
        _ => None,
    };
    if exact.is_some() {
        return exact;
    }
    if name.starts_with("Dockerfile.") || name.starts_with("Containerfile.") {
        return Some(Dockerfile);
    }
    let lower = name.to_ascii_lowercase();
    let config_json = ["tsconfig.", "jsconfig."].iter().any(|p| lower.starts_with(p)) && lower.ends_with(".json");
    let in_vscode = path.parent().and_then(Path::file_name).is_some_and(|d| d == ".vscode");
    if config_json || (in_vscode && lower.ends_with(".json")) {
        return Some(Jsonc);
    }
    None
}

/// The built-in multi-dot suffixes and extensions of `by_name` (`lower` is the lowercased name).
fn built_in_extension(path: &Path, lower: &str) -> Option<Language> {
    use Language::*;
    // Multi-dot extensions VS Code lists (`.js.map`, `.csproj.user`).
    const SUFFIXES: &[(&str, Language)] = &[
        (".js.map", Json),
        (".css.map", Json),
        (".ts.map", Json),
        (".csproj.user", Xml),
        (".vbproj.user", Xml),
        (".pubxml.user", Xml),
        (".vcxproj.filters", Xml),
    ];
    if let Some(&(_, l)) = SUFFIXES
        .iter()
        .find(|(s, _)| lower.len() > s.len() && lower.ends_with(s))
    {
        return Some(l);
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "c" | "i" => C,
        "h" | "cc" | "cpp" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "h++" | "ii" | "ipp" | "inl" | "tpp" | "txx"
        | "ixx" | "cppm" | "ino" => Cpp,
        "m" => ObjC,
        "mm" => ObjCpp,
        "swift" => Swift,
        "go" => Go,
        "js" | "mjs" | "cjs" | "es6" => JavaScript,
        "jsx" => JavaScriptReact,
        "ts" | "mts" | "cts" => TypeScript,
        "tsx" => TypeScriptReact,
        "py" | "pyi" | "pyw" | "ipy" | "gyp" | "gypi" | "scons" => Python,
        "rs" => Rust,
        "md" | "mkd" | "mdwn" | "mdown" | "markdown" | "markdn" | "mdtxt" | "mdtext" | "workbook" => Markdown,
        "yaml" | "yml" | "eyaml" | "eyml" | "cff" | "yaml-tmlanguage" | "yaml-tmpreferences" | "yaml-tmtheme"
        | "winget" => Yaml,
        "json" | "bowerrc" | "jscsrc" | "webmanifest" | "har" | "jslintrc" | "jsonld" | "geojson" | "ipynb"
        | "vuerc" => Json,
        "jsonc" | "code-workspace" | "code-snippets" | "code-profile" => Jsonc,
        "xml" | "xsd" | "ascx" | "atom" | "axml" | "axaml" | "bpmn" | "cpt" | "csl" | "csproj" | "dita" | "ditamap"
        | "dtd" | "ent" | "dtml" | "fsproj" | "fxml" | "iml" | "isml" | "jmx" | "launch" | "menu" | "mxml"
        | "nuspec" | "opml" | "owl" | "proj" | "props" | "pt" | "publishsettings" | "pubxml" | "rbxlx" | "rbxmx"
        | "rdf" | "rng" | "rss" | "shproj" | "slnx" | "storyboard" | "svg" | "targets" | "tld" | "tmx" | "vbproj"
        | "vcxproj" | "wsdl" | "wxi" | "wxl" | "wxs" | "xaml" | "xbl" | "xib" | "xlf" | "xliff" | "xpdl" | "xul"
        | "xoml" => Xml,
        "toml" => Toml,
        "conf" | "config" | "ini" | "cfg" | "properties" => Ini,
        "sh" | "bash" | "zsh" | "ksh" | "csh" | "ebuild" | "eclass" | "zsh-theme" => ShellScript,
        "cmake" => CMake,
        "mk" | "mak" => Makefile,
        "dockerfile" | "containerfile" => Dockerfile,
        _ => return None,
    })
}

/// The interpreter a shebang names: `#!/usr/bin/python3`, `#!/usr/bin/env python`,
/// `#!/usr/bin/env -S python3 -u`, `#!/bin/sh`, `#!/usr/bin/make -f`, …; the built-in programs
/// first, then the plugins' `shebangs`.
fn by_shebang(first_line: &str) -> Option<Language> {
    let rest = first_line.strip_prefix("#!")?;
    let mut words = rest.split_whitespace();
    let mut program = basename(words.next()?);
    if program == "env" {
        // Skip env's options and VAR=value assignments.
        program = basename(words.find(|w| !w.starts_with('-') && !w.contains('='))?);
    }
    // A name followed only by a version (`python3.12`, `bash5`).
    let is = |stem: &str| {
        program
            .strip_prefix(stem)
            .is_some_and(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.'))
    };
    const SHELLS: &[&str] = &[
        "sh", "bash", "zsh", "ksh", "dash", "ash", "mksh", "pdksh", "dtksh", "yash", "csh", "tcsh", "jcsh", "itcsh",
    ];
    if is("python") || is("pypy") {
        Some(Language::Python)
    } else if is("swift") {
        Some(Language::Swift)
    } else if is("node") || is("deno") || is("bun") {
        Some(Language::JavaScript)
    } else if SHELLS.iter().any(|s| is(s)) {
        Some(Language::ShellScript)
    } else if is("make") || is("gmake") {
        Some(Language::Makefile)
    } else {
        PluginId::all()
            .into_iter()
            .find(|p| p.get().shebangs.iter().any(|s| is(s)))
            .map(Language::Plugin)
    }
}

fn basename(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detect_plain(path: &str, first: &str) -> Language {
        detect(Path::new(path), Path::new("/ws"), first, &Associations::default())
    }

    #[test]
    fn ids_round_trip() {
        for l in Language::BUILT_IN {
            assert_eq!(Language::from_id(l.id()), Some(l));
        }
        assert_eq!(Language::Cpp.name(), "C++");
        assert_eq!(Language::from_id("rust"), Some(Language::Rust));
        assert_eq!(Language::from_id("shellscript"), Some(Language::ShellScript));
        assert_eq!(Language::from_id("bash"), None);
        // Every language but plain text has a grammar and a query.
        for l in Language::BUILT_IN {
            let none = matches!(l, Language::PlainText);
            assert_eq!(l.grammar().is_some(), !none, "{l:?}");
            assert_eq!(l.highlight_queries().is_empty(), none, "{l:?}");
        }
    }

    #[test]
    fn by_extension() {
        assert_eq!(detect_plain("/ws/a.c", ""), Language::C);
        assert_eq!(detect_plain("/ws/a.h", ""), Language::Cpp);
        for ext in ["cc", "cpp", "cxx", "hpp", "hh", "hxx", "ipp", "inl", "CPP"] {
            assert_eq!(detect_plain(&format!("/ws/a.{ext}"), ""), Language::Cpp, "{ext}");
        }
        for ext in ["py", "pyi", "pyw", "scons"] {
            assert_eq!(detect_plain(&format!("/ws/a.{ext}"), ""), Language::Python, "{ext}");
        }
        assert_eq!(detect_plain("/ws/SConstruct", ""), Language::Python);
        assert_eq!(detect_plain("/ws/sub/SConscript", ""), Language::Python);
        // Objective-C: `.m` / `.mm` (case-insensitive); `.h` stays C++ (ambiguous: detection
        // doesn't read the header's text).
        assert_eq!(detect_plain("/ws/a.m", ""), Language::ObjC);
        assert_eq!(detect_plain("/ws/A.M", ""), Language::ObjC);
        assert_eq!(detect_plain("/ws/a.mm", ""), Language::ObjCpp);
        assert_eq!(
            detect_plain("/ws/a.h", "#import <Foundation/Foundation.h>"),
            Language::Cpp
        );
        // Swift: `.swift` (case-insensitive) and a `swift` shebang.
        assert_eq!(detect_plain("/ws/a.swift", ""), Language::Swift);
        assert_eq!(detect_plain("/ws/A.SWIFT", ""), Language::Swift);
        assert_eq!(detect_plain("/ws/script", "#!/usr/bin/env swift"), Language::Swift);
        assert_eq!(detect_plain("/ws/script", "#!/usr/bin/swift -O"), Language::Swift);
        assert_eq!(Language::Swift.id(), "swift");
        assert_eq!(Language::Swift.name(), "Swift");
        assert_eq!(Language::from_id("swift"), Some(Language::Swift));
        // Go: `.go` (case-insensitive); `go.sum` and `go.work.sum` stay plain text.
        assert_eq!(detect_plain("/ws/a.go", ""), Language::Go);
        assert_eq!(detect_plain("/ws/A.GO", ""), Language::Go);
        assert_eq!(detect_plain("/ws/go.sum", ""), Language::PlainText);
        assert_eq!(detect_plain("/ws/go.work.sum", ""), Language::PlainText);
        assert_eq!(Language::Go.id(), "go");
        assert_eq!(Language::Go.name(), "Go");
        assert_eq!(Language::from_id("go"), Some(Language::Go));
        // `go.mod` / `go.work` by exact name (a longer or different name is not one).
        assert_eq!(detect_plain("/ws/go.mod", ""), Language::GoMod);
        assert_eq!(detect_plain("/ws/sub/go.work", ""), Language::GoWork);
        assert_eq!(detect_plain("/ws/x.go.mod", ""), Language::PlainText);
        assert_eq!(detect_plain("/ws/go.mod.bak", ""), Language::PlainText);
        assert_eq!(
            (Language::GoMod.id(), Language::GoMod.name()),
            ("go.mod", "Go Module File")
        );
        assert_eq!(
            (Language::GoWork.id(), Language::GoWork.name()),
            ("go.work", "Go Work File")
        );
        assert_eq!(Language::from_id("go.mod"), Some(Language::GoMod));
        assert_eq!(Language::from_id("go.work"), Some(Language::GoWork));
        assert_eq!(Language::ObjC.id(), "objective-c");
        assert_eq!(Language::ObjCpp.id(), "objective-cpp");
        assert_eq!(Language::ObjC.name(), "Objective-C");
        assert_eq!(Language::ObjCpp.name(), "Objective-C++");
        assert_eq!(Language::from_id("objective-cpp"), Some(Language::ObjCpp));
        assert_eq!(detect_plain("/ws/notes.txt", ""), Language::PlainText);
        assert_eq!(detect_plain("/ws/.c", ""), Language::PlainText);
        assert_eq!(detect_plain("/ws/Makefile.txt", ""), Language::PlainText);
    }

    /// The new languages' names and extensions (VS Code's lists).
    #[test]
    fn by_name_table() {
        use Language::*;
        let table = [
            ("main.rs", Rust),
            ("COMMIT_EDITMSG", GitCommit),
            ("MERGE_MSG", GitCommit),
            ("SQUASH_MSG", GitCommit),
            ("TAG_EDITMSG", GitCommit),
            ("EDIT_DESCRIPTION", GitCommit),
            ("NOTES_EDITMSG", GitCommit),
            ("git-rebase-todo", GitRebase),
            ("README.md", Markdown),
            ("notes.markdown", Markdown),
            ("ci.yml", Yaml),
            ("compose.yaml", Yaml),
            (".clang-format", Yaml),
            ("CITATION.cff", Yaml),
            ("package.json", Json),
            ("composer.lock", Json),
            ("app.js.map", Json),
            ("tsconfig.json", Jsonc),
            ("tsconfig.base.json", Jsonc),
            ("a.jsonc", Jsonc),
            ("jed.code-workspace", Jsonc),
            (".eslintrc", Jsonc),
            ("pom.xml", Xml),
            ("icon.svg", Xml),
            ("App.csproj", Xml),
            ("App.csproj.user", Xml),
            ("Cargo.toml", Toml),
            ("nginx.conf", Ini),
            ("app.CONFIG", Ini),
            ("setup.cfg", Ini),
            ("x.ini", Ini),
            ("a.properties", Ini),
            (".editorconfig", Ini),
            (".gitconfig", Ini),
            (".npmrc", Ini),
            (".pylintrc", Ini),
            ("Cargo.lock", Toml),
            ("Pipfile", Toml),
            (".workspace", Toml),
            ("build.sh", ShellScript),
            ("x.bash", ShellScript),
            (".bashrc", ShellScript),
            (".zshrc", ShellScript),
            (".profile", ShellScript),
            ("PKGBUILD", ShellScript),
            ("CMakeLists.txt", CMake),
            ("toolchain.cmake", CMake),
            ("Makefile", Makefile),
            ("makefile", Makefile),
            ("GNUmakefile", Makefile),
            ("rules.mk", Makefile),
            ("Dockerfile", Dockerfile),
            ("Containerfile", Dockerfile),
            ("Dockerfile.dev", Dockerfile),
            ("web.dockerfile", Dockerfile),
            ("app.Dockerfile", Dockerfile),
        ];
        for (name, want) in table {
            assert_eq!(detect_plain(&format!("/ws/sub/{name}"), ""), want, "{name}");
        }
        assert_eq!(detect_plain("/ws/.vscode/settings.json", ""), Jsonc);
        assert_eq!(detect_plain("/ws/vscode/settings.json", ""), Json);
        // Exact names are case-sensitive (as VS Code's `filenames`); extensions aren't.
        assert_eq!(detect_plain("/ws/cmakelists.txt", ""), PlainText);
        for name in [
            "commit_editmsg",
            "COMMIT_EDITMSG.bak",
            "MERGE_MSG~",
            "git-rebase-todo.backup",
        ] {
            assert_eq!(detect_plain(&format!("/ws/.git/{name}"), ""), PlainText, "{name}");
        }
        assert_eq!(detect_plain("/ws/A.RS", ""), Rust);
        // Only the file's own name counts, not a `.config` directory.
        assert_eq!(detect_plain("/home/u/.config/foo", ""), PlainText);
        assert_eq!(detect_plain("/home/u/.config/foo/bar", ""), PlainText);
        assert_eq!(detect_plain("/ws/.config", ""), PlainText);
        assert_eq!(detect_plain("/ws/a/b/setup.cfg", ""), Ini);
        assert_eq!(detect_plain("/ws/x.Ini", ""), Ini);
        assert_eq!(detect_plain("/ws/.gitmodules", ""), Ini);
        assert_eq!(detect_plain("/ws/.flake8", ""), Ini);
        // A `.conf` in a dotfile's name isn't an extension; `foo.conf.bak` isn't INI.
        assert_eq!(detect_plain("/ws/.conf", ""), PlainText);
        assert_eq!(detect_plain("/ws/foo.conf.bak", ""), PlainText);
    }

    #[test]
    fn by_shebang_line() {
        for line in [
            "#!/usr/bin/python",
            "#!/usr/bin/python3",
            "#!/usr/local/bin/python3.12 -u",
            "#!/usr/bin/env python",
            "#! /usr/bin/env python3",
            "#!/usr/bin/env -S python3 -u",
            "#!/usr/bin/env -S PYTHONPATH=. python3",
            "#!/usr/bin/pypy3",
        ] {
            assert_eq!(detect_plain("/ws/tool", line), Language::Python, "{line}");
        }
        for line in [
            "#!/bin/sh",
            "#!/bin/bash -e",
            "#!/usr/bin/env bash",
            "#!/usr/bin/env -S bash -eu",
            "#!/usr/local/bin/zsh",
            "#!/bin/dash",
            "#!/bin/ksh93",
        ] {
            assert_eq!(detect_plain("/ws/tool", line), Language::ShellScript, "{line}");
        }
        assert_eq!(detect_plain("/ws/tool", "#!/usr/bin/make -f"), Language::Makefile);
        for line in [
            "#!/usr/bin/pythonista",
            "#!/usr/bin/shellcheck",
            "#!/usr/bin/env nodemon",
            "# python",
            "",
        ] {
            assert_eq!(detect_plain("/ws/tool", line), Language::PlainText, "{line}");
        }
        // The extension wins over the shebang.
        assert_eq!(detect_plain("/ws/tool.c", "#!/usr/bin/python"), Language::C);
    }

    #[test]
    fn javascript_detection() {
        for ext in ["js", "mjs", "cjs", "es6", "JS", "Mjs"] {
            assert_eq!(detect_plain(&format!("/ws/a.{ext}"), ""), Language::JavaScript, "{ext}");
        }
        assert_eq!(detect_plain("/ws/a.jsx", ""), Language::JavaScriptReact);
        assert_eq!(detect_plain("/ws/A.JSX", ""), Language::JavaScriptReact);
        for line in [
            "#!/usr/bin/env node",
            "#!/usr/bin/node",
            "#!/usr/bin/env -S deno run",
            "#!/usr/bin/env bun",
        ] {
            assert_eq!(detect_plain("/ws/tool", line), Language::JavaScript, "{line}");
        }
        // Source maps and package manifests are JSON.
        for name in ["a.js.map", "a.d.ts.map", "a.ts.map", "package.json", "a.json"] {
            assert_eq!(detect_plain(&format!("/ws/{name}"), ""), Language::Json, "{name}");
        }
        assert_eq!(Language::JavaScript.id(), "javascript");
        assert_eq!(Language::JavaScriptReact.id(), "javascriptreact");
        assert_eq!(Language::JavaScript.name(), "JavaScript");
        assert_eq!(Language::JavaScriptReact.name(), "JavaScript JSX");
        // A `.workspace` association works as for any language.
        let map = BTreeMap::from([("*.page".to_string(), "javascriptreact".to_string())]);
        let (a, errors) = Associations::new(&map);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            detect(Path::new("/ws/x.page"), Path::new("/ws"), "", &a),
            Language::JavaScriptReact
        );
    }

    #[test]
    fn typescript_detection() {
        for ext in ["ts", "mts", "cts", "TS", "Mts"] {
            assert_eq!(detect_plain(&format!("/ws/a.{ext}"), ""), Language::TypeScript, "{ext}");
        }
        for name in ["a.d.ts", "A.D.TS", "a.d.mts", "a.d.cts"] {
            assert_eq!(detect_plain(&format!("/ws/{name}"), ""), Language::TypeScript, "{name}");
        }
        assert_eq!(detect_plain("/ws/a.tsx", ""), Language::TypeScriptReact);
        assert_eq!(detect_plain("/ws/A.TSX", ""), Language::TypeScriptReact);
        assert_ne!(detect_plain("/ws/a.tsx", ""), Language::TypeScript);
        assert_ne!(detect_plain("/ws/a.ts", ""), Language::JavaScript);
        // Source maps, manifests and tsconfig stay JSON / JSONC.
        for name in ["a.d.ts.map", "a.ts.map", "a.js.map", "package.json"] {
            assert_eq!(detect_plain(&format!("/ws/{name}"), ""), Language::Json, "{name}");
        }
        assert_eq!(detect_plain("/ws/tsconfig.json", ""), Language::Jsonc);
        assert_eq!(Language::TypeScript.id(), "typescript");
        assert_eq!(Language::TypeScriptReact.id(), "typescriptreact");
        assert_eq!(Language::TypeScript.name(), "TypeScript");
        assert_eq!(Language::TypeScriptReact.name(), "TypeScript JSX");
        let map = BTreeMap::from([
            ("*.page".to_string(), "typescriptreact".to_string()),
            ("*.rc".to_string(), "typescript".to_string()),
        ]);
        let (a, errors) = Associations::new(&map);
        assert!(errors.is_empty(), "{errors:?}");
        let d = |p: &str| detect(Path::new(p), Path::new("/ws"), "", &a);
        assert_eq!(d("/ws/x.page"), Language::TypeScriptReact);
        assert_eq!(d("/ws/x.rc"), Language::TypeScript);
    }

    #[test]
    fn associations_win() {
        let map = BTreeMap::from([
            ("*.scons".to_string(), "python".to_string()),
            ("BUILD".to_string(), "python".to_string()),
            ("*.h".to_string(), "c".to_string()),
            ("*.inc2".to_string(), "objective-c".to_string()),
            ("*.swift".to_string(), "swift".to_string()),
            ("*.m".to_string(), "swift".to_string()),
            ("*.gox".to_string(), "go".to_string()),
            ("*.gomod".to_string(), "go.mod".to_string()),
            ("go.*.work".to_string(), "go.work".to_string()),
            ("vendor/**/*.inc".to_string(), "cpp".to_string()),
            ("*.x".to_string(), "cobol".to_string()),
            ("*.conf".to_string(), "shellscript".to_string()),
            ("[".to_string(), "c".to_string()),
        ]);
        let (a, errors) = Associations::new(&map);
        assert_eq!(errors.len(), 2, "{errors:?}");
        let d = |p: &str| detect(Path::new(p), Path::new("/ws"), "", &a);
        assert_eq!(d("/ws/sub/BUILD"), Language::Python);
        assert_eq!(d("/ws/a.h"), Language::C);
        assert_eq!(d("/ws/a.inc2"), Language::ObjC);
        assert_eq!(d("/ws/sub/b.m"), Language::Swift);
        assert_eq!(d("/ws/sub/b.gox"), Language::Go);
        assert_eq!(d("/ws/sub/a.gomod"), Language::GoMod);
        assert_eq!(d("/ws/go.dev.work"), Language::GoWork);
        assert_eq!(d("/ws/vendor/x/y.inc"), Language::Cpp);
        assert_eq!(d("/ws/other/y.inc"), Language::PlainText);
        assert_eq!(d("/ws/a.x"), Language::PlainText);
        assert_eq!(d("/ws/a.conf"), Language::ShellScript);
    }
}

/// Names an injection may use that no id, name or extension gives (`from_injection_name`).
const INJECTION_ALIASES: &[(&str, Language)] = &[
    ("python3", Language::Python),
    ("shell", Language::ShellScript),
    ("node", Language::JavaScript),
    ("golang", Language::Go),
    ("objc", Language::ObjC),
    ("objc++", Language::ObjCpp),
    ("objcpp", Language::ObjCpp),
    ("make", Language::Makefile),
    ("docker", Language::Dockerfile),
    ("json5", Language::Jsonc),
];

#[cfg(test)]
mod injection_alias_tests {
    use super::*;

    /// Every alias earns its place: id, name and extension don't already give it, and it
    /// resolves to its language.
    #[test]
    fn aliases_are_not_reachable_otherwise() {
        for (alias, want) in INJECTION_ALIASES {
            let by_id = Language::BUILT_IN.iter().any(|l| l.id().eq_ignore_ascii_case(alias));
            let by_name = Language::BUILT_IN.iter().any(|l| l.name().eq_ignore_ascii_case(alias));
            let by_ext = Language::from_injection_extension(alias).is_some();
            assert!(
                !by_id && !by_name && !by_ext,
                "{alias}: already an id, name or extension"
            );
            assert_eq!(Language::from_injection_name(alias), Some(*want), "{alias}");
        }
    }
}
