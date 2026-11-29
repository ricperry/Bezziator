# Public evidence and local records

This source tree publishes the native implementation, test fixtures, historical
technical reports and selected screenshots of the synthetic editing fixture.
The November Creatiator report includes reviewed light/default and dark/large-text
screenshots. The November 28 stabilization/About reports include synthetic SVG,
exact native-arc overlay/difference proof and reviewed native UI screenshots. Six
reference-artwork tracing captures remain local even though their source was used
for bounded performance and workflow checks; no such capture is included here. Native Inkscape SVG fixtures required by the test suite are also
included, with their existing provenance reports.

Historical reports describe the exact local checks that were performed. Their
references to raw logs, screenshots, state dumps, checksums and private-session
bundles may identify local-only artifacts. Those reports remain historical
evidence; a missing raw capture in this public source tree is not a new passing
check. Current tests and reproducible source fixtures are authoritative for
standalone source verification.

Raw process/environment/ownership manifests, D-Bus and Wayland socket identities,
local tooling configuration, generated binaries and original personal artwork
are retained locally and excluded from publication. No original local evidence
or user artwork is deleted by this curation.

The public source snapshot is checked by exporting the staged Git index to a
fresh directory and running locked offline workspace tests there. This verifies
that published sources contain their build resources and required fixtures.
It does not establish GNOME/Mutter, hardware, screen-reader or human acceptance.
