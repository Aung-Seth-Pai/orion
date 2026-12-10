# 025: Global default browser setting, resolver, resource editor, and fallback notice

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

Add an app-wide **Default Browser** setting end-to-end across platform capabilities, a new pure **Browser Resolver** module, resource launching, Settings → General, the resource editor, and a one-time fallback toast.

- **Platform & storage:** Add `system` to both the storable browser-preference set and the per-platform offered set (`system`, `chrome`, `edge`, `firefox`, plus `safari` on macOS). Store the global setting via existing `app_settings` commands under key `default_browser`, defaulting to `system` when missing.
- **Browser Resolver (new, deep, pure):** Given a resource's stored browser preference, its profile name, the URL scheme, the global default browser setting, and the platform's launchable browser set, return the launch decision (OS default handler vs. named browser with optional profile) and whether it fell back from an unavailable global browser. Explicit resource browser wins; `system` always uses OS default; `default` follows the global setting for `http`/`https` only (`file://` uses the OS handler unless an explicit browser is set on the resource); unavailable platform browsers (e.g., Safari on Windows) fall back gracefully without modifying the stored preference; profiles apply only when an explicit browser is set on the resource.
- **Launch wiring & fallback notice:** `launch_resource` calls the resolver. If launching a global-sourced named browser fails with "not found", retry with the OS default and emit a one-time-per-session-per-browser event to the frontend, which displays a toast pointing to Settings → General. Explicit per-link unavailable browsers continue returning the existing "not found" error.
- **Frontend:** Add a Default Browser select in Settings → General populated from platform info. Update the resource editor browser dropdown to display `"Global default (<current global browser>)"` for `default`, `"System default"` for `system`, then specific browsers, and hide (without deleting) the profile field whenever the resource is on `default` or `system`.

See `issues/prd.md` sections **Solution (Global Default Browser)**, **User Stories (10–25)**, **Implementation Decisions → Modules (Browser Resolver)**, **Schema and data decisions**, **Frontend**, and **Testing Decisions**.

## Acceptance criteria

- [x] `platform` storable and per-platform offered browser sets include `system`, and platform contract tests verify offered sets are subsets of the storable set
- [x] Pure Browser Resolver module handles every combination of explicit browser, `system`, `default` with each global value, `http(s)` vs. `file://`, unavailable platform browser fallback, fallback flag (only for global-sourced browsers), and profile suppression for non-explicit browsers
- [x] `launch_resource` uses the Browser Resolver, retries with OS default when a global-sourced browser is not installed, and emits a one-time-per-session-per-browser notice event; explicit per-link uninstalled browsers still return the existing "not found" error
- [x] Settings → General displays the Default Browser select (starting at System default when unset) and persists `default_browser` via existing settings commands
- [x] Resource editor shows `"Global default (<current global browser>)"` for `default` and `"System default"` for `system`, and hides the profile input without deleting the stored profile value when no explicit browser is selected
- [x] Frontend displays a one-time toast pointing to Settings → General when the global-browser fallback event arrives
- [x] Rust unit/contract tests and Vitest/RTL frontend tests cover the Browser Resolver, platform contracts, Settings → General select, resource editor dropdown/profile behavior, and fallback notice
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(025)` in the code wherever it lives in code

## Compromises allowed

- [skipped] Real-desktop verification of global browser launch and uninstalled-browser fallback toast instead of automated desktop UI testing → resolved in `issues/031-real-desktop-qa-walkthrough-v070.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(025)` comment, where 025 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 10: As an Orion user, I want a Default Browser setting in Settings → General, so that I can choose once which browser opens my links.
- User story 11: As a Windows user, I want the choices System default, Chrome, Edge and Firefox, so that I only see browsers Orion can launch here.
- User story 12: As a macOS user, I want Safari offered as well, so that I can pick the native browser.
- User story 13: As a new or upgrading user, I want the setting to start at System default, so that nothing changes until I choose.
- User story 14: As an Orion user, I want every link set to the global default to follow the setting immediately, so that changing browsers is one action.
- User story 15: As an Orion user, I want a link's browser dropdown to read "Global default (Chrome)", showing the current global browser, so that I know where the link will open.
- User story 16: As an Orion user, I want to pick a specific browser on a link, so that one resource can override the global default.
- User story 17: As an Orion user, I want an explicit "System default" option on a link, so that it always opens in my OS default browser whatever the global setting says.
- User story 18: As an Orion user, I want local `file://` links on the global default to keep opening in their OS-associated app, so that a PDF doesn't suddenly open in Chrome.
- User story 19: As an Orion user, I want a `file://` link with an explicitly chosen browser to still open in that browser, so that my deliberate choice is honoured.
- User story 20: As an Orion user whose global browser isn't installed, I want the link to open in the OS default, with a one-time notice pointing to Settings → General, so that the link still opens and I learn why.
- User story 21: As an Orion user who explicitly picked an uninstalled browser on a single link, I want the existing "not found" error, so that a deliberate per-link choice isn't silently ignored.
- User story 22: As an Orion user, I want browser profiles to apply only to links that name a browser explicitly, so that profiles are never applied to the wrong browser.
- User story 23: As an Orion user, I want the profile field hidden, but not deleted, while a link is on the global default, so that switching back restores my profile.
- User story 24: As an Orion user moving between Windows and macOS, I want a link set to Safari to fall back gracefully on Windows and keep its stored preference, so that cross-platform setups keep working.
- User story 25: As an Orion user running an older Orion build against newer data, I want an unknown "System default" value to be treated as the default browser, so that nothing breaks.
