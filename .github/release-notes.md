## Neu in Finora 0.2.0

- **Umsätze importieren:** CSV-Export der Sparkasse (CSV-CAMT oder MT940), Trade Republic (Beta) oder jeder anderen Bank hineinziehen. Finora erkennt Konto und Format, zeigt eine Vorschau und überspringt Duplikate und vorgemerkte Umsätze. Jeder Import lässt sich rückgängig machen.
- **Konten:** Girokonto, Tagesgeld, Kreditkarte, Bargeld, PayPal, Depot, jeweils mit Saldo.
- **Umsätze:** suchen, filtern, mehrere auf einmal zuordnen, Bargeld von Hand erfassen.
- **Kategorien und Regeln:** 44 Kategorien mit Unterkategorien und 84 Regeln für gängige Geschäfte sind dabei. Eigene Regeln nach Empfänger, Verwendungszweck oder IBAN. Umbuchungen zwischen eigenen Konten erkennt Finora selbst.
- **Übersicht:** Monatssaldo, Einnahmen und Ausgaben im Vergleich zum Vormonat, Ausgaben nach Kategorie.

Anleitung zum Export bei Sparkasse und Trade Republic: [docs/IMPORT.md](https://github.com/Paixent/finora/blob/main/docs/IMPORT.md)

## Installieren

**Windows:** `Finora_…_x64-setup.exe` herunterladen und starten. Finora ist (noch) nicht mit einem kostenpflichtigen Zertifikat signiert, deshalb zeigt Windows eventuell „Der Computer wurde durch Windows geschützt“. Dann auf **Weitere Informationen** und **Trotzdem ausführen** klicken.

**macOS:** `Finora_…_universal.dmg` herunterladen, öffnen und Finora in den Ordner „Programme“ ziehen. Beim ersten Start meldet macOS, dass die App nicht überprüft werden kann. Dann **Systemeinstellungen → Datenschutz & Sicherheit** öffnen und bei Finora auf **Dennoch öffnen** klicken.

## Updates

Bereits installierte Versionen holen sich dieses Update beim nächsten Start automatisch. Die Update-Pakete sind digital signiert; Finora installiert nur Pakete mit gültiger Signatur.
