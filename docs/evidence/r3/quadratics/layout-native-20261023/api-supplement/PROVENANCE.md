# Fresh resumed R3D SVG/Session fixture probe

This is fresh 2026-10-23 evidence under ignored `target/evidence-r3d/svg-resume-avj_xh9t`. Earlier `/tmp` API/native probes and preservation preimages were lost; they are not presented as retained proof. Only the source, fixtures, logs and results stored here substantiate this probe. No source, dependency, docs, durable evidence or original fixture files outside this ignored directory were changed. No GUI/browser or existing process was controlled. Requested route: gpt-6.1-sol; runtime identity is not exposed.

## Fixtures ready for parent copying

`originals/private-v1-qt.svg` is a newly authored GPL-3.0-or-later fixture. The public `SvgDocument::author_geometry` API creates accepted private-v1 state on a new C/Q/T/C chain with no host nodetypes. The harness adds unknown JSON at root/subpath/anchor/segment levels, including a large integer and Unicode, and reparses to confirm authoritative acceptance before testing. Incoming Aligned at x=80 and outgoing Vector at x=200 remain untouched; four Q/T sides initially have explicit Automatic/Aligned/Vector modes and become Free on conversion. No user artwork is used.

`originals/private-v1-qt-deep-json.svg` adds a 760,000-byte string inside 58 nested maps. Its decoded metadata is 762,823 bytes; the complete source is 765,547 bytes. It passes actual semantic/attribute/depth admission and remains authoritative with no host nodetypes. Both fixtures preserve unknown payload at every required level. `private-authoring-seed.svg` retains the public-authoring intermediate. Three other originals are byte-exact copies of durable mixed/no-Q/host-guard fixtures; their source files remain untouched. All six originals are hashed in `originals.json` and `originals.sha256`; later harness reruns compare existing originals instead of overwriting them.

## Actual public API observations

The final run passes five SVG/Session cases plus one cancellation case. Both private fixtures convert 1Q+1T, remain authoritative without host attributes, preserve unknown values, IDs/endpoints/adjacency, opposite modes, untouched C segments, hierarchy/style/context, and XML bytes outside changed d/private value ranges. Session capture/compute/commit produces one history entry; undo restores the exact typed/source document, selection and clean checkpoint, and redo restores the exact result. The durable mixed fixture converts 4Q+1T; no-Q is a no-op; host-Q refuses atomically.

Deep-fixture Session preparation received cooperative cancellation at 0.002202543 seconds and returned `quadratic conversion canceled` at 0.017631626 seconds. Source, selection, history, clean checkpoint and absence of receipt remained unchanged. This demonstrates the actual cooperative API path, without claiming parser preemption, a universal cancellation bound, native responsiveness or UI drain behavior. The harness uses a 30-second deadline to avoid conflating timing with this bounded correctness check.

Measured additional requested-live Rust allocations during only the direct SVG conversion call: private 59,788 bytes versus 25,623,384 accounted; deep JSON 48,771,380 versus 145,906,532 accounted; mixed 24,888 versus 25,390,514; no-Q 504 versus 25,232,104. Host refusal allocates 398 additional bytes. The GlobalAlloc wrapper excludes already parsed/shared captured storage and input/target-set setup. Allocator overhead, internal realloc coexistence, OS/thread stacks and RSS are not measured. Session, fixture authoring, parsing and later verification allocations are outside those conversion measurements. These debug-build calibration points are not a global memory bound or performance acceptance.

## Reproduction and attribution

From this directory: `CARGO_TARGET_DIR=$PWD/build cargo run --offline --manifest-path Cargo.toml`. The standalone manifest has its own empty workspace and generated lockfile; project Cargo files are unchanged. `python3 audit.py` verifies retained original hashes, source attribution, results and private unknown/mode persistence. The final run is in `results-final.json` / `build-run-final.log`; outputs are in `converted/`.

All 24 relevant root/core/SVG/Session source/manifest inputs match before and after, and match their durable 2a2016 checkpoint hashes. The separate GTK layout writer may change GTK files; this probe makes no current native binary claim. The missing 993-file preimages were not reconstructed or falsely validated. A harness diagnostic selected only the first mixed path in Session while the SVG call targeted all paths. Its source/log are retained under `diagnostics/`; final targeting selects the same paths in both APIs and passes. The first file-write setup used an incorrect relative path and was corrected before fixture generation; it changed no project file.

No production defect found. This bounded fixture/API supplement does not close R3D, establish native Save/Inkscape compatibility or replace parent-owned native verification.
