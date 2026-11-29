# Bezziator About disclosure — 2026-11-28

The existing **Main Menu → Help → About Bezziator** route retains its native dialog, application description, copyright and Rust/GTK/Cairo/resvg credits. Version and SPDX license come from Cargo metadata; the native GitHub link uses the inherited Cargo repository, matching `origin`.

The running rebuilt app displays **Bezziator 0.1.0** and **GNU General Public License version 3 or later (GPL-3.0-or-later)**. Current first-party Cargo manifests, SPDX source headers and AppStream project license agree. No current GPL-only mismatch was found; the R0 feasibility note's old Toniator license is explicitly anchored to its historical checkpoint. Third-party terms and canonical shared-crate provenance remain outside this edit.

The actual menu item was activated in a unique private Sway/Wayland session. AT-SPI exposes the About window as a dialog, its selectable text as a text box, and GitHub repository as a native focusable link. The link dispatched `https://github.com/ricperry/Bezziator` through both its native action and backward-Tab focus plus Enter. A private-profile HTTPS handler captured those requests; no browser or network navigation occurred. Escape/default Close and subsequent native-menu reopening pass. The empty document remains clean with no history.

[![Help menu includes About Bezziator](help-menu.png)](help-menu.png)

[![Rebuilt native About dialog showing version, GPL version 3 or later identifier, retained credits and native GitHub repository link](about.png)](about.png)

**76 app tests**, strict workspace Clippy, workspace build, format and diff checks pass. Runtime semantics and URL dispatch were exercised directly. The exact rebuilt debug executable SHA256 is `5e74d4cd32fb5563a4f111cd5cbf7688e0a137511d5341a09a918e2e071c9348`.

Raw isolated input, menu/AT-SPI snapshots, URI-dispatch receipt, binary copy and cleanup audit are under `target/validation/about-20261128-1795910663245935256/`. All owned processes and the display socket are gone, with no owned runtime mounts. This is bounded native Sway validation; it is not a new GNOME, browser-navigation or package qualification. No packaging, commit, personal installation change or publication occurred. Previously qualified package hashes retain their earlier source scope and do not include this About-link update.
