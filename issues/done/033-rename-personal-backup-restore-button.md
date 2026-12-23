# 033: Rename Personal Backup destructive button to Restore backup

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

Under Settings → Data → **Personal Backup**, the destructive full-backup restore button currently reads `"Import data…"` (`src/components/settings/DataSettingsTab.tsx`). That wording sits right above `"Import shared pack…"` in the **Share Workspaces** section and makes it too easy to confuse a destructive full-database restore with an additive shared-pack import (PRD US27).

Rename the Personal Backup destructive restore button (and its card heading/copy where it says "Import data") to clearly use **"Restore backup…"** so the destructive action is unmistakably distinct from **"Import shared pack…"**. Keep all existing restore behavior, confirmation dialog, encrypted retry flow, and pack-refusal guard unchanged.

## Acceptance criteria

- [x] Under Settings → Data → **Personal Backup**, the destructive restore button reads `"Restore backup…"` instead of `"Import data…"`
- [x] Under Settings → Data → **Share Workspaces**, the additive import button remains `"Import shared pack…"`
- [x] Regression tests in `src/components/settings/DataSettingsTab.test.tsx` and `src/components/__tests__/SettingsView.characterization.test.tsx` verify the `"Restore backup…"` button label (failing before the fix) and confirm the full restore flow still works end to end
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(033)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(033)` comment, where 033 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 26: As an Orion user, I want Settings → Data split into a "Personal Backup" section and a "Share Workspaces" section, so that I never confuse a destructive restore with an additive import.
- User story 27: As an Orion user, I want separate Restore and Import-shared-pack buttons, so that I cannot wipe my setup by accident.

## Human input needed

Renaming the Personal Backup button from `"Import data…"` to `"Restore backup…"` conflicts with `docs/expectations.md` expectation **E5** (`preserve`), which is pinned by `src/components/__tests__/SettingsView.characterization.test.tsx`. Line 170 of that file asserts:

```tsx
expect(screen.getByRole("button", { name: "Import data…" })).toBeInTheDocument();
```

Because `ralph/expectations.py guard` blocks any automated commit that edits `docs/expectations.md` or modifies/removes existing lines in a `preserve`-pinned test file — and renaming the button without updating line 170 breaks `npm test` — an AFK iteration cannot complete this issue without human approval of the expectation change.

**Question:** How should we resolve the **E5** (`preserve`) conflict for the Personal Backup restore button label?

**Options:**
1. **(Recommended)** In `docs/expectations.md`, update **E5** to `may-change` (or update line 170 of `src/components/__tests__/SettingsView.characterization.test.tsx` directly as the human / note that the destructive Data tab button label changes to `"Restore backup…"`), then flip `issues/033-rename-personal-backup-restore-button.md` back to `Type: AFK` so the loop completes the rename and regression tests.
2. Keep the button label as `"Import data…"` to preserve **E5** verbatim and close `033` as won't-do.

**Recommended answer:** Option 1 — allow the `"Restore backup…"` label change on **E5** (either by updating line 170 in `SettingsView.characterization.test.tsx` or setting `E5` to `may-change` with a note, then flipping `033` back to `AFK`).

**Decision (2026-12-21, `/qa-plan`):** Approved Option 1. `E5` in `docs/expectations.md` has been updated to `may-change` and this issue is flipped back to `AFK`. Proceed with renaming `"Import data…"` → `"Restore backup…"` and updating `SettingsView.characterization.test.tsx` accordingly.
