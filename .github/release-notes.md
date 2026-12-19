## Neu in Finora 0.3.0

- **Kategorien per KI (optional):** Buchungen, die keine Regel erkennt, ordnet auf Wunsch eine KI zu. Zur Wahl stehen Claude (API oder Claude Code mit deinem Abo), ChatGPT, Gemini, Mistral und Ollama, das komplett auf deinem Computer läuft. Einschalten unter *Einstellungen → KI-Zuordnung*.
- **Vorschau vor dem Senden:** Finora zeigt genau, was die KI zu sehen bekommt. IBANs, Konto-, Kunden- und Kartennummern, E-Mail-Adressen und Namen von Privatpersonen werden vorher durch Platzhalter ersetzt. Kontonamen, Kontostände und Daten werden nie gesendet.
- **Du entscheidest:** Jeder Vorschlag kommt mit einer Einschätzung (sicher, wahrscheinlich, unsicher) und lässt sich ändern oder abwählen. Erkennt die KI ein Muster, entsteht auf Wunsch gleich eine Regel für künftige Importe.
- **Lernt von dir:** Deine eigenen Zuordnungen dienen (anonymisiert) als Beispiele, damit die Vorschläge zu deiner Art passen.
- Kleinigkeiten: Abstände in Import-Verlauf und -Vorschau korrigiert.

Wie die KI-Zuordnung funktioniert und was gesendet wird: [docs/KI.md](https://github.com/Paixent/finora/blob/main/docs/KI.md)

## Installieren

**Windows:** `Finora_…_x64-setup.exe` herunterladen und starten. Finora ist (noch) nicht mit einem kostenpflichtigen Zertifikat signiert, deshalb zeigt Windows eventuell „Der Computer wurde durch Windows geschützt“. Dann auf **Weitere Informationen** und **Trotzdem ausführen** klicken.

**macOS:** `Finora_…_universal.dmg` herunterladen, öffnen und Finora in den Ordner „Programme“ ziehen. Beim ersten Start meldet macOS, dass die App nicht überprüft werden kann. Dann **Systemeinstellungen → Datenschutz & Sicherheit** öffnen und bei Finora auf **Dennoch öffnen** klicken.

## Updates

Bereits installierte Versionen holen sich dieses Update beim nächsten Start automatisch. Die Update-Pakete sind digital signiert; Finora installiert nur Pakete mit gültiger Signatur.
