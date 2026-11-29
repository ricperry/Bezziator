# Stabilization fixtures

`mixed-editing.svg` is synthetic CC0 workflow artwork authored for the 2026-11-28 stabilization checks. It combines two paths (cubic and mixed line/rotated arc), live text, an intentionally unavailable unmanaged image, foreign metadata, a group transform and comments. Native Open/Save retains every source element; the supported additive importer rejects it and offers Open. Text/image preview limits are intentional.

Tests use this immutable file. Native workflows edit copies under ignored `target/validation/stabilization-20261128/`; no user artwork is changed. Long-ID checks derive a copy with a 2508-character XML ID.

`mixed-visible.svg` is a separate synthetic CC0 fixture with live text, two simple paths and a small embedded PNG illustration made from basic geometric shapes. It verifies visible common mixed SVG content without external artwork. `exact-native-arcs.svg` is synthetic CC0 line/cubic/native-arc geometry with a closed compound path, affine transform and unchanged comparison path. The public exact-arc comparison viewer embeds only independently generated synthetic geometry.
