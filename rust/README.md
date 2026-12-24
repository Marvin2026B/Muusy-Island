# Muusy Island 2.0 · Alpha 11

Windows 11 x64 · Rust · German interface

## Run the portable build

1. Open [Windows builds](https://github.com/Marvin2026B/Muusy-Island/actions/workflows/rust.yml). Sign in to GitHub and open a successful run on main. Download **Muusy-Island-2-Windows-x64** under Artifacts.
2. Extract the archive to a permanent folder. Exit any older Island instance before starting **MuusyIsland2.exe**. This preview is unsigned. The PowerShell installer in the repository root installs version 1.x.
3. For YouTube Music, load the matching extension from the bridges folder. In Chrome or Opera, enable developer mode on the extensions page and select **Load unpacked**. In Firefox use **about:debugging#/runtime/this-firefox** and load the Firefox Bridge manifest as a temporary extension. Firefox removes temporary extensions on restart. Reload the player tab after installing the bridge. Spotify and VLC desktop controls use Windows media sessions.

## Manage your dock

Click a free **+** or right-click the Island and choose **Apps**. Type an app name, use the arrow keys and Enter, or click a result. Windows apps, shortcuts and desktop programs are supported. If an app is missing, choose **Datei auswählen** and select a trusted local EXE or LNK. Shortcuts can run commands with saved arguments.

Click a name to rename it. **Nach oben** and **Nach unten** swap adjacent slots. **Entfernen** clears a slot without uninstalling anything. **Speichern** applies the changes. **Abbrechen** discards them.

![App search](docs/picker.png)

## Storage and controls

Settings live in %LOCALAPPDATA%\Muusy Island 2\settings.json. On first run existing settings in Documents\Muusy Island\island-settings.json may be imported. The old file is not modified. Reassign missing shortcuts on a new computer.

Hover to expand. Click or drag the timeline to seek. Scroll over the player to adjust YouTube Music or a supported desktop audio session. The YouTube Music bridge (1.5.9) communicates with the Island on 127.0.0.1 port 8765. Media details and queue data stay on this local connection. Cover art is fetched separately. Optional Discord presence shares listening information with Discord when enabled.

## Build from source

Install stable Rust with the x64 MSVC target, Visual Studio C++ Build Tools and the Windows SDK. In the rust directory run:

```powershell
cargo test --locked --release
cargo build --locked --release
```

The executable is target\release\muusy2.exe. The ignored local_dock test checks a specific Codex installation and is not required on other PCs.
