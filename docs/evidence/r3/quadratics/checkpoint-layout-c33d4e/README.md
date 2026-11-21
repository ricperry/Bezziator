# R3D layout-only checkpoint c33d4e — native pending

Executable SHA-256: `c33d4ea1fc22d7a0986a7ea46a4732c8e059e3d1aedcf3a6deae3ea01cf7885e`.

`crates/bezziator-app/src/quadratics.rs` SHA-256: `8e6e4470eba95366388ed76d9a7fe364c2f59c9f7dad88feac983e0f3587b5fa`.

The parent-reported prior native finding was cramped proposal details at the fixed 520×480 default on an actual 600×800 dark18pt display. Those historical `/tmp` native artifacts are unavailable; they are not retained acceptance evidence. This new checkpoint records **pure checks only**. Revised actual fit, expanded certificate, receipt and workflow verification remain parent-owned and pending. No GUI was launched by the writer.

[The exact runtime diff](layout.diff) changes only layout/content placement in this module:

- Proposal/receipt default width is parent allocation minus 32, clamped 320–680; height is parent allocation minus 48, clamped 360–840. A 600×800 parent requests 568×752, leaving room for decorations.
- Three compact pinned lines retain whole-path/segment counts, outward scientific certified bound and effective epsilon.
- Full unselected-segment/endpoints/IDs/one-undo/no-autosave explanation is first inside the existing scroller, with certificate/details. Search, pagination and action buttons remain pinned.

Progress size, default Cancel, input/focus, cancellation/draining/owner behavior, 50-row bounds/full-ID search/copy, numerical/SVG/Session logic, source/history/checkpoints and receipt validity are unchanged. No dependencies, resources, fixtures or other runtime source changed.

[Commands](commands.json) and four logs retain format, **139 tests (core 8, SVG 62, Session 46, app 23)**, strict Clippy and full build PASS. [52 selected hashes](source-checks.json) include [33 runtime inputs](runtime-inputs.json); only quadratics.rs differs from the [prior 2a2016 checkpoint](../checkpoint-2a2016/README.md). These do not cover every external toolchain/system input. Binary bytes are left in ignored build output.

[The byte-exact current-state baseline](preservation-baseline.json) has SHA-256 `30a8bb4e297edaa8c795cbc920c3db16a033fd6313a66910ead58c0e17112b08`. [The receipt](preservation.json) records all **993 protected paths unchanged**. Its original target path is provenance; it does not reconstruct missing historical `/tmp` baselines or native captures. Old durable evidence remains immutable.

Run `python3 audit.py` for portable retained-artifact checks and `sha256sum -c checks.sha256` from this directory for hashes. Add `--current-source /absolute/path/to/Bezziator` to compare the historical source/binary/protected freeze to live files. The default audit does not query `/tmp`, processes or GUI, and is not runtime validation. Current comparison is expected to stop matching after later authorized work.

R3D and R3 remain open; no native/human/GNOME/Mutter/hardware/performance/full-goal acceptance is implied.
