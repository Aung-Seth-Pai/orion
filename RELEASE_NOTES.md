Orion v0.8.0 — Modular workspace architecture and a calmer default UX.

Install over your existing copy. Your data, workspaces, resources, tasks, scripts, environment variables, and timers are untouched. Existing users with scripts, environment variables, or custom IDE/interpreter settings automatically keep **Automation & Developer Tools** enabled on upgrade.

## Modular workspace architecture (`Settings → Modules`)

- **Calm by default, powerful when you want it:** Workspaces, Resources (links and folders), and Focus Timer stay always-on Core. **Tasks** (ON by default) and **Automation & Developer Tools** (OFF by default on fresh installs) are now toggleable in the new **Settings → Modules** tab.
- **Full developer surface in one switch:** When **Automation & Developer Tools** is off, workspace and global scripts, Environment Variables, folder IDE/Terminal quick-launch buttons (leaving a clean **Open** button), and IDE/Interpreter settings stay out of sight. Turn it on anytime to bring everything back — toggling a module off never deletes your saved data or semantic index.
- **Cleaner General Settings:** **Default IDE Command** and **Custom Interpreters** (Python & Node.js paths) now live inline inside the **Automation & Developer Tools** module card when enabled, keeping **Settings → General** focused on everyday preferences.

## Safe, module-aware `.orionpack` sharing

- **Export only what you use:** **Share workspaces as a pack** only shows Include options for enabled modules (hiding Scripts/Env var keys when Automation is off, Tasks when Tasks is off, and the Include section when both are off), never silently exports disabled-module data, and skips script secret scanning when Automation is off.
- **Hard-skip disabled modules on import:** Importing a `.orionpack` when **Automation & Developer Tools** or **Tasks** is off hard-skips those items in the backend (never writing scripts, env keys, or tasks into SQLite) and shows a calm informational notice pointing to **Settings → Modules**.
- **Forward & backward compatibility:** `.orionpack` (`packVersion: 1`) continues importing v0.7 packs cleanly and ignores unknown optional fields from future Orion modules.

## Module-aware Spotlight & Personal Backups

- **Live Spotlight sync:** When **Automation & Developer Tools** is off, Spotlight omits `scripts` from its placeholder and `/script` from filter hints, excludes scripts from keyword and `/ai` semantic search without deleting embeddings, and returns an inert **Settings → Modules** notice on explicit `/script` queries. Toggling a module syncs Spotlight live across windows without restarting.
- **Complete Personal Backups:** Personal Backups (`.json`) continue backing up and restoring every table (including `app_settings` and module choices) even when modules are off. Restoring an older v0.7 backup automatically detects and enables **Automation & Developer Tools** if developer data is present.
