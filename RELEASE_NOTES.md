Orion v0.6.0 — Security hardening, masked secrets, and verifiable releases.

Install over your existing copy. Your data, workspaces, resources, scripts, and timers are untouched.

## Workspace secrets stay hidden by default

Environment variables in **Env Vars** are now masked by default so API keys, tokens, and database URIs aren't exposed when screen-sharing or working around others. Each row includes an eye toggle to reveal or re-hide its value individually.

## Tighter desktop security & safer Windows launching

- **Strict Content Security Policy:** All three Orion windows (`main`, `spotlight`, `alert`) now enforce a strict CSP disallowing remote scripts and `unsafe-eval`.
- **Rust-owned backup saving:** Exporting a backup now saves directly through the Rust backend rather than broad frontend filesystem write permissions.
- **Shell-free Windows launchers:** Default-browser URLs and fallback IDE launches on Windows no longer route paths or URLs through `cmd /C`, so links containing `&` and folders like `C:\Projects\R&D` open safely without shell parsing issues.

## Cleaner, verifiable releases

- **Per-platform SHA-256 checksums:** Every release now includes `SHA256SUMS-windows.txt` and `SHA256SUMS-macos.txt` so you can verify installer integrity before installing.
- **Cleaner macOS downloads:** Apple Silicon macOS releases now ship only the verified ad-hoc signed `.dmg` and checksum file without unused updater archives.
