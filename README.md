# KI-Kontingent – COSMIC Panel-Applet

Zeigt im COSMIC-Panel das verbleibende Kontingent von **Claude** (Pro/Max) und
**ChatGPT/Codex** (Plus/Pro) – jeweils für das 5-Stunden-Fenster und das Wochenlimit.

- Zwei Panel-Modi: nur Icon (mit Warnpunkt) oder Prozente je Dienst mit Mini-Balken
- Popup mit Balken, Reset-Zeiten, Abo-Stufe und Fehlerhinweisen
- Einstellungen direkt im Popup (Dienste, Anzeige, Intervall, Schwellen, Benachrichtigung)
- Folgt Theme, Akzentfarbe, Hell/Dunkel, horizontalem und vertikalem Panel
- Deutsch/Englisch je nach `LANG`

**Ausführliche Bedienungsanleitung: [ANLEITUNG.md](ANLEITUNG.md)**

## Voraussetzungen

Das Applet liest die Logins der offiziellen CLIs – es gibt kein eigenes Login:

| Dienst | Datei | Erneuert durch |
|---|---|---|
| Claude | `~/.claude/.credentials.json` | `claude` (Claude Code) |
| ChatGPT/Codex | `~/.codex/auth.json` (ChatGPT-Login) | `codex` |

Tokens werden nur gelesen, nie erneuert oder geschrieben. Ist ein Token abgelaufen,
zeigt das Popup „Anmeldung abgelaufen – `claude`/`codex` einmal starten“; sobald die
CLI ihn erneuert hat, holt das Applet die Daten innerhalb von 30 s automatisch.

## Bauen & Installieren

Build-Abhängigkeiten (Fedora): `cargo just libxkbcommon-devel wayland-devel mesa-libEGL-devel`

Fertige Pakete gibt es unter *Releases*:

```sh
sudo dnf install ./cosmic-applet-ai-quota-*.x86_64.rpm   # Fedora
sudo apt install ./cosmic-applet-ai-quota_*_amd64.deb    # Pop!_OS / Ubuntu 24.04+
```

Aus dem Quellcode:

```sh
just install-local        # nach ~/.local, ohne root
# oder systemweit:
just build-release && sudo just install
# Pakete bauen:
just rpm                  # → dist/*.rpm (cargo-generate-rpm)
just deb                  # → dist/*.deb (im Ubuntu-24.04-Container, podman)
```

Danach: **Einstellungen → Desktop → Panel (oder Dock) → Applets → Applet hinzufügen → „KI-Kontingent“**.

Nach einem Update: `just install-local && just reload-panel`.

## Hinweise

- Datenquellen sind die (nicht offiziell dokumentierten) Endpunkte, die auch die CLIs nutzen:
  `api.anthropic.com/api/oauth/usage` und `chatgpt.com/backend-api/wham/usage`.
- Letzte Werte werden in `~/.cache/cosmic-applet-ai-quota/usage.json` zwischengespeichert
  (nur Prozente und Zeitstempel).
- Einstellungen: `~/.config/cosmic/KubWare.aiquota.CosmicApplet/v1/`
- Logs: `RUST_LOG=cosmic_applet_ai_quota=debug`
- Claude und das OpenAI-Logo sind Marken von Anthropic bzw. OpenAI und dienen hier nur
  der Kennzeichnung des jeweiligen Dienstes.
