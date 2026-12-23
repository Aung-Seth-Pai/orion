Orion v0.7.0 — Shareable workspace packs, global default browser, and Spotlight quick-open.

Install over your existing copy. Your data, workspaces, resources, scripts, and timers are untouched.

## Shareable workspace packs (`.orionpack`)

- **Export privacy-safe packs:** Share one or more workspaces from the workspace header or **Settings → Data → Share Workspaces**. Secret environment variable values, timer logs, global scripts, and browser profiles are never included; local paths default to portable stubs, scripts are scanned for accidental home paths or secret values before export, and optional AES-256-GCM password encryption is built in.
- **Additive import with duplicate handling:** Use **Import shared pack…** to preview workspaces and scripts before importing, then choose **Merge missing items**, **Import as copy**, or **Skip** per duplicate workspace (or **Apply to all duplicates**). Full personal backups can also be imported additively.
- **Unlinked local items:** Portable stubs and cross-OS local paths appear dimmed with an **Unlinked** badge and a one-click **Link local path…** picker; Spotlight routes unlinked items to their owning workspace.
- **Clearer Personal Backup separation:** **Settings → Data** now separates **Personal Backup** (**Restore backup…**) from **Share Workspaces** (**Import shared pack…**), and destructive Restore refuses `.orionpack` files without touching your data.

## Global Default Browser

- Set your preferred browser once in **Settings → General → Default Browser**. Every web link set to `Default` follows it automatically while `file://` links continue opening in your OS handler.
- If the configured global browser is not installed, Orion falls back to your OS default browser and shows a one-time notice pointing to **Settings → General**.

## Spotlight quick-open & Env Vars polish

- **Spotlight quick-open:** Pressing **Enter** in an empty Spotlight search restores and focuses the main Orion window from tray-hidden, minimized, or background states.
- **Env Vars one-click edit & masked input:** Clicking any variable row populates `NAME` and focuses a masked-by-default `value` input (with its own Show/Hide toggle) without revealing or copying stored secrets.
