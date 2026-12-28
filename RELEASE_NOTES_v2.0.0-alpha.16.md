## [Muusy Island für Windows herunterladen](https://github.com/Marvin2026B/Muusy-Island/releases/download/v2.0.0-alpha.16/Muusy-Island-Setup.exe)

**Windows 11 x64 · Rust · Alpha 16**

1. Falls die alte Island läuft, beende sie zuerst. Beim Wechsel von PowerShell bitte auch den alten Autostart deaktivieren.
2. **Muusy-Island-Setup.exe** öffnen, **Installieren** und **Fertigstellen** wählen. Muusy Island startet automatisch und ist über Desktop und Startmenü erreichbar.
3. Für **YouTube Music** am Ende **YouTube Music einrichten** auswählen. Die Anleitung lässt sich im Startmenü erneut öffnen. Für Spotify und VLC auf dem PC bist du schon fertig.

Das Setup enthält die Mozilla-signierte Firefox-Bridge und die entpackten Erweiterungen für Chrome, Opera und Opera GX, jeweils Version 1.5.9. Bestätige die Installation im Browser und lade den Musik-Tab neu. Eine vorhandene Bridge 1.5.9 kannst du weiterverwenden.

[Code signing policy](https://github.com/Marvin2026B/Muusy-Island#code-signing-policy) · [Privacy policy](https://github.com/Marvin2026B/Muusy-Island/blob/main/PRIVACY.md)

### Akkuanzeige für Kopfhörer, Maus und Tastatur

- Die Island erkennt den Akkustand auch dann, wenn Windows ihn über ein anderes Bluetooth-Profil desselben Geräts meldet.
- Neben **Als Nächstes** erscheinen Gerätesymbol, Batteriebalken und Prozentwert. Bei mehreren Geräten derselben Art wird der niedrigste Wert angezeigt.
- Rot bedeutet höchstens 20 %, Grün einen erkannten Ladevorgang. Die Anzeige aktualisiert sich bei Gerätewechseln und alle 60 Sekunden.

Die Anzeige setzt voraus, dass das Gerät seinen Akkustand an Windows übermittelt. Für die Browser-Erweiterungen ist kein Update nötig.

Die Windows-App und das Setup sind unsigniert. Windows kann eine Warnung anzeigen. Die Prüfsumme liegt unter **SHA256SUMS.txt**. Persönliche Einstellungen bleiben bei Updates und Deinstallation erhalten.

---

**English** · [Download the Windows installer](https://github.com/Marvin2026B/Muusy-Island/releases/download/v2.0.0-alpha.16/Muusy-Island-Setup.exe). Alpha 16 combines battery readings across Bluetooth profiles. Expand the Island to see battery levels for supported headphones, mice and keyboards. If several devices of one type are connected, the lowest reported level is shown. Exit any previous instance and disable the legacy PowerShell autostart first. Click **Install**, then **Finish**. For YouTube Music, select **Set up YouTube Music** or open the guide from Start. All four browser bridges are included. Chrome and Opera require loading the unpacked extension. Firefox requires confirmation. This alpha has a German app interface and an unsigned Windows installer.
