<p align="center">
  <img src="docs/muusy.png" width="100%" alt="Muusy Island – Musiksteuerung für Windows 11">
</p>

<p align="center">
  <strong>2.0 Alpha 17</strong>　·　Windows 11 x64　·　Rust　·　MIT
</p>
<p align="center">
  <a href="https://github.com/Marvin2026B/Muusy-Island/releases/latest/download/Muusy-Island-Setup.exe"><strong>Windows-Setup herunterladen</strong></a>　·　<a href="https://github.com/Marvin2026B/Muusy-Island/releases/latest">Release &amp; Prüfsummen</a>　·　<a href="rust/README.md">English guide</a>
</p>

## Deine Musik am Bildschirmrand

Fahr mit der Maus über die Island, um einen Song zu wechseln, an eine bestimmte Stelle zu springen oder die nächsten drei Titel zu sehen. Wenn du die Maus wegbewegst, klappt die Island wieder zusammen.

<p align="center">
  <img src="docs/compact.png" width="342" alt="Kompakte Island mit Titel, Interpret und Pegelanzeige"><br>
  <img src="docs/player.png" width="428" alt="Geöffnete Island mit mehrsprachigen Titeln, Zeitleiste, Warteschlange und App-Dock">
</p>

## Loslegen

1. **[Setup herunterladen](https://github.com/Marvin2026B/Muusy-Island/releases/latest/download/Muusy-Island-Setup.exe)** und öffnen. Falls eine ältere Island läuft, beende sie vorher. Beim Wechsel von PowerShell auch den alten Autostart deaktivieren.
2. **Installieren** und **Fertigstellen** wählen. Muusy Island startet automatisch und ist über Desktop und Startmenü erreichbar.
3. **Player verbinden** – für Spotify und VLC auf dem PC bist du schon fertig. Für YouTube Music wählst du im letzten Schritt **YouTube Music einrichten**. Die Anleitung findest du auch im Startmenü.

| Player | Einrichtung |
| --- | --- |
| YouTube Music in Firefox | Signierte Erweiterung öffnen, bestätigen und den Musik-Tab neu laden |
| YouTube Music in Chrome, Opera oder Opera GX | Über die Anleitung den passenden Ordner als entpackte Erweiterung laden |
| Spotify und VLC | Desktop-App öffnen und Wiedergabe starten |

Das Setup enthält alle vier Browser-Erweiterungen in Version 1.5.9. Wenn diese Version bereits läuft, kannst du sie weiterverwenden. Der Windows-Installer ist unsigniert. Windows kann beim ersten Öffnen eine Warnung anzeigen.

## Die wichtigsten Handgriffe

| Aktion | Bedienung |
| --- | --- |
| Lautstärke ändern | Mausrad über der Island drehen. Die Windows-Gesamtlautstärke bleibt gleich. |
| Im Titel springen | Zeitleiste anklicken oder ziehen und bei der gewünschten Zeit loslassen |
| Apps anheften | Auf **+** klicken, Namen eingeben, mit **Enter** auswählen und speichern |
| Dock sortieren | Rechtsklick → **Apps** → **Nach oben** oder **Nach unten** |
| Tastenkürzel ändern | Rechtsklick → **Wiedergabe** |
| Beenden | Island nach unten aufs **×** ziehen oder in den Einstellungen **Beenden** wählen |

<details>
<summary><strong>App-Suche ansehen</strong></summary>

![Suche nach Windows-Apps und Verknüpfungen](rust/docs/picker.png)

</details>

## Akkuanzeige

Neben **Als Nächstes** siehst du die Akkustände von Kopfhörern, Maus und Tastatur, sofern Windows sie meldet. Bei mehreren Geräten desselben Typs erscheint der niedrigste Akkustand. Rot bedeutet höchstens 20 %, Grün zeigt einen erkannten Ladevorgang an.

## Discord Rich Presence

Klicke in der aufgeklappten Island links neben dem Zahnrad auf den **Discord-Schalter**. Lila bedeutet an, Grau bedeutet aus. Der Schalter speichert die Änderung sofort. Beim Ausschalten fordert Muusy Discord auf, die eigene Musikaktivität zu entfernen.

Alternativ kannst du unter **Wiedergabe → Musik auf Discord zeigen** die Freigabe ändern und auf **Speichern** klicken. Sobald Musik läuft, zeigt **Bestätigt** an, dass Discord die aktuelle Aktivität angenommen hat. Wer Titel, Künstler und Fortschritt sieht, hängt von deinen Discord-Einstellungen ab. Bei einer Neuinstallation ist die Funktion ausgeschaltet.

## Updates und Datenschutz

Deine Einstellungen bleiben beim Update und bei der Deinstallation erhalten. Du findest sie unter `%LOCALAPPDATA%\Muusy Island 2\settings.json`. Beim ersten Start kann Muusy Island die Einstellungen der PowerShell-Version übernehmen.

Die Browser-Bridge verbindet sich lokal über `127.0.0.1:8765`. Cover werden separat abgerufen. Discord Rich Presence ist optional. [Datenschutz](PRIVACY.md) · [Sicherheit](SECURITY.md)

### Code signing policy

The current Windows binaries are unsigned. We are applying for the open-source program. The following credit applies only to future releases signed through that program, subject to acceptance.

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org/).

- Committer, reviewer and release approver: [Marvin2026B](https://github.com/Marvin2026B).
- External contributions require maintainer review. Only project binaries from the public Windows workflow may be submitted for signing. The maintainer must approve each signing request.
- [Privacy policy](PRIVACY.md)

### Source and builds

[Build the Rust app](rust/README.md) · [Windows build workflow](.github/workflows/rust.yml) · [Installer source](rust/installer) · [Original PowerShell release](legacy/README.md) · [Security](SECURITY.md) · [MIT license](LICENSE)

The root PowerShell scripts and older bridge folders are kept for 1.x. Current application and extension sources live under `rust/`.
