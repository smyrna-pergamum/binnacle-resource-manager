**Binnacle {{VERSION}}** — System & AI Resource Control Center for Windows, Linux and macOS (Tauri 2 + Rust).

## Downloads

| Platform | File | Notes |
|---|---|---|
| Windows 10/11 (x64) | `Binnacle_{{VERSION}}_x64-setup.exe` | NSIS installer (recommended); per-user or all-users |
| Windows 10/11 (x64) | `Binnacle_{{VERSION}}_x64_en-US.msi` | MSI package for managed / silent installs |
| Debian / Ubuntu (x64) | `Binnacle_{{VERSION}}_amd64.deb` | `sudo apt install ./Binnacle_{{VERSION}}_amd64.deb` |
| Fedora / RHEL / openSUSE (x64) | `Binnacle-{{VERSION}}-1.x86_64.rpm` | `sudo dnf install ./Binnacle-{{VERSION}}-1.x86_64.rpm` |
| Any Linux (x64) | `Binnacle_{{VERSION}}_amd64.AppImage` | `chmod +x Binnacle_*.AppImage && ./Binnacle_*.AppImage` |
| macOS 11+ Apple Silicon | `Binnacle_{{VERSION}}_aarch64.dmg` | M1 / M2 / M3 / M4 |
| macOS 11+ Intel | `Binnacle_{{VERSION}}_x64.dmg` | Intel Macs |
| macOS (both) | `Binnacle_aarch64.app.tar.gz`, `Binnacle_x64.app.tar.gz` | Zipped `.app` bundles (no installer) |

Linux packages need WebKitGTK 4.1 (`libwebkit2gtk-4.1-0`, installed automatically by the `.deb`). `pkexec` (polkit) is recommended for elevated actions.

## Installation

- **Windows:** run the `-setup.exe` (or the `.msi`). WebView2 is already present on Windows 11; on Windows 10 the installer fetches it if missing.
- **Linux:** install the `.deb` / `.rpm`, or make the `.AppImage` executable and run it.
- **macOS:** open the `.dmg` and drag **Binnacle** into *Applications*.

## ⚠️ Unsigned builds

These binaries are **not code-signed or notarized**, so the operating system will warn on first launch:

- **Windows SmartScreen** — "Windows protected your PC": click **More info → Run anyway**.
- **macOS Gatekeeper** — "Binnacle can't be opened because Apple cannot check it…" / "is damaged": right-click the app → **Open** → **Open**, or run
  `xattr -dr com.apple.quarantine /Applications/Binnacle.app`
- **Linux** — no signing prompts; AppImage only needs the executable bit.

Only download from this releases page. Every file is built from tag `{{TAG}}` by the public [GitHub Actions workflow](https://github.com/smyrna-pergamum/binnacle-resource-manager/actions/workflows/build.yml).

## Notes

- Runs as a normal user by default; elevation is requested only for actions that need it (UAC / pkexec / admin prompt).
- Automation engine is **off** by default and new rules start in dry-run mode.
- Local AI runtimes (Ollama, llama.cpp, LM Studio, vLLM, OpenAI-compatible) are detected, not bundled.

Licensed under the MIT License.
