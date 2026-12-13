# 032: Simplify per-resource browser dropdown to a single Default option

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** `issues/done/025-global-default-browser-and-fallback-notice.md`

## What to build

Simplify the per-resource browser selector in `ResourcesPanel` so users never see two competing default choices ("Global default" and "System default") on a link:

- **Per-resource browser dropdown (`ResourcesPanel`):** Offer a single default choice (`"default"`), labelled `"Default (<current global browser>)"` (e.g., `"Default (System default)"` or `"Default (Chrome)"`), followed only by the platform's specific browsers (`Chrome`, `Edge`, `Firefox`, and `Safari` on macOS). Remove `"system"` from the per-resource dropdown options.
- **Settings → General → Default Browser (`GeneralSettingsTab`):** Unchanged — continues to offer `"System default"` plus the platform's specific browsers (`Chrome`, `Edge`, `Firefox`, and `Safari` on macOS), which is what every resource set to `"default"` follows.
- **Backward compatibility:** Keep `"system"` accepted by the backend (`platform`, `browser_resolver`) so existing databases, backups, and `platform_contract` / `commands_contract` tests remain unbroken. If a resource loaded in the editor has a previously saved `"system"` value, treat/display it cleanly (or normalize to `"default"` on save) without offering `"system"` as a choice for new or other resources.
- **Profile field behavior:** Unchanged — still hidden (without deleting stored profile values) whenever `"default"` (or `"system"`) is selected, and shown for explicit Chromium/Firefox browsers.

This refines User Stories 15–17 based on real-desktop UX review during v0.7.0 development.

## Acceptance criteria

- [ ] Per-resource browser dropdown in `ResourcesPanel` (both new-link composer and inline resource editor) offers only `"default"` (labelled `"Default (<current global browser>)"`) plus the platform's specific browsers — `"System default"` is not offered as a second default option
- [ ] Settings → General → Default Browser continues to offer `"System default"` alongside the platform's specific browsers and persists `default_browser` as before
- [ ] Changing Settings → General → Default Browser immediately updates the `"Default (<current global browser>)"` label in `ResourcesPanel` and governs all links on `"default"`
- [ ] Backend `browser_resolver` and `platform` contracts stay green and backward-compatible with `"system"`
- [ ] Vitest/RTL tests in `src/components/ResourcesPanel.test.tsx` (and any related label tests) are updated and pass, verifying the single default option, dynamic label, absence of a separate `"System default"` option, and preserved profile-hiding behavior
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(032)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(032)` comment, where 032 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- Refines User story 15: As an Orion user, I want a link's browser dropdown to show a single "Default (<current global browser>)" option instead of separate "Global default" and "System default" options, so that browser selection is clear and unambiguous.
- Preserves User stories 10–14, 16, 18–25.
