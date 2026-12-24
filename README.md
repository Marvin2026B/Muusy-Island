# Muusy Island

<p align="center">
  <img src="assets/muusy-island-logo.png" alt="Muusy Island logo" width="720">
</p>

Muusy Island is a Windows 11 music controller for YouTube Music, Spotify, and VLC. YouTube Music connects through a browser extension; Spotify and VLC use Windows media sessions.

## Rust preview for Windows 11

[Muusy Island 2.0 Alpha 11](rust/README.md) includes an editable app dock, Windows app support, a seek bar and browser bridges 1.5.9 for Firefox, Chrome and Opera. [Download the Windows build from a successful run](https://github.com/Marvin2026B/Muusy-Island/actions/workflows/rust.yml).

The installer and instructions below apply to the original PowerShell version.

## Features

- YouTube Music support for Google Chrome, Opera, and Opera GX
- Windows media-session support for Spotify and VLC
- Discord Rich Presence with the current source and track
- Play/pause, previous, next, volume, queue preview, and YouTube Music ratings
- Global hotkeys and mouse-wheel volume control
- App shortcuts that focus an existing app or start it when needed
- Profiles for position and size, optional autostart, and drag-to-close
- Per-user installation with no administrator rights
- No Muusy Island account, cloud service, or telemetry

## Requirements

- Windows 11
- Windows PowerShell 5.1
- One supported browser or media player

## Install and start

1. Download the latest `Muusy-Island-v1.5.0.zip` from the GitHub Releases page.
2. Extract the ZIP to a temporary folder.
3. Double-click `Install-MuusyIsland.bat`.
4. The installer copies Muusy Island to `%LOCALAPPDATA%\Muusy Island`, creates Start Menu and Desktop shortcuts, and starts the app.

After installation, start it from the Desktop shortcut or from the Windows Start Menu by searching for **Muusy Island**. The extracted release folder can be deleted after installation.

The installer is per-user and does not require administrator access. It keeps the local settings file out of the release archive and does not overwrite it during updates.

## Install the browser bridge

The bridge is only required for YouTube Music. Spotify and VLC use Windows media sessions directly.

### Google Chrome

1. Open `chrome://extensions`.
2. Enable **Developer mode**.
3. Select **Load unpacked**.
4. Choose the `Chrome Bridge` folder from the extracted release.

### Opera

1. Open `opera://extensions`.
2. Enable **Developer mode**.
3. Select **Load unpacked**.
4. Choose the `Opera Bridge` folder from the extracted release.

### Opera GX

1. Open `opera://extensions`.
2. Enable **Developer mode**.
3. Select **Load unpacked**.
4. Choose the `Opera GX Bridge` folder from the extracted release.

Open YouTube Music after loading the bridge. After updating an unpacked bridge, reload it on the browser's extensions page and refresh any existing YouTube Music tab once so the new content script replaces the old one. The bridge reconnects to existing tabs automatically after startup or an extension reload.

## Discord Rich Presence

Muusy Island can publish the current title, artist, playback state, and progress to Discord as a `Listening` activity. Discord Desktop must be open. The presence connection runs on a background thread and reconnects when Discord starts or restarts. Track information is sent only to the local Discord client over its named pipe.

1. Create an application at [Discord Developer Portal](https://discord.com/developers/applications).
2. Copy its **Application ID** from **General Information**. The ID is public; do not use or share a client secret.
3. In Muusy Island, open **Settings → Wiedergabe** and paste the ID into **Discord Application ID**.
4. Save the settings and start playback.

Discord displays the active source name (for example, YouTube Music or Spotify), the track title and artist, and a progress bar when duration data is available. The large image is the application's icon; per-track cover images are not sent to Discord.

## Controls

- Mouse wheel over the Island: adjust system volume
- `Ctrl+Alt+Space`: play/pause
- `Ctrl+Alt+Left`: previous track
- `Ctrl+Alt+Right`: next track
- `Ctrl+Alt+I`: expand or collapse the Island
- Drag the Island down onto the X target to close it

The settings button opens the configuration for appearance, playback, hotkeys, and app shortcuts.

## Local data and security

The local bridge listens on `127.0.0.1:8765` and accepts requests only from the bundled browser extensions. There is no remote backend or telemetry. Cover images are fetched only from the supported YouTube and Google image hosts over HTTPS.

Personal settings are stored in `island-settings.json` next to the application and are excluded from Git and release archives. Please report security issues privately using [SECURITY.md](SECURITY.md).

## Build a release

```powershell
.\build-release.ps1 -Version 1.5.0
```

The script validates all four manifests, parses the PowerShell source, creates `release\Muusy-Island-v1.5.0.zip`, and writes `SHA256SUMS.txt`.

## License

MIT. See [LICENSE](LICENSE).
