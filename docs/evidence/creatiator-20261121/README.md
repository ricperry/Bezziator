# Creatiator integration — 2026-11-21

The public report retains the two reviewed synthetic-fixture screenshots. Raw
JSON manifests, logs and process records referenced below remain local, under
the [public evidence policy](../README.md).

Bezziator now depends on the checked-in `shared/creatiator` crate with its GTK
feature, using the common stylesheet and read-only system-theme bridge. Its
former theme module re-exports the shared API; the separate stylesheet has been
replaced by the crate resource. The updated SVG retains the original Bézier
curve/control geometry on the common tile, with all five package PNG sizes
regenerated through Inkscape.

Native startup registers the canonical icon as GResource rather than writing
an SVG cache file. Build-resource extraction matches `assets/appicon.svg`
byte-for-byte. The private GTK icon-theme lookup resolves the embedded resource
URI recorded in `icon-theme.json`. Existing packaging consumes this SVG and the
five PNGs, and source provenance now includes `shared/creatiator`. Distributable
artifacts have not been rebuilt by this integration check.

## Verification

- `cargo test --offline --workspace` passed, including all four shared-crate tests.
- `cargo fmt --check`, strict offline workspace/all-target Clippy and locked offline
  workspace build passed; their logs are retained here.
- In a private headless Sway/D-Bus session, actual app rendering was inspected at
  1440×1000 light/default text and 700×850 dark/18pt. Ctrl+, opens the narrow
  Settings view; `dark-large-settings-final.png` shows its readable grouping and
  Back to canvas control. `atspi-settings.json` records real accessible roles and
  names, including Back to canvas and Main Menu.
- Native diagnostics confirm dark preference true, unchanged document revision0
  and dirty false. No startup icon-cache SVG was created.
- Private compositor, app and explicit accessibility-registry processes are
  stopped; the private Wayland/IPC sockets were removed. See `cleanup.json`.

The isolated harness needed a short runtime path to fit Unix socket limits and
an explicit disposable GTK dark-preference setting. GTK_THEME alone selected
light appearance; the earlier mislabeled image is diagnostic only and is not
included here. The old harness's registry activation required an explicit
private AT-SPI registry before the final app launch. Initial portal backend
warnings remain in transient logs under `target/validation/creatiator-20261121`.

This is scoped implementation/runtime evidence. It does not establish human
creative-workflow acceptance, GNOME Shell/Mutter, physical AMD presentation,
Orca coverage or certification. No personal desktop, existing installation,
commit, publication or deployment was changed.
