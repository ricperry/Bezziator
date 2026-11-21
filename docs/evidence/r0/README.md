# Original R0 feasibility artifacts

Recorded 2026-10-21. These original probes are licensed GPL-3.0-or-later under the repository [LICENSE](../../../LICENSE). They contain no copied upstream implementation or user artwork. They are bounded evidence, not the native application scaffold.

- `probe/`: Rust namespace/source-splice and CPU renderer probe, exact manifest/lockfile, dependency manifest/notice inventory and inspected `preview.png`. Optional `native` compiles GTK only. See [R0 report](../../R0_FEASIBILITY.md) and [tracker](../../../ProgressTracker.md) for exact commands/results and limitations. Set `CARGO_TARGET_DIR` outside the repository; the PNG output is an optional first argument and defaults to `/tmp/bezziator-r0-preview.png`.
- `blender_probe.py`: original data-RNA setup/evaluation probe run against Blender5.2.0 LTS `fbe6228777e7`. It reads/saves no scene. Factory startup, background and no-audio flags isolate it from user documents; explicit exit avoids audio shutdown behavior. `blender_probe.stdout.txt` is the captured successful 28-case output, plus version line. The retained script adds only SPDX/provenance comments to the executed original; its behavior is unchanged. This is not a pointer-modal/keymap test.
- `checks.sha256`: artifact hashes after final documentation verification. The dependency inventory's installed manifest paths are evidence of the inspected environment, not portable paths or a license bundle. Transitive notices require proper redistribution handling when the actual application is built.

Reproduce the Blender probe without modifying fixtures:

```sh
timeout 30s blender --background --factory-startup -noaudio --python docs/evidence/r0/blender_probe.py > /tmp/bezziator-r0-blender-probe.log 2>&1
```

Future deterministic path fixtures will record editable/preserved/preview expectations, versions, assertions and tolerance in a manifest as specified in the R0 report. Do not substitute root artwork or upstream assets without provenance/license review.
