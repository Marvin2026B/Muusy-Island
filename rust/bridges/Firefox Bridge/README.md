# Muusy Island Bridge für Firefox

Benötigt Firefox Desktop 140 oder neuer und die aktualisierte lokale Muusy-Island-App auf Windows. Die App muss beim Benutzen laufen; dieses Paket startet sie nicht selbst.

## Temporär installieren

1. ZIP entpacken und in Firefox `about:debugging#/runtime/this-firefox` öffnen.
2. **Temporäres Add-on laden** anklicken und `manifest.json` aus diesem Ordner wählen.
3. YouTube Music öffnen bzw. einen bereits offenen Music-Tab einmal aktualisieren. Falls Firefox fragt, den Zugriff auf `music.youtube.com` erlauben.

Diese Entwicklerversion ist nicht von Mozilla signiert. Die temporäre Installation endet beim Firefox-Neustart. Für eine dauerhafte Installation wäre eine signierte Version nötig. Anleitung: https://extensionworkshop.com/documentation/develop/temporary-installation-in-firefox/

## Was sie macht

Titel, Interpret, Cover, Wiedergabestatus und Warteschlange werden zwischen YouTube Music und Muusy Island auf demselben Computer übertragen. Play/Pause wird direkt an das Medium bzw. den YouTube-Player geschickt. Die automatische Wiederaufnahme darf weder selbst auf Weiter drücken noch eine erkannte manuelle Pause nach einem Tabwechsel aufheben. Diagnosekennung dieser Variante: `firefox-v8`; lokales Bridge-Protokoll: `1.5`, Queue-Build: `1.5.9`.

## Daten und Berechtigungen

Zugriff besteht ausschließlich auf YouTube Music und `http://127.0.0.1:8765`. Webseiteninhalte und Seiteninformationen werden nur an die lokale Windows-App übertragen. Darum sind die entsprechenden Firefox-Datenberechtigungen deklariert. Es gibt keinen Muusy-Cloudserver, keine Analysedienste und keine Übertragung dieser Informationen an einen externen Muusy-Dienst. Die Windows-App kann bei aktivierter Discord-Anbindung Titelinformationen an den lokalen Discord-Client weitergeben.

Technische Diagnosen bleiben in Firefox (`storage.local`, höchstens 50 Worker-Einträge); sie werden nicht an die Windows-App übertragen. Die technische Diagnoseanzeige alter Chromium-Sitzungen in der nativen Bridge ist daher kein Firefox-Laufzeitnachweis.

Die lokale Windows-Bridge muss `moz-extension` als Origin akzeptieren; diese Unterstützung ist in der zugehörigen aktualisierten `dynamic_island.ps1` enthalten. Der bestehende Bridge-Header und die Ablehnung gewöhnlicher Webseiten bleiben erhalten.

## Prüfstand

Mit Mozillas `web-ext` 10.8.0 ohne Fehler/Warnungen validiert und in einem isolierten Firefox-159-Testprofil als temporäres Add-on geladen. DOM-, Worker- und Native-Bridge-Tests prüfen die Schnittstellen und manuelle Pausen. Eine echte YouTube-Music-Sitzung samt Island-Bedienung und langer Hintergrundwiedergabe wurde damit nicht abgenommen.
