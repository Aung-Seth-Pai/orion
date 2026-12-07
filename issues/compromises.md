# Compromises register

Every choice made for speed that isn't the intended final design: hard-coded values, interim design, architecture, stack and module choices, skipped concerns, and provisional decisions.
Compromises that live in code are marked with a `COMPROMISE(NNN)` comment, where NNN is the issue that introduced them.
When you make a compromise, add a row. When you resolve one, remove its code markers and update its Status.

| Kind | Interim choice | Intended design | Where | Why | Introduced by | Resolved by | Status |
|---|---|---|---|---|---|---|---|
| skipped | Real-desktop visual rendering and Web Audio Pomodoro beep under the new strict CSP are not verified by automated headless tests | Verified on real desktop across all 3 windows and 4 themes during QA walkthrough | `src-tauri/tauri.conf.json`, `src/utils/notify.ts` | Headless Vitest/jsdom cannot test real WebView2/WebKit CSP enforcement or real audio playback | `005-harden-csp-and-rust-backup-save.md` | `014-refresh-map-verify-budgets-and-desktop-qa.md` | resolved |
| module | `commands/mod.rs` holds both re-exports of extracted domain modules and the remaining unmoved legacy commands | Thin `commands/mod.rs` facade delegating cleanly to 6 cohesive deep domain modules | `src-tauri/src/commands/mod.rs` | Allows splitting the 4,878-line monolith one domain PR at a time while keeping every build green | `007-extract-commands-facade-and-workspaces-domain.md` | `011-extract-timers-backup-settings-and-finish-commands-split.md` | resolved |
| module | `SettingsView.tsx` hosts extracted General and AI Search tabs alongside inline Data tab state and dialogs | Thin `SettingsView.tsx` tab shell delegating to 3 self-contained tab components (`General`, `AI Search`, `Data`) | `src/components/SettingsView.tsx` | Keeps the Settings refactor incremental and avoids colliding with the Phase 2 backup-save API change | `012-extract-settings-controls-general-and-ai-tabs.md` | `013-extract-settings-data-tab-and-finalize-shell.md` | resolved |
