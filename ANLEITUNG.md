# Anleitung – KI-Kontingent für COSMIC

Das Applet zeigt im COSMIC-Panel, wie viel von deinem **Claude**- (Pro/Max) und
**ChatGPT/Codex**-Abo (Plus/Pro/Team) noch übrig ist – jeweils für das
**5-Stunden-Fenster** und das **Wochenlimit**.

---

## 1. Voraussetzungen

- COSMIC Desktop (getestet mit cosmic-panel 1.11 auf Fedora 45)
- Mindestens eine der beiden offiziellen CLIs, **mit Abo-Login** angemeldet:

| Dienst | CLI | Anmelden mit | Datei, die das Applet liest |
|---|---|---|---|
| Claude | Claude Code (`claude`) | `claude` → `/login` mit dem Claude-Konto | `~/.claude/.credentials.json` |
| ChatGPT/Codex | Codex CLI (`codex`) | `codex login` → „Sign in with ChatGPT“ | `~/.codex/auth.json` |

Ein reiner API-Key-Login (z. B. `OPENAI_API_KEY`) hat kein Abo-Kontingent und wird
nicht angezeigt. Abweichende Konfigurationsordner über `CLAUDE_CONFIG_DIR` bzw.
`CODEX_HOME` werden berücksichtigt, wenn sie in der Sitzung gesetzt sind.

---

## 2. Installation

### Fedora / RPM-basiert
```sh
sudo dnf install ./cosmic-applet-ai-quota-<version>.x86_64.rpm
```

### Pop!_OS / Ubuntu / Debian
```sh
sudo apt install ./cosmic-applet-ai-quota_<version>_amd64.deb
```
Das .deb ist auf Ubuntu 24.04 gebaut und läuft auf Pop!_OS 24.04 und neuer.

### Signaturen prüfen (optional)
Zum Release gehören `KubWare-signing-key.asc` (öffentlicher Schlüssel),
`SHA256SUMS` und `SHA256SUMS.asc`:
```sh
gpg --import KubWare-signing-key.asc
gpg --verify SHA256SUMS.asc SHA256SUMS      # Prüfsummendatei echt?
sha256sum -c SHA256SUMS --ignore-missing    # Pakete unverändert?
sudo rpm --import KubWare-signing-key.asc   # Fedora: danach prüft rpm/dnf die Paketsignatur
rpm --checksig cosmic-applet-ai-quota-*.rpm
```

### Aus dem Quellcode (ohne root)
```sh
just install-local
```
Benötigt Rust ≥ 1.90, `just`, `libxkbcommon-devel` (bzw. `libxkbcommon-dev`).

---

## 3. Applet zum Panel hinzufügen

1. **Einstellungen** öffnen → **Desktop** → **Panel** (oder **Dock**)
2. **Applets** → **Applet hinzufügen**
3. **„KI-Kontingent“** auswählen und in den gewünschten Bereich ziehen

Taucht der Eintrag nicht auf, die Einstellungen einmal schließen und neu öffnen.

---

## 4. Die Anzeige

### Panel – Modus „Prozent je Dienst“ (Standard)

```
 ✳ 5h 75 %  W 68 %     ⊛ 5h 100 %  W 97 %
```
- Logo des Dienstes, danach **5h** (5-Stunden-Fenster) und **W** (Woche)
- Ab Panelgröße „S“ zusätzlich kleine Balken unter den Werten
- Im senkrechten Panel / Dock: Logo, darunter die beiden Werte ohne „%“
- **–** bedeutet: noch keine Daten (z. B. Anmeldung abgelaufen)

### Panel – Modus „Nur Icon“
Ein Tacho-Symbol. Ein **farbiger Punkt** erscheint, sobald ein Wert unter die
Warnschwelle (gelb) oder die kritische Schwelle (rot) fällt.

### Farben
| Farbe | Bedeutung |
|---|---|
| normal / Akzentfarbe | genug Kontingent |
| Warnfarbe (gelb) | unter der Warnschwelle (Standard 25 %) |
| Fehlerfarbe (rot) | unter der kritischen Schwelle (Standard 10 %) |
| ausgegraut | Wert ist veraltet (letzte Aktualisierung zu lange her oder Fehler) |

Die Farben kommen aus deinem COSMIC-Theme und passen sich Hell/Dunkel und der
Akzentfarbe an. Beim Darüberfahren zeigt ein Tooltip alle Werte als Text.

### Popup (Klick auf das Applet)
- Pro Dienst eine Karte mit Abo-Stufe (z. B. „Pro“, „Max 5x“, „Plus“),
  zwei Balken und dem Zeitpunkt des nächsten Resets
- **↻** aktualisiert sofort
- **Nutzung im Browser öffnen** öffnet die Nutzungsseiten von Claude und ChatGPT
- **Einstellungen …** öffnet die Einstellungsseite

---

## 5. Einstellungen (im Popup)

| Einstellung | Wirkung |
|---|---|
| **Dienste** → Claude / ChatGPT · Codex | Dienst komplett ein/aus (Abruf, Menü, Panel) |
| **Panel** → *Dienst* „Im Panel anzeigen“ | Nur Panelanzeige; im Menü bleibt der Dienst sichtbar. Beispiel: nur Claude im Panel, beide im Menü |
| **Anzeige** | „Nur Icon“ oder „Prozent je Dienst“ |
| **Im Panel zeigen** | Beide Fenster, nur 5 Std. oder nur Woche |
| **Wert** | Verbleibend (Standard) oder Verbraucht |
| **Farbige Logos** | Claude-Logo in Markenfarbe oder in Panel-Vordergrundfarbe |
| **Intervall** | Abrufintervall 1 / 5 / 10 / 15 Minuten |
| **Warnung unter / Kritisch unter** | Schwellen für die Farben |
| **Benachrichtigen** | Desktop-Benachrichtigung, wenn ein Limit kritisch wird (einmal pro Reset-Zeitraum) |

Änderungen gelten sofort. Gespeichert wird in
`~/.config/cosmic/KubWare.aiquota.CosmicApplet/v1/`.

---

## 6. Hinweise & Fehlerbehebung

| Meldung / Verhalten | Lösung |
|---|---|
| „Anmeldung abgelaufen – `claude`/`codex` einmal starten.“ | Die jeweilige CLI kurz starten; sie erneuert ihren Login. Das Applet bemerkt das innerhalb von 30 Sekunden. |
| „Nicht angemeldet“ | In der CLI mit dem Abo-Konto anmelden (siehe Abschnitt 1). |
| „Zugriff verweigert“ | In der CLI ab- und wieder anmelden. |
| „Zu viele Anfragen“ | Der Dienst bremst; das Applet wartet automatisch länger (max. 30 min). Intervall ggf. erhöhen. |
| Werte ausgegraut mit „Stand: vor …“ | Letzter bekannter Wert, aktuelle Abfrage gescheitert (Netz, Login). |
| Applet bleibt leer / alte Version nach Update | Panel neu laden: `pkill -x cosmic-panel` (startet automatisch neu). |

**Datenschutz:** Das Applet liest die Login-Tokens der CLIs nur, es erneuert, ändert
oder speichert sie nie und schreibt sie nicht ins Log. Abgefragt werden ausschließlich
`api.anthropic.com` und `chatgpt.com`. Zwischengespeichert werden nur Prozentwerte und
Zeitstempel in `~/.cache/cosmic-applet-ai-quota/usage.json`.

**Hinweis:** Die Endpunkte sind nicht offiziell dokumentiert (es sind dieselben, die
die CLIs verwenden). Ändern Anthropic oder OpenAI das Format, zeigt das Applet
„Unerwartete Antwort des Servers“, bis es angepasst wird.

**Fehlersuche mit Log:**
```sh
pkill -f bin/cosmic-applet-ai-quota
RUST_LOG=cosmic_applet_ai_quota=debug cosmic-applet-ai-quota
```
(Außerhalb des Panels gestartet zeigt es nichts an, schreibt aber die Abruf-Logs.)

---

## 7. Deinstallation

```sh
sudo dnf remove cosmic-applet-ai-quota      # Fedora
sudo apt remove cosmic-applet-ai-quota      # Pop!_OS / Ubuntu
just uninstall-local                        # lokale Installation
```
Vorher das Applet in den Panel-Einstellungen entfernen. Optional aufräumen:
`~/.config/cosmic/KubWare.aiquota.CosmicApplet` und `~/.cache/cosmic-applet-ai-quota`.
