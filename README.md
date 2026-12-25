# Muusy Island

<p align="center">
  <img src="assets/muusy-island-logo.png" alt="Muusy Island logo" width="720">
</p>

Control YouTube Music, Spotify and VLC from a compact Windows desktop player. Pin up to four apps to the dock.

## [Download Muusy Island for Windows 11](https://github.com/Marvin2026B/Muusy-Island/releases/latest/download/Muusy-Island-Setup.exe)

**2.0 Alpha 13 · Rust · Windows x64** · [Release notes and checksums](https://github.com/Marvin2026B/Muusy-Island/releases/latest)

1. Close any running Island, download **Muusy-Island-Setup.exe**, then open it.
2. Click **Install** and **Finish**. The app starts automatically. Look at the top edge of your screen or use the Muusy Island desktop shortcut.
3. For **YouTube Music**, select **Set up YouTube Music** on the last page or open it later from the Windows Start menu. Choose Firefox, Chrome, Opera or Opera GX. Reload your music tab after connecting. Spotify and VLC desktop users can skip this step.

No GitHub account, terminal, administrator privileges or Rust installation required. This Windows preview is unsigned. Windows may show a security warning. Only download from this repository and verify the checksum if in doubt.

### Installation auf Deutsch

**[Setup herunterladen](https://github.com/Marvin2026B/Muusy-Island/releases/latest/download/Muusy-Island-Setup.exe)** · Eine laufende Island zuerst beenden. Im Setup auf **Installieren** und dann **Fertigstellen** klicken. Für YouTube Music am Ende **YouTube Music einrichten** auswählen. Die Anleitung findest du auch im Startmenü.

### Using the Island

- Hover to expand. Click or drag the timeline to seek. Scroll to adjust the supported player or desktop app volume.
- Click a free **+** to add an app. Right-click → **Apps** to search, rename, rearrange or remove shortcuts. Click **Speichern** to save.
- Right-click → **Wiedergabe** for player sources, startup and hotkeys. The app interface is in German.
- Drag down onto the close target or use **Beenden** to exit. To uninstall, use Windows Settings → Apps → Installed apps.

![App search](rust/docs/picker.png)

### Updating and privacy

If you use the original PowerShell version, turn off its autostart and exit it before installing. The previous installation is left on disk. Existing shortcuts with the same name can be replaced. If you already loaded a Chromium bridge from another folder, remove that extension before loading the new one.

Settings are stored in `%LOCALAPPDATA%\Muusy Island 2\settings.json` and retained during updates and uninstall. The app may import settings from `Documents\Muusy Island\island-settings.json`. The bridge communicates locally on 127.0.0.1 port 8765. Cover images are fetched separately. Optional Discord presence shares playback details with Discord.

### Code signing policy

The current Windows binaries are unsigned. We are applying for the open-source program. The following credit applies only to future releases signed through that program, subject to acceptance.

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org/).

- Committer, reviewer and release approver: [Marvin2026B](https://github.com/Marvin2026B).
- External contributions require maintainer review. Only project binaries from the public Windows workflow may be submitted for signing. The maintainer must approve each signing request.
- [Privacy policy](PRIVACY.md)

### Source and builds

[Build the Rust app](rust/README.md) · [Windows build workflow](.github/workflows/rust.yml) · [Installer source](rust/installer) · [Original PowerShell release](legacy/README.md) · [Security](SECURITY.md) · [MIT license](LICENSE)

The root PowerShell scripts and older bridge folders are kept for 1.x. Current application and extension sources live under `rust/`.
