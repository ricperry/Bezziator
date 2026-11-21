# Original R1 core fixtures

All files here are original Bezziator test fixtures, GPL-3.0-or-later under [LICENSE](../../LICENSE), authored2026-10-21. No upstream artwork or implementation was copied. They are pure semantic/source tests, not Inkscape-generated compatibility fixtures.

| Fixture | Expected assertions |
| --- | --- |
| `commands.svg` | All SVG path command families, implicit/relative operands and compact arc flags; namespace aliases/foreign d, comments/PI/CDATA preserved byte-for-byte; compound close seam and both fill rules; typed geometry parsed while arc/quadratic partial transforms remain blocked. |
| `nested.svg` | Child local(1,2)→document(20,−1); viewBox letterboxing maps document(20,−1)→viewport(70,−1). Document G(6,9) gives local(4,−1); nested transforms remain unflattened. |

Inline test fixtures are also original and cover smooth/relative dependency closure, XML entities/attribute normalization, metadata, direct/ancestor/linked LPE fallback guards, CSS/animation/clones, numerical and parser bounds, one-entry history and exact provisional cancel. Reference comparison versions are recorded in R0_FEASIBILITY; no rendered tolerance or runtime interoperability claim applies to these pure fixtures.
