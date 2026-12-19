# Umsätze importieren

Finora liest Kontoauszüge als CSV-Datei. Die Datei bleibt auf deinem Computer, Finora schickt nichts ins Netz.

Der Ablauf ist immer gleich:

1. Unter **Import** die Datei hineinziehen oder anklicken.
2. Finora erkennt das Format und, über die IBAN in der Datei, das Konto. Gibt es das Konto noch nicht, legst du es direkt hier an.
3. Die Vorschau zeigt jede Zeile mit Kategorie und Status. Du kannst einzelne Zeilen abwählen.
4. **Importieren.** Danach kannst du die neuen Buchungen ansehen oder den Import unter *Letzte Importe* rückgängig machen.

## Sparkasse

Im Onlinebanking (Browser) das Konto öffnen, den Zeitraum wählen und unten auf **Export** klicken. Als Format **CSV-CAMT** nehmen. **CSV-MT940** funktioniert auch, enthält aber weniger Angaben (keine Gläubiger-ID, keine Mandatsreferenz).

Die Datei heißt meist `<Datum>-<Kontonummer>-umsatz.CSV`. Sie ist in ISO-8859-15 kodiert und durch Semikolons getrennt; darum musst du dich nicht kümmern, Finora erkennt das selbst.

Vorgemerkte Umsätze („Umsatz vorgemerkt“) überspringt Finora, weil sich Betrag oder Text bis zur Buchung noch ändern können. Sie kommen mit dem nächsten Export.

## Trade Republic (Beta)

In der App oder im Web: **Profil → Transaktionen → Export** (CSV). Finora rechnet Betrag, Gebühr und Steuer zu einer Buchung zusammen und merkt sich die Transaktions-ID, damit ein zweiter Import nichts doppelt anlegt. Zeilen ohne Geldbewegung (z. B. reine Depotumbuchungen) werden übersprungen.

Der Export ist neu und noch nicht an vielen echten Dateien geprüft. Vergleiche nach dem ersten Import den Saldo mit der App. Passt etwas nicht, hilft ein Issue auf GitHub mit einer **anonymisierten** Beispielzeile.

PDF-Abrechnungen und der Abruf per [pytr](https://github.com/pytr-org/pytr) kommen später.

## Andere Banken

Jede CSV mit mindestens **Datum** und **Betrag** (oder getrennten Spalten für Soll und Haben) geht. Finora sucht die Kopfzeile, das Trennzeichen (`;` `,` Tab `|`), die Kodierung und das Zahlenformat selbst und erkennt gängige Spaltennamen wie *Buchungstag*, *Datum*, *Betrag*, *Soll*, *Haben*, *Empfänger*, *Verwendungszweck* und *IBAN*, auf Deutsch und Englisch.

Klappt das nicht, öffnest du in der Vorschau **Spalten zuordnen** und wählst für jedes Feld die passende Spalte, dazu Datumsformat (31.12.2026, 2026-12-31 oder 12/31/2026), Zahlenformat (1.234,56 oder 1,234.56) und die Zeile mit den Überschriften. Die Vorschau aktualisiert sich sofort.

## Duplikate

Finora vergleicht jede Zeile mit den Buchungen, die schon da sind:

| Status | Bedeutung | Vorauswahl |
|---|---|---|
| **neu** | Gibt es noch nicht. | importieren |
| **schon vorhanden** | Gleiches Datum, gleicher Betrag, gleicher Empfänger und Zweck (bei Trade Republic: gleiche Transaktions-ID). | übersprungen |
| **Duplikat?** | Gleicher Betrag, höchstens 3 Tage Abstand und ein ähnlicher Empfänger, oder eine von Hand erfasste Buchung. Typischer Fall: Du hast eine Ausgabe selbst eingetragen und importierst sie später von der Bank. | nicht ausgewählt, du entscheidest |
| **vorgemerkt** | Noch nicht gebucht. | übersprungen |

Zwei gleiche Buchungen am selben Tag (zweimal derselbe Kaffee) bleiben zwei Buchungen: Finora zählt, wie oft eine Buchung in der Datei vorkommt, und vergleicht das mit dem Bestand.

Eine Buchung, die du gelöscht hast, kommt beim nächsten Import nicht wieder. Machst du dagegen einen ganzen Import rückgängig, verschwinden dessen Buchungen und lassen sich neu importieren.

## Kategorien beim Import

Neue Buchungen laufen sofort durch die Regeln (siehe **Kategorien → Regeln**):

- Eigene Regeln zählen vor den mitgelieferten, danach entscheidet die Priorität, dann die genauere Regel (IBAN vor „ist genau“ vor „beginnt mit“ vor „enthält“) und zuletzt der längere Text.
- Überweisungen auf ein anderes eigenes Konto (erkannt an der IBAN) landen in **Umbuchungen** und zählen nicht als Ausgabe.
- Regeln ändern nie eine Kategorie, die du selbst gesetzt hast.

Was übrig bleibt, findest du auf der Übersicht unter „… Buchungen haben noch keine Kategorie“. Wählst du dort eine Kategorie, schlägt Finora eine passende Regel vor.

## Grenzen

- Höchstens 25 MB pro Datei.
- Eine Vorschau gilt bis zum Import oder bis Finora gesperrt wird. Danach die Datei einfach neu wählen.
- Beträge werden in Cent gespeichert, Währungen nicht umgerechnet.
