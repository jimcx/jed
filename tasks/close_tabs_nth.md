---
id: close_tabs_nth
name: Close tabs and go to the Nth tab
summary: close all / others / saved tabs, and go to the Nth tab in a group
status: done
priority: 0
dependencies: []
---

✅ "Close All", "Close Others", "Close Saved" (in a group; prompts for unsaved like closing one), go to the Nth tab in the group (Ctrl+1–9 on macOS, Alt+1–9 on Linux, as VS Code; 9 = last); in the palette, and on the tab bar's right-click once there are context menus
- Close All / Close Others were already built (`close_tabs`); this added `Command::CloseSavedTabs` ("View: Close Saved Editors in Group", `tab.closeSaved`, unbound; `App::close_saved_tabs` in `app/files.rs`): closes every tab of the active group but those showing an unsaved buffer, never asks; a dirty buffer also shown in another group stays. "Close Saved" follows "Close All" in the tab context menu.
- `Command::OpenTab(1..=9)` (`tab.openN`, "View: Open Editor at Index N", 9 = "View: Open Last Editor in Group") through `activate_tab`; past the end does nothing. Ctrl+1–9 on macOS, Alt+1–9 on Linux (global); the cheatsheet lists 1 and 9.
- Also: the extra tab-menu row shifted row offsets in the file_info and milestone 11 menu tests.
- Deferred:
  - `app/files.rs` `close_saved_tabs`: diff, hex and shell tabs close as in Close All, so a shell with a running process closes; keeping shells (or asking) is a design call.
- Still to check by hand: Alt+1–9 in a Linux terminal (and inside jmux, whose own Alt+1–9 takes them first), Ctrl+1–9 in jed-gui on macOS (most macOS terminals don't report Ctrl+digit), and the tab right-click menu's Close Saved.
