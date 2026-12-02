---
name: update-streamtube
description: >-
  Rebases the custom Stream Tube fork onto upstream/main, preserves custom tweaks
  (including the notifier-only updater), rebuilds target\release\streamtube.exe outside
  the sandbox so gpui-kit-assets embeds properly, and summarizes upstream changes.
  Use when the user runs /update-streamtube or asks to pull/rebase upstream Stream Tube updates.
---

# Update Stream Tube Fork

Follow these steps in order to rebase the custom branch onto `upstream/main`, preserve all custom modifications, and produce a clean release build.

## Steps

1. **Inspect Git State and Stash if Needed**
   - Record the current branch name (`git branch --show-current`) and current `upstream/main` tip if it already exists (`git rev-parse --verify upstream/main` — do not fail if missing yet).
   - Run `git status --short`.
   - If there are tracked uncommitted changes (or untracked changes that could collide with the rebase), stash them with `git stash push -u -m "pre-update-streamtube"` and remember that a stash was created so it can be restored after the rebase.
   - Note: `git` commands in this repository/worktree may require running outside the sandbox (`BypassSandbox: true`) if the `.git` gitdir points to the main checkout outside the sandbox.

2. **Fetch Upstream**
   - Run `git fetch upstream` (outside the sandbox if network or `.git` access requires it).
   - Verify `upstream/main` exists (`git rev-parse --verify upstream/main`).
   - Check incoming commits before/during rebase using `git log --oneline HEAD..upstream/main`. If there are no new commits on `upstream/main`, report that the branch is already up to date (still pop any stash created in Step 1 and rebuild only if needed or requested).

3. **Rebase onto `upstream/main`**
   - Run `git rebase upstream/main`.
   - If a rebase conflict occurs:
     - Inspect conflicting files (`git diff --name-only --diff-filter=U` and read the conflicted sections).
     - Resolve straightforward conflicts while **preserving all custom fork tweaks**, especially the **Notifier-Only updater** (`src/updater.rs`, the update banner in `src/ui/app.rs`, and the read-only update status/link in `src/ui/pages/settings.rs` — never re-enable installer download, asset picking, or self-replace/quit logic).
     - Stage resolved files (`git add <file>`) and continue (`git rebase --continue`).
     - **Pause and ask the user** before proceeding if any conflict is ambiguous or risks dropping/altering custom behavior.
   - If a stash was created in Step 1, restore it after the rebase finishes (`git stash pop`), resolving or asking about any stash-pop conflicts in the same way.

4. **Ensure `libmpv-2.dll` and Build Release Binary Outside Sandbox**
   - Verify `third_party/mpv/libmpv-2.dll` is present in the active workspace/worktree. If missing, copy it from the main checkout (`third_party/mpv/libmpv-2.dll`).
   - If `src/updater.rs` or related UI files were modified during conflict resolution, run `cargo test updater` (`BypassSandbox: true`) to verify unit tests pass.
   - Run `cargo build --release` **outside the sandbox** (`BypassSandbox: true`) so `rust-embed` / `gpui-kit-assets` embeds all icons and assets properly (never strip assets by building in a restricted environment).
   - Verify the build exits with code `0` with no errors and confirm `target\release\streamtube.exe` exists and was freshly updated.

5. **Summarize Changes and Confirm Ready**
   - List the key upstream commits/changes pulled in from `upstream/main` (e.g., via `git log --oneline <previous-upstream-or-merge-base>..upstream/main`).
   - Note any conflicts encountered and how custom tweaks (including the Notifier-Only updater) were preserved.
   - Confirm that `target\release\streamtube.exe` compiled cleanly and is ready to run.
