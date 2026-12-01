# Third-party notices

## Bundled dictionary (Australian English)

jed compiles in the `en_AU` Hunspell dictionary (`jed/assets/dictionaries/en_AU/`) from the LibreOffice
`dictionaries` repository. It is derived from SCOWL (Kevin Atkinson, copyright 2000-2018, permissive
licence), with an affix file derived from Ispell (Geoff Kuenning, BSD licence), and includes data
covered by the Princeton WordNet and J Ross Beresford notices. The full copyright and permission
notices are in [`assets/dictionaries/en_AU/README_en_AU.txt`](assets/dictionaries/en_AU/README_en_AU.txt)
and must be kept with any copy of the dictionary, including binaries.

jed shows this page under "Help: About" and writes it, with the dictionary, to `~/.local/share/jed/`.

Other dictionaries a user installs with `scripts/fetch-dictionary` keep their own licences and are
not distributed with jed.

## gpui

`jed-gui` draws its window with gpui and `gpui_platform`, Zed's GPU UI framework from the
[zed-industries/zed](https://github.com/zed-industries/zed) repository (Apache License 2.0), pinned
to one commit (see `jed-gui/Cargo.toml`). Nothing is taken from Zed's GPL crates.
