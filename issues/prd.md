# Orion v0.7.0 — Quick Access, Browser Control & Workspace Sharing

## Problem Statement

I use Orion as a curated resource hub: around a dozen workspaces (coding projects, learning guitar from YouTube courses, books, Reddit threads, local files and folders), each holding about ten items. Three things get in my way today.

1. **Getting to the dashboard is clumsy.** The global Spotlight shortcut opens Quick Search, but there is no instant way to open the main Orion window from it. I have to find the tray icon or type a workspace name, which is the opposite of "quick access".
2. **Browser choice is per-resource only.** Every link has its own browser preference, which defaults to the OS default browser. If I want all my links to open in Chrome (or Edge, or Firefox) I have to set it on every resource one by one. There is no app-wide default.
3. **I cannot share a workspace with another person.** The only export is a full personal backup, and restoring it wipes the recipient's entire setup. A full backup also carries everything personal: environment-variable secrets, absolute local paths that reveal my OS username and folder layout, browser profile names, my task progress and my timer history. There is no way to hand a friend my "Learn Guitar" hub, or a project's link collection, without leaking all of that and destroying their data.

## Solution

- **Spotlight quick-open.** Pressing Enter while the Spotlight input is empty (whitespace counts as empty) opens and focuses the main Orion window and hides Spotlight. This works whether the main window is hidden in the tray, minimized or already visible. Spotlight otherwise looks exactly as it does today, except for one extra hint line beneath the existing filter tip that says Enter on an empty search opens Orion. No new hotkey, no button, no recents list.
- **Global Default Browser.** Settings → General gets a Default Browser choice: System default, Chrome, Edge or Firefox, plus Safari on macOS. A link whose own browser is "Global default (Chrome)" follows this setting. A link can still name a specific browser, or explicitly choose "System default", to override it. The global setting only governs web (http/https) links; local `file://` links keep opening in whatever app the OS associates with the file. If the globally chosen browser is not installed, Orion opens the link in the OS default and tells me once, pointing to Settings.
- **Workspace sharing, separate from personal backup.** Settings → Data is split into two clearly labelled sections.
  - **Personal Backup** is unchanged: export everything, encrypted by default, and Restore replaces everything.
  - **Share Workspaces** has *Export selected…* and *Import shared pack…*. Each workspace header also has a *Share workspace…* action that opens the export dialog with that workspace pre-selected.
- **Exporting a pack.** A pack is a distinct `.orionpack` file containing only the chosen workspaces, and it is privacy-safe by default:
  - Env vars are exported as key names only; values are never written.
  - Timer history is never included. Tasks are off by default and, if included, arrive unchecked.
  - Browser preferences are reset and browser profile names are dropped.
  - Local folders and files become *portable stubs*: the item's title and file/folder name only, never the full path.
  - Before export, Orion warns me (without changing anything) if a script contains my home path or one of my real secret values.
  - A pack can optionally be password-encrypted.
- **Importing a pack.** Import is additive and never destructive. A preview lists every workspace in the pack and how many scripts it contains, and flags name conflicts. For each conflict I choose *Merge missing items* (the default), *Import as copy* or *Skip*. Merging only adds what is missing; my existing data always wins. Imported local items show as **Unlinked**, dimmed like scripts from another OS, with a *Link local path…* action to point them at a folder or file on my machine.

## User Stories

### Spotlight quick-open

1. As an Orion user, I want to press Enter in an empty Spotlight to open the main window, so that I can reach my dashboard with the shortcut I already know.
2. As an Orion user whose main window is hidden in the tray, I want empty-Enter to show and focus it, so that I never have to hunt for the tray icon.
3. As an Orion user whose main window is minimized, I want empty-Enter to restore and focus it, so that the behaviour is the same in every window state.
4. As an Orion user whose main window is already visible behind other apps, I want empty-Enter to bring it to the front, so that it is actually usable.
5. As an Orion user, I want Spotlight to hide once the main window opens, so that the two don't overlap.
6. As an Orion user who typed only spaces, I want Enter to still open Orion, so that stray whitespace doesn't break the shortcut.
7. As an Orion user who typed a bare scope filter such as "/ws ", I want Enter to do nothing, so that a half-typed search never unexpectedly switches windows.
8. As an Orion user, I want a short hint below the filter tip explaining empty-Enter, so that I discover the feature without documentation.
9. As an Orion user, I want Spotlight's search, results, arrow navigation and Escape to behave exactly as before, so that the new feature costs me nothing.

### Global default browser

10. As an Orion user, I want a Default Browser setting in Settings → General, so that I can choose once which browser opens my links.
11. As a Windows user, I want the choices System default, Chrome, Edge and Firefox, so that I only see browsers Orion can launch here.
12. As a macOS user, I want Safari offered as well, so that I can pick the native browser.
13. As a new or upgrading user, I want the setting to start at System default, so that nothing changes until I choose.
14. As an Orion user, I want every link set to the global default to follow the setting immediately, so that changing browsers is one action.
15. As an Orion user, I want a link's browser dropdown to read "Global default (Chrome)", showing the current global browser, so that I know where the link will open.
16. As an Orion user, I want to pick a specific browser on a link, so that one resource can override the global default.
17. As an Orion user, I want an explicit "System default" option on a link, so that it always opens in my OS default browser whatever the global setting says.
18. As an Orion user, I want local `file://` links on the global default to keep opening in their OS-associated app, so that a PDF doesn't suddenly open in Chrome.
19. As an Orion user, I want a `file://` link with an explicitly chosen browser to still open in that browser, so that my deliberate choice is honoured.
20. As an Orion user whose global browser isn't installed, I want the link to open in the OS default, with a one-time notice pointing to Settings → General, so that the link still opens and I learn why.
21. As an Orion user who explicitly picked an uninstalled browser on a single link, I want the existing "not found" error, so that a deliberate per-link choice isn't silently ignored.
22. As an Orion user, I want browser profiles to apply only to links that name a browser explicitly, so that profiles are never applied to the wrong browser.
23. As an Orion user, I want the profile field hidden, but not deleted, while a link is on the global default, so that switching back restores my profile.
24. As an Orion user moving between Windows and macOS, I want a link set to Safari to fall back gracefully on Windows and keep its stored preference, so that cross-platform setups keep working.
25. As an Orion user running an older Orion build against newer data, I want an unknown "System default" value to be treated as the default browser, so that nothing breaks.

### Backup vs share UX

26. As an Orion user, I want Settings → Data split into a "Personal Backup" section and a "Share Workspaces" section, so that I never confuse a destructive restore with an additive import.
27. As an Orion user, I want separate Restore and Import-shared-pack buttons, so that I cannot wipe my setup by accident.
28. As an Orion user, I want a "Share workspace…" action in each workspace header, so that I can share the one I'm looking at without a detour through Settings.
29. As an Orion user who picks a pack in Restore, I want it refused with guidance to use Import shared pack, so that a partial file never replaces my whole database.
30. As an Orion user who picks one of my own full backups in Import shared pack, I want its workspaces offered for additive import with my env values intact, so that I can merge setups between my own machines.
31. As someone who still runs v0.6, I want opening a pack with Restore to fail with an error rather than wiping my data, so that a newer file format can never destroy an older install.

### Exporting a pack

32. As an Orion user, I want to choose one or several workspaces to export, so that I can share exactly the curated set I mean.
33. As an Orion user, I want the scripts checkbox on by default, so that project packs keep their automation.
34. As an Orion user, I want the env-var-keys checkbox on by default, exporting names but never values, so that the recipient knows what the scripts expect without my secrets leaking.
35. As an Orion user, I want the tasks checkbox off by default, so that my personal to-do progress doesn't leak.
36. As an Orion user who includes tasks, I want them exported unchecked, so that the recipient gets a fresh checklist.
37. As an Orion user, I want timer logs and totals never exported, so that my study habits stay private.
38. As an Orion user, I want global (workspace-less) scripts left out, so that a pack contains only what belongs to the chosen workspaces.
39. As an Orion user, I want browser preferences reset and profile names dropped, so that identity-revealing profile names never leave my machine and the recipient's own default browser applies.
40. As an Orion user, I want local paths exported as portable stubs (title plus file/folder name) by default, so that my username and folder layout stay private.
41. As an Orion user moving a pack between my own machines, I want an option to include full local paths, so that the items work immediately.
42. As an Orion user, I want an option to exclude local items entirely, so that a pack contains web links only.
43. As an Orion user, I want a non-blocking warning listing scripts that contain my home path, username or a current env var value, so that I can catch hard-coded secrets before sharing.
44. As an Orion user, I want scripts exported exactly as written even when they trigger a warning, so that Orion never rewrites my code.
45. As an Orion user, I want an optional "Encrypt with password" checkbox, so that I can share sensitive packs over untrusted channels.
46. As an Orion user, I want the save dialog to suggest a sensible `.orionpack` file name based on the selection, so that the file is easy to recognise.
47. As an Orion user who cancels the save dialog, I want nothing written and no work done, so that cancelling is free.
48. As an Orion user, I want a failed export (bad password, write error) to leave any existing file untouched, so that errors never corrupt files.

### Importing a pack

49. As a recipient, I want to open a `.orionpack` (or `.json`) file through Import shared pack, so that I can add a shared workspace to my setup.
50. As a recipient of an encrypted pack, I want to be asked for the password up front, so that I'm not shown a cryptic failure first.
51. As a recipient who enters a wrong password or picks a corrupt file, I want a clear error and my data untouched, so that importing is always safe.
52. As a recipient, I want a preview listing every workspace in the pack with a checkbox (all checked), so that I can import only some of them.
53. As a recipient, I want each workspace's name to be checked against mine (ignoring case and surrounding spaces), so that duplicates are flagged before anything changes.
54. As a recipient with a name conflict, I want to choose Merge missing items, Import as copy or Skip for that workspace, so that I control how my data is affected.
55. As a recipient, I want Merge to be the default conflict action, so that re-importing an updated pack just adds the new items.
56. As a recipient importing many conflicting workspaces, I want an "apply to all conflicts" shortcut, so that I don't set each row by hand.
57. As a recipient who chooses Import as copy, I want the copy named with a numeric suffix such as "Learn Guitar (2)", so that both workspaces stay distinguishable.
58. As a recipient, I want a notice saying the pack contains N scripts, with their titles and types, so that I review code from someone else before running it.
59. As a recipient, I want imported scripts never to run automatically, so that a pack cannot execute code on import.
60. As a recipient, I want scripts for another OS stored verbatim and shown as inert with a reason, so that cross-platform packs behave like cross-platform backups.
61. As a recipient, I want every item in the pack validated with the same rules as manual entry, so that a malicious pack cannot slip in a javascript: URL or oversized data.
62. As a recipient, I want invalid individual items skipped and reported while the rest imports, so that one bad row doesn't block the whole pack.
63. As a recipient, I want structurally invalid files (bad JSON, unknown format, unsupported pack version, too large) rejected outright, so that garbage never reaches my database.
64. As a recipient, I want the import to happen all-or-nothing in a single step, so that an error or a cancel never leaves a half-imported state.
65. As a recipient, I want every imported row to receive fresh identifiers, so that a pack can never overwrite or collide with my existing data, even when imported twice.
66. As a recipient merging into an existing workspace, I want links and folders that already exist (same type and target) skipped, so that I don't get duplicates.
67. As a recipient merging, I want scripts with the same title and type skipped even if their content differs, so that my version always wins.
68. As a recipient merging, I want existing env var keys to keep my values, and new keys added empty, so that my secrets are never overwritten.
69. As a recipient merging, I want tasks with the same title skipped, so that my checklist doesn't double up.
70. As a recipient merging, I want my workspace's colour and icon left alone, so that merging doesn't restyle my setup.
71. As a recipient, I want merged items appended after my existing items, so that my ordering is preserved.
72. As a recipient, I want a summary showing items added versus skipped (with reasons) and how many variables need values, so that I know exactly what changed.
73. As a recipient, I want new workspaces appended to the bottom of the sidebar, with the first imported or merged one selected, so that I can see the result immediately.
74. As a recipient with semantic search enabled, I want imported items indexed in the background, so that they show up in AI search without a manual re-index.
75. As a recipient, I want env vars with empty values marked "Empty" in the variables editor, so that I know which ones to fill in.

### Unlinked local items

76. As a recipient, I want portable stubs shown as dimmed rows with an "Unlinked" badge and an explanatory tooltip, so that I understand they came without a local path.
77. As a recipient, I want launching an unlinked item to be disabled, so that I never get a confusing "does not exist" error.
78. As a recipient, I want a "Link local path…" action that opens a native folder or file picker, so that I can attach the item to my own copy in one step.
79. As a recipient who links a path, I want the item to become a normal launchable resource immediately, so that relinking feels finished.
80. As a recipient, I want unlinked items to appear in Spotlight and open their workspace when chosen, so that I can find and fix them from search.
81. As an Orion user who restored a Windows backup on macOS (or the reverse), I want items whose paths aren't valid on this OS to show as Unlinked too, so that cross-platform restores get the same clear treatment.
82. As a recipient merging into a workspace, I want a stub skipped when the workspace already has the same kind of item with the same file/folder name, so that relinked items aren't duplicated by a later re-import.

## Implementation Decisions

### Modules

**Browser Resolver (new, deep, pure).**
- **Input:** the resource's stored browser preference, its profile name, the link's URL scheme, the global default browser setting, and the set of browsers this platform can launch.
- **Output:** a launch decision: either "OS default handler" or "named browser with optional profile". It also says whether the decision was a fallback from an unavailable global browser.
- **Hides:** the full resolution hierarchy.
  - An explicit resource browser wins.
  - A resource value of `system` means the OS default.
  - A resource value of `default` means the global setting, but only for http(s); `file://` uses the OS handler.
  - A browser this platform can't launch falls back to the OS default.
  - A profile is honoured only for an explicit resource browser.
- **Wiring:** the launch command calls the resolver.
  - If launching the named browser fails with "not found" and the browser came from the global setting, the launcher retries with the OS default. It then emits a one-time notice event to the frontend; "one-time" means once per app session per browser.
  - If the browser was the resource's own explicit choice, the existing error is returned unchanged.

**Path Portability (new, deep, pure).**
- **Inputs and outputs:**
  - Given a resource and an export mode (portable stub / full path / exclude), it returns the resource to export, or nothing.
  - Given a resource type and a stored target, it answers whether the resource is *unlinked* on this OS.
- **What counts as local:** folders, and links whose target is a `file://` URL.
- **Stub form:**
  - A folder stub's target is the bare folder name.
  - A file-link stub's target is the scheme prefix `file:` followed by the bare file name.
  - Neither keeps any directory components, drive letter or username.
- **Unlinked rule:**
  - A folder is unlinked when its target is not an absolute native path on the current OS.
  - A `file:` link is unlinked when it is not an absolute file URL for the current OS.
  - This reuses the existing platform check for absolute native paths.

**Script Secret Scanner (new, deep, pure).**
- **Input:** the scripts selected for export, the current user's home directory and username, and the current values of the selected workspaces' env vars.
- **Output:** per-script warnings saying which category matched (home path, username, env value) and, for env values, which key. The secret itself is never echoed.
- **Rules:**
  - Empty or very short env values (under 4 characters) are ignored to avoid noise.
  - Matching is case-insensitive for paths and usernames, and exact for env values.
  - Scripts are never modified.

**Pack Codec (new, deep).**
- **Build:** given a database connection, a selection of workspace IDs and export options (include scripts, include env keys, include tasks, local-path mode, optional password), it produces the pack text.
- **Classify:** given raw file text and an optional password, it classifies the file as encrypted (password needed), full backup, workspace pack or invalid, and parses it.
- **Pack schema (camelCase JSON):**
  - A marker field `orionExport` with the value `workspace-pack`.
  - `packVersion` = 1, plus `exportedAt`, `appVersion` and `sourceOs`.
  - Arrays: `workspaces`, `resources`, `automationScripts`, `tasks` and `envVarKeys`. An env var key entry carries only a workspace reference and a key name; it has no value field.
  - It deliberately has **no top-level `version` field**. The full-backup parser requires one, so v0.6 Restore fails to parse a pack instead of replacing data.
- **Encryption:** reuses the existing AES-256-GCM/Argon2id envelope unchanged. The existing inspect command already detects it.
- **Limits:** the same size limits as backups.
- **Content rules applied at build time:**
  - Env values are omitted.
  - Tasks are included only when opted in, always uncompleted.
  - Timer logs are never included, and neither are global scripts.
  - Browser preference is reset to `default` and profile names are omitted.
  - Workspace timer-reset markers are dropped.
  - Local paths are transformed by Path Portability.
- **Classify rules:**
  - Pack wins if the marker is present.
  - Otherwise a file with a backup `version` of 1 or 2 is a full backup.
  - Anything else is invalid.
  - An unsupported `packVersion` is invalid with a clear message.

**Import Planner (new, deep, pure over an in-memory snapshot).**
- **Input:** the parsed pack (or a full backup converted into the same shape, with env values retained), a snapshot of the recipient's relevant existing state, and the user's per-workspace choices (include or not; for conflicts: merge, copy or skip).
- **Output:** the preview model (pack workspaces, their conflict status, item counts and the script list) and an import plan: rows to insert with freshly minted IDs and computed sort orders, plus skipped rows with reasons.
- **Rules:**
  - Workspace identity is the name, trimmed and compared case-insensitively.
  - A copy gets the lowest free numeric suffix, as in "Name (2)" or "Name (3)".
  - Merge is additive and existing always wins:
    - **Resources:** dedupe on type plus normalized target, using the same normalization as the existing find-by-target lookup. Stubs dedupe on type plus bare name.
    - **Scripts:** dedupe on title plus type, case-insensitive.
    - **Env vars:** dedupe on key; new keys are inserted with an empty value.
    - **Tasks:** dedupe on title, case-insensitive.
  - Workspace colour and icon are untouched on merge.
  - Inserted items are appended after the current maximum sort order of their workspace. New workspaces are appended after the current maximum workspace sort order.
- **Validation:** every incoming row is validated with the same rules as the create paths (link schemes http/https/file plus stub forms, field length limits, non-empty titles). Failing rows become skipped entries with a reason. Unknown script types are kept verbatim, matching the existing permissive import.
- **Apply step:** a thin layer that executes the plan inside a single SQLite transaction, then returns a summary. It covers counts added and skipped per kind, skip reasons, unrunnable scripts using the existing summary convention, the number of env vars that need values, and the ID of the first imported or merged workspace.

**Full-backup Restore (modified).** Restore classifies the file with the Pack Codec first and refuses a pack with a message directing the user to Import shared pack. Otherwise its behaviour and contract are unchanged.

**Search (modified).** Keyword and semantic search results for unlinked resources return the existing open-workspace action, targeting the resource's workspace, instead of the launch action.

**Background indexing (modified).** After a successful pack import with semantic search enabled, imported workspaces, resources and scripts are queued for embedding in the background, without blocking the import response.

### New IPC commands

All new commands use camelCase JSON, and file dialogs and file writes stay in Rust. The 44 existing commands keep their exact contracts.

- **Export pack to file:** takes the selected workspace IDs, the export options and an optional password. It opens the native save dialog with a suggested `.orionpack` name and writes the file. It returns the saved path, or nothing if cancelled; no database read or key derivation happens on cancel. The pack is fully built before the destination is touched.
- **Scan pack export:** takes the selected workspace IDs and whether scripts are included. It returns Script Secret Scanner warnings for display in the export dialog.
- **Preview workspace pack:** takes the file text and an optional password. It returns the file kind and the preview model, or a "needs password" or error result. It never writes anything.
- **Import workspace pack:** takes the file text, an optional password and the per-workspace choices. It runs the planner and the apply step, and returns the import summary.
- **Link resource local path:** takes a resource ID. It opens the native folder or file picker (chosen by resource type) parented to the main window, normalizes the path through the existing resource update path, and returns the updated resource, or nothing if cancelled.
- The global default browser is stored through the existing settings commands under the key `default_browser`, with values `system`, `chrome`, `edge`, `firefox` and, on macOS, `safari`. A missing key means `system`.

### Schema and data decisions

- **No SQLite schema migration**; the schema version stays the same.
- The storable browser-preference set gains `system`. The per-platform offered set gains `system` too. `default` is reinterpreted as "follow the global setting".
- The global setting lives in app settings, which are not part of backups, so it never crosses platforms.
- The full backup format (plaintext v1/v2 and encrypted v1) is untouched.

### Frontend

- **Spotlight:** Enter with a trimmed-empty input calls the existing show-main command and hides Spotlight. A bare scope prefix doesn't count as empty. There is one new hint line under the existing tip, and nothing else changes visually.
- **Settings → General:** a Default Browser select whose options come from platform info.
- **Resource editor:** the browser dropdown shows "Global default (\<current global browser\>)" for the `default` value, "System default" for `system`, then the specific browsers. The profile field is shown only for an explicit browser.
- **Notice:** a one-time toast for the global-browser fallback event.
- **Settings → Data:** split into a Personal Backup section (existing behaviour) and a Share Workspaces section (Export selected…, Import shared pack…).
- **Share Export dialog:**
  - A workspace multi-select.
  - Checkboxes: Scripts (on), Env var keys (on), Tasks (off).
  - A local-paths radio: Portable stubs (default), Include full paths, Exclude local items.
  - An "Encrypt with password" toggle that reuses the existing password dialog pattern.
  - Inline secret-scan warnings, refreshed when the selection or the scripts option changes.
  - It can open with a pre-selected workspace.
- **Import Preview dialog:**
  - Asks for the password if needed.
  - Lists workspaces with checkboxes, plus conflict dropdowns and "apply to all conflicts".
  - Shows a scripts-review notice with an expandable list.
  - On confirm, shows the summary, then selects the first imported or merged workspace.
- **Workspace header:** a share icon that opens the Share Export dialog pre-selected.
- **Resources panel:** unlinked rows are dimmed, with an "Unlinked" badge and a tooltip, launch disabled, and a "Link local path…" action, mirroring the inert-script visual pattern.
- **Env vars editor:** an "Empty" badge on keys with empty values.

## Testing Decisions

- **What makes a good test:** tests exercise only a module's external interface (inputs to outputs, or command to observable database state), never internal helpers or private structure. Deep modules are tested as pure functions so the tests survive internal refactors. Contract tests pin the JSON shapes and command exports the frontend depends on.
- **Modules under test:** all of them.
  - **Browser Resolver** (Rust unit tests):
    - Every cell of the hierarchy: explicit browser, `system`, `default` with each global value, and http(s) versus `file://`.
    - Unavailable platform browser fallback, and that the fallback flag is set only for a global-sourced browser.
    - That profiles apply only with an explicit browser.
    - The platform contract additionally asserts that the offered sets are subsets of the storable set, including `system`.
  - **Path Portability** (Rust unit tests): stub generation strips directories, drive letters and usernames for Windows and macOS path shapes; exclude and full modes; the unlinked rule for stubs, foreign-OS absolute paths and valid native paths. Path-shape assertions are gated per host, following the existing convention.
  - **Script Secret Scanner** (Rust unit tests): matches on home path, username and env values; the short-value ignore threshold; no secret echoed in output; scripts unchanged.
  - **Pack Codec** (contract tests in the style of the existing backup contract tests):
    - Pack shape and camelCase keys.
    - Env values absent, tasks reset or omitted, timers and global scripts absent, browser preferences and profiles reset.
    - The **v0.6-safety guarantee**: a pack fed to the existing full-backup parser and import fails without touching the database.
    - An encrypted round-trip and wrong-password rejection, plus classification of plaintext v1/v2 backups, encrypted fixtures, packs, unknown pack versions and oversize input.
  - **Import Planner and apply** (Rust tests against an in-memory database):
    - Add, merge, copy (suffix selection) and skip.
    - Each deduplication key, existing-wins for env values, appended sort orders and fresh IDs (importing the same pack twice).
    - Invalid-row skipping with reasons, rejection of structurally invalid files.
    - Atomic rollback on a forced failure.
    - A full backup imported additively with env values retained.
    - The summary counts.
  - **IPC contracts** (extending the existing commands contract test):
    - camelCase shapes for the new commands' inputs and outputs.
    - The pinned command count updated from 44 to include the new commands, with every existing command still exported unchanged.
    - Restore refusing a pack.
    - Search returning the open-workspace action for unlinked resources.
  - **Security configuration:** the existing capability test continues to assert no wildcard frontend filesystem write grants. Pack saving is covered like backup saving: plain and encrypted writes succeed, and the destination is untouched on error.
  - **Frontend** (Vitest and React Testing Library):
    - Spotlight: empty and whitespace Enter call show-main and hide; a scope prefix does nothing; existing navigation is unaffected.
    - The Default Browser select persists the setting.
    - The resource dropdown relabels and hides the profile field.
    - The Data tab shows two sections with separate import buttons.
    - Share Export dialog defaults, pre-selection and warning display.
    - Import Preview conflict defaults, apply-to-all and the scripts notice.
    - Unlinked row rendering and the relink action.
    - The Empty badge in the env vars editor.
- **Prior art to follow:**
  - The Rust integration contract tests for backups, commands, the database, the platform and security configuration, including the encrypted backup fixture.
  - Unit tests colocated in the backend modules (the platform module's type and label tests, the resource validation tests).
  - Frontend characterization tests for the settings view and the timer.
  - Component tests for the export password dialog, the env vars modal, the sidebar and resource suggestions.
  - Utility tests for paths and platform.

## Out of Scope

- Automatic detection of installed browsers by scanning the OS registry or LaunchServices.
- Browser profile switching or discovery beyond the existing per-resource profile name.
- A new global hotkey, or a clickable "Open Orion" button in Spotlight.
- A recent-workspaces list in the empty Spotlight state.
- Sharing global (workspace-less) scripts.
- Exporting timer logs or totals in packs.
- Exporting env var values in packs under any option.
- Any cloud, link-based or network sharing; packs are files the user moves themselves.
- Rewriting, translating or redacting script content.
- Changes to the full backup format or Restore semantics beyond refusing packs.
- An SQLite schema migration.
- Updating existing items in place during merge (merge only adds).
- Linux support.

## Further Notes

- Invariants preserved:
  - Local-first, offline, no accounts, no telemetry.
  - Strict CSP.
  - All file dialogs and writes stay in Rust, with no frontend filesystem write grants.
  - Shell-free Windows launches.
  - Backward-compatible, cross-platform backups.
  - Scripts stored verbatim and inert with a reason.
  - Env values masked by default.
  - Existing IPC contracts unchanged.
- **Behaviour change to communicate in release notes:** a link's "Default" browser now means "follow the global setting". Because the global setting defaults to System default, nothing changes for anyone until they pick a global browser.
- **Behaviour change:** folder resources from a cross-OS full restore whose paths aren't valid on this OS now show as Unlinked rather than failing at launch.
- The one-time fallback notice is once per app session per browser. If it proves noisy, persisting the dismissal is a possible follow-up.
- Suggested pack file name: a slug of the single workspace's name, or a generic "orion-workspaces" name for multi-select, with the `.orionpack` extension.
- No open questions remain from the interview.
