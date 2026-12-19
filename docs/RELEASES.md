# Neue Version veröffentlichen

Installierte Finora-Apps prüfen beim Start `latest.json` im neuesten GitHub Release. Eine neue Version erscheint also bei allen, sobald ein Release veröffentlicht ist.

## Einmalig: Signaturschlüssel als Secret hinterlegen

Update-Pakete werden signiert. Den öffentlichen Schlüssel kennt die App (`src-tauri/tauri.conf.json` → `plugins.updater.pubkey`), den privaten braucht GitHub zum Signieren:

1. Im Repository **Settings → Secrets and variables → Actions → New repository secret** öffnen.
2. Name: `TAURI_SIGNING_PRIVATE_KEY`
3. Wert: der Inhalt der privaten Schlüsseldatei (eine lange Zeile).
4. **Add secret**.

Der Schlüssel hat kein Passwort. Bewahre eine Kopie sicher auf: Geht er verloren, können bestehende Installationen keine Updates mehr annehmen und müssten Finora einmal von Hand neu installieren (mit einem neuen Schlüsselpaar).

Neues Schlüsselpaar erzeugen (nur falls nötig):

```bash
npx tauri signer generate --ci -w finora-updater.key
# Inhalt von finora-updater.key.pub nach tauri.conf.json → plugins.updater.pubkey
# Inhalt von finora-updater.key als Secret TAURI_SIGNING_PRIVATE_KEY
```

## Version veröffentlichen

```bash
npm run version:sync -- 0.2.0     # setzt die Version in allen Dateien
git commit -am "Version 0.2.0"
git tag v0.2.0
git push && git push --tags
```

Der Workflow **Release** prüft, dass Tag und Version passen, baut Windows (NSIS) und macOS (Universal), signiert die Update-Pakete, lädt alles samt `latest.json` hoch und gibt das Release frei. Alternativ lässt er sich unter *Actions → Release → Run workflow* starten; dann wird der Tag aus der Version in `package.json` erzeugt.

## Voraussetzungen für Updates

- Das Repository muss **öffentlich** sein, sonst kann die App `latest.json` nicht ohne Anmeldung laden.
- Jedes veröffentlichte Release muss die Updater-Dateien enthalten, weil die App immer `releases/latest` abfragt.
