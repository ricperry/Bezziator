# Building Bezziator

Use Rust 1.92+ with GTK4 development packages (API floor 4.12), GLib's `glib-compile-resources`, pkg-config and a C toolchain. Fedora/GNOME/Wayland is the target; software rendering provides a complete CPU path. The shared `creatiator` crate is checked in under `shared/creatiator`; no sibling checkout or published crate is needed.

```sh
cargo build --locked --offline --workspace
cargo run --locked --offline -p bezziator-app -- fixtures/r2/edit-workflow.svg
```

Offline builds require the pinned Cargo.lock crates already cached; use `cargo fetch --locked` when provisioning. Verify changes with:

```sh
cargo fmt --check
cargo test --locked --offline --workspace
cargo clippy --locked --offline --workspace --all-targets -- -D warnings
cargo build --locked --offline --workspace
```

For distributables, install GNOME SDK/Platform 50, Flatpak, Python 3, binutils and tar. Keep a working native Rust toolchain/cache accessible to the SDK. The script compiles locked/offline in SDK50 and reuses `target/`, then stages local Flatpak and AppImage outputs. It does not install, publish or modify remotes.

```sh
python packaging/build.py --jobs 2
```

The AppImage tool is version 1.9.1 and its embedded type2 runtime is dated 20251108, both pinned by SHA-256 in the script. An existing independently verified copy may be passed with `--appimagetool /absolute/path/to/appimagetool-x86_64.AppImage`; no sibling checkout is required. A missing tool/runtime downloads from its pinned URL. Pass an existing runtime with `--runtime-file /absolute/path/to/runtime-x86_64-20251108`. Neither local-cache option requires a sibling checkout. PNG icon sizes are editable-source derivatives under `assets/icons/`; regenerate with Inkscape after changing `assets/appicon.svg`.

Outputs are `dist/Bezziator-0.1.1-x86_64.{flatpak,AppImage}`, `build-info.json` and `SHA256SUMS`. Provenance records the base commit and exact working-tree source hashes, including the vendored shared crate, so local changes remain identifiable. The AppImage bundles SDK GTK libraries/data/loaders and notices, retaining host glibc/graphics drivers; `build-info.json` records the required glibc version. This is a repeatable procedure, not bit-identical reproducibility or broad distribution certification. See [installation](INSTALLING.md).
