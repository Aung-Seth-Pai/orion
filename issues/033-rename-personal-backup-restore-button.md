# 033: Rename Personal Backup destructive button to Restore backup

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

Under Settings → Data → **Personal Backup**, the destructive full-backup restore button currently reads `"Import data…"` (`src/components/settings/DataSettingsTab.tsx`). That wording sits right above `"Import shared pack…"` in the **Share Workspaces** section and makes it too easy to confuse a destructive full-database restore with an additive shared-pack import (PRD US27).

Rename the Personal Backup destructive restore button (and its card heading/copy where it says "Import data") to clearly use **"Restore backup…"** so the destructive action is unmistakably distinct from **"Import shared pack…"**. Keep all existing restore behavior, confirmation dialog, encrypted retry flow, and pack-refusal guard unchanged.

## Acceptance criteria

- [ ] Under Settings → Data → **Personal Backup**, the destructive restore button reads `"Restore backup…"` instead of `"Import data…"`
- [ ] Under Settings → Data → **Share Workspaces**, the additive import button remains `"Import shared pack…"`
- [ ] Regression tests in `src/components/settings/DataSettingsTab.test.tsx` and `src/components/__tests__/SettingsView.characterization.test.tsx` verify the `"Restore backup…"` button label (failing before the fix) and confirm the full restore flow still works end to end
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(033)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(033)` comment, where 033 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 26: As an Orion user, I want Settings → Data split into a "Personal Backup" section and a "Share Workspaces" section, so that I never confuse a destructive restore with an additive import.
- User story 27: As an Orion user, I want separate Restore and Import-shared-pack buttons, so that I cannot wipe my setup by accident.
