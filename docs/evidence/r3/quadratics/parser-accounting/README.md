# Pinned parser layout allowance

[The executed probe](probe.py) copies cached roxmltree 0.21.1 into a fresh owned `/tmp` directory, adds one size-report function inside that isolated copy, and builds offline. It never modifies the cache or project dependencies. [Recorded results](results.json) retain exact command/stdout/stderr and original/instrumented source hashes. The original private `NodeData` and `AttributeData` layouts are each **72 bytes** on this 64-bit positions-enabled build, below the chosen 128-byte per-reserved-slot allowance.

Pinned `src/parse.rs` lines 646–653 count raw `<` and `=` bytes and call `Vec::with_capacity`; delimiters in comments/text count too. The shared lexical preflight admits 128×(raw `<` + 1) + 128×raw `=` + 16 KiB, at most 128 MiB, before that parser reserve. This covers those container capacities conservatively, not all parser/process memory.

Separately, the shared semantic pre-admission sums expanded element/attribute URI/name/decoded-value bytes before cloning the owned source graph and rejects above 64 MiB. Tests include a 4096-byte namespace URI reused across 2000 nodes and attributes (accepted unchanged) versus 8200 (rejected before owned graph copies). Full conversion `qt-accounting-v1` also accounts candidate/geometry/JSON/output/parser scratch. Source admission is not hard RSS containment; representative allocator calibration and R6 performance remain distinct.

Reproduce with `python3 probe.py` using the pinned cached dependency and compiler. A new `/tmp` probe is created each run; absolute paths in `results.json` are original provenance. Only the small recipe/results are retained here, not vendored third-party sources, target output or caches.
