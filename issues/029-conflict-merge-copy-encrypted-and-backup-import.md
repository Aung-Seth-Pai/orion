# 029: Conflict merge/copy, encrypted pack import, and additive full-backup import

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** `issues/027-script-secret-scanner-and-pack-encryption.md`
  `issues/028-additive-pack-import-and-restore-guard.md`

## What to build

Complete the additive import engine and Import Preview UI with full conflict resolution (`merge` and `copy`), encrypted pack unsealing, and additive import of personal full backups.

- **Merge mode (default for conflicts):** Existing data always wins, workspace colour and icon are untouched, and newly added items are appended after the workspace's current maximum sort order:
  - **Resources:** dedupe on type plus normalized target (same normalization as `find_resource_by_target`); portable stubs dedupe on type plus bare file/folder name so relinked items are not duplicated on re-import.
  - **Scripts:** dedupe on title plus type (case-insensitive), keeping existing content.
  - **Env vars:** dedupe on key; existing keys keep their values and new keys are added with empty values (or retained values when importing a full backup).
  - **Tasks:** dedupe on title (case-insensitive).
- **Copy mode:** Assign the lowest free numeric suffix (e.g., `"Learn Guitar (2)"`, `"Learn Guitar (3)"`) so both workspaces remain distinguishable.
- **Encrypted pack import:** Unseal encrypted `.orionpack` and encrypted full-backup files in `preview_workspace_pack` / `import_workspace_pack` using the existing AES-256-GCM/Argon2id envelope, prompting the user for the password up front in the Import Preview dialog and returning a clear error without touching the database on wrong password.
- **Additive full-backup import:** Convert plaintext or encrypted full backups (v1/v2) into the Import Planner's input shape with env var values retained so users can merge workspaces between their own machines.
- **Frontend (Import Preview dialog):** Add up-front password prompt when needed, per-conflict action dropdown (*Merge missing items* default, *Import as copy*, *Skip*), and an "Apply to all conflicts" shortcut. Ensure selecting the first imported or merged workspace works for all modes.

See `issues/prd.md` sections **User Stories (30, 50, 54–57, 66–71, 82)**, **Implementation Decisions (Pack Codec, Import Planner, Frontend)**, and **Testing Decisions**.

## Acceptance criteria

- [ ] Import Planner supports `merge` (default), `copy` (lowest free numeric suffix), and `skip` for conflicting workspaces
- [ ] Merge deduplicates resources (normalized target and stub bare-name matching against relinked items), scripts (title + type case-insensitive), env vars (key, preserving existing values), and tasks (title case-insensitive), leaves workspace colour/icon untouched, and appends items after existing sort orders
- [ ] Encrypted `.orionpack` and encrypted full-backup files prompt for a password up front in Import Preview, succeed with the right password, and report a clear error leaving data untouched on wrong password
- [ ] Full backups imported through Import shared pack offer their workspaces additively with env var values retained
- [ ] Import Preview dialog defaults conflicts to *Merge missing items*, provides *Import as copy* and *Skip*, and includes an "Apply to all conflicts" shortcut
- [ ] Rust tests against an in-memory DB and Vitest/RTL frontend tests cover merge deduplication (all 4 kinds + stub dedupe), copy suffixing, encrypted import/wrong-password rejection, additive full-backup import with env values retained, and Import Preview conflict controls
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(029)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(029)` comment, where 029 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [ ] [skipped] Encrypted pack password prompt in Import Preview → up-front password prompt and unsealing (from `issues/028-additive-pack-import-and-restore-guard.md`)
- [ ] [skipped] Conflict resolution modes (`merge`, `copy`, and "apply to all conflicts") — conflicts only offer Skip → full merge/copy/skip and apply-to-all (from `issues/028-additive-pack-import-and-restore-guard.md`)
- [ ] [skipped] Additive import of full personal backups with env values retained → full backups supported additively in Import shared pack (from `issues/028-additive-pack-import-and-restore-guard.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 30: As an Orion user who picks one of my own full backups in Import shared pack, I want its workspaces offered for additive import with my env values intact, so that I can merge setups between my own machines.
- User story 50: As a recipient of an encrypted pack, I want to be asked for the password up front, so that I'm not shown a cryptic failure first.
- User story 54: As a recipient with a name conflict, I want to choose Merge missing items, Import as copy or Skip for that workspace, so that I control how my data is affected.
- User story 55: As a recipient, I want Merge to be the default conflict action, so that re-importing an updated pack just adds the new items.
- User story 56: As a recipient importing many conflicting workspaces, I want an "apply to all conflicts" shortcut, so that I don't set each row by hand.
- User story 57: As a recipient who chooses Import as copy, I want the copy named with a numeric suffix such as "Learn Guitar (2)", so that both workspaces stay distinguishable.
- User story 66: As a recipient merging into an existing workspace, I want links and folders that already exist (same type and target) skipped, so that I don't get duplicates.
- User story 67: As a recipient merging, I want scripts with the same title and type skipped even if their content differs, so that my version always wins.
- User story 68: As a recipient merging, I want existing env var keys to keep my values, and new keys added empty, so that my secrets are never overwritten.
- User story 69: As a recipient merging, I want tasks with the same title skipped, so that my checklist doesn't double up.
- User story 70: As a recipient merging, I want my workspace's colour and icon left alone, so that merging doesn't restyle my setup.
- User story 71: As a recipient, I want merged items appended after my existing items, so that my ordering is preserved.
- User story 82: As a recipient merging into a workspace, I want a stub skipped when the workspace already has the same kind of item with the same file/folder name, so that relinked items aren't duplicated by a later re-import.
