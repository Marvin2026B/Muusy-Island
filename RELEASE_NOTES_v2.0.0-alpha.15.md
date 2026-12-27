## [Muusy Island für Windows herunterladen](https://github.com/Marvin2026B/Muusy-Island/releases/download/v2.0.0-alpha.15/Muusy-Island-Setup.exe)

**Windows 11 x64 · Rust · Alpha 15**

1. Falls die alte Island läuft, beende sie zuerst. Beim Wechsel von PowerShell bitte auch den alten Autostart deaktivieren.
2. **Muusy-Island-Setup.exe** öffnen, **Installieren** und **Fertigstellen** wählen. Muusy Island startet automatisch und ist über Desktop und Startmenü erreichbar.
3. Für **YouTube Music** am Ende **YouTube Music einrichten** auswählen. Die Anleitung lässt sich im Startmenü erneut öffnen. Für Spotify und VLC auf dem PC bist du schon fertig.

Das Setup enthält die Mozilla-signierte Firefox-Bridge und die entpackten Erweiterungen für Chrome, Opera und Opera GX, jeweils Version 1.5.9. Bestätige die Installation im Browser und lade den Musik-Tab neu. Eine vorhandene Bridge 1.5.9 kannst du weiterverwenden.

[Code signing policy](https://github.com/Marvin2026B/Muusy-Island#code-signing-policy) · [Privacy policy](https://github.com/Marvin2026B/Muusy-Island/blob/main/PRIVACY.md)

### Discord Rich Presence

- Die Island wartet auf die Verbindung zu Discord und prüft die Antwort auf jede gesendete Aktivität.
- Unter **Rechtsklick → Wiedergabe → Discord Rich Presence** siehst du den Status. **Bestätigt** bedeutet, dass Discord die aktuelle Aktivität angenommen hat. Nach Verbindungsfehlern versucht die Island es automatisch erneut.
- Bei einer Neuinstallation ist die Funktion ausgeschaltet. Wenn du sie aktivierst und speicherst, können andere je nach Discord-Einstellungen Titel, Künstler und Hörfortschritt sehen.

Die Windows-App und das Setup sind unsigniert. Windows kann eine Warnung anzeigen. Die Prüfsumme liegt unter **SHA256SUMS.txt**. Persönliche Einstellungen bleiben bei Updates und Deinstallation erhalten.

---

**English** · [Download the Windows installer](https://github.com/Marvin2026B/Muusy-Island/releases/download/v2.0.0-alpha.15/Muusy-Island-Setup.exe). Alpha 15 checks Discord Rich Presence responses and retries interrupted connections. Enable the optional feature under Wiedergabe. The confirmation shows that Discord accepted the activity. Visibility depends on Discord privacy settings. Exit any previous instance and disable the legacy PowerShell autostart first. Click **Install**, then **Finish**. For YouTube Music, select **Set up YouTube Music** or open the guide from Start. All four browser bridges are included. Chrome and Opera require loading the unpacked extension. Firefox requires confirmation. This alpha has a German app interface and an unsigned Windows installer.
