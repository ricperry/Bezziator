# Archived web prototype

This directory preserves Bezziator's React/Vite/TypeScript/Paper.js prototype as it existed on 2026-10-21, including uncommitted work. The active project is the Rust/GTK4 rewrite described in the [root README](../../README.md). The prototype remains useful behavioral and geometry research material.

## Preservation record

- Source HEAD: `131002386c71730c77d21579ae34c5c426b4ce33`.
- All original tracked files and the dependency lockfile (60 unique paths) were captured and verified against their original working-tree bytes.
- The eight previously modified files are preserved with their edits. [Original Git status](metadata/pre-archive-status.txt) and [working-tree patch](metadata/pre-archive-working-tree.patch) record their relationship to HEAD.
- [ARCHIVE_MANIFEST.json](ARCHIVE_MANIFEST.json) records original paths, archive paths, byte counts, SHA-256 hashes, and the untouched artwork at repository root.
- Original `AGENTS.md` and `README.md` are retained as [AGENTS.prototype.md](AGENTS.prototype.md) and [README.prototype.md](README.prototype.md). The renamed agent notes are historical material, not active rewrite instructions.
- Existing `node_modules/` and `dist/` were moved here as local generated artifacts. They remain ignored and are outside the source checksum inventory. Dependencies can be restored from `package-lock.json`; no dependency installation was performed during archival.
- The two root PNG files and `bezziator(2).svg` remain unchanged at repository root. They are user artwork, outside this source archive.

Verify the archived payload from this directory:

```sh
sha256sum --check SHA256SUMS
```

The manifest includes copies of root `LICENSE` and `.gitignore`; the root license remains in place. New archive guidance and provenance files are not part of the original payload checksums.

## Optional prototype use

From this directory, with dependencies available:

```sh
npm run test
npm run typecheck
npm run dev -- --host 127.0.0.1
```

If needed, `npm ci` restores the archived dependency set. This is a historical runtime, separate from the planned native application. Browser automation must use a verified agent-owned isolated session.

After relocation on 2026-10-21, all **184 tests in 12 test files passed**, and `npm run typecheck` passed. These checks verify the archived prototype; they provide no evidence of Rust implementation or native UI behavior. No browser runtime was launched during this archival task.
