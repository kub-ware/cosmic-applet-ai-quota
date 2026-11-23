# COSMIC AI-Quota Applet – Umsetzungsplan

Panel-Applet für den COSMIC Desktop, das das verbleibende Kontingent von
**Claude** (Pro/Max) und **ChatGPT/Codex** (Plus/Pro) anzeigt –
jeweils für das **5-Stunden-Fenster** und das **Wochenlimit**.

---

## 1. Ziele & Anforderungen

| # | Anforderung | Umsetzung |
|---|---|---|
| A1 | Konfigurierbar, welche Abos angezeigt werden | `providers` in cosmic-config, Toggle pro Dienst im Popup |
| A2 | Immer 5h- und Wochen-Restlimit | Datenmodell `QuotaWindow { remaining_pct, resets_at }` × 2 pro Dienst |
| A3 | Umschaltbare Anzeige: nur Icon **oder** Prozente pro Dienst | `DisplayMode::{Icon, Percent}` |
| A4 | Rust, COSMIC-Ästhetik | `libcosmic` (iced), Theme-Farben/Radien/Typo aus `cosmic::theme` |
| A5 | Claude- bzw. OpenAI/Codex-Logo | Eingebettete SVGs, symbolische (monochrome) + farbige Variante |
| A6 | Hinzufügbar über Einstellungen → Desktop → Panel → Applets | `.desktop`-Datei mit `X-CosmicApplet=true` |

---

## 2. Technologie-Stack

- **libcosmic** (git, Features `applet`, `tokio`, `wayland`) – Applet-Runtime, Widgets, Theme
- **tokio** + **reqwest** (`rustls-tls`, `json`) – HTTP
- **serde / serde_json** – Credentials & API-Antworten
- **chrono** – Reset-Zeitpunkte, relative Zeitangaben
- **cosmic-config** (`CosmicConfigEntry`-Derive) – persistente Einstellungen, Live-Reload
- **notify** – Watcher auf Credential-Dateien (Token-Wechsel sofort erkennen)
- **i18n-embed + fluent** – Deutsch/Englisch
- **just** – Build/Install (wie alle COSMIC-Applets)

Ausgangspunkt: offizielles Template `pop-os/cosmic-applet-template` (cargo-generate).

---

## 3. Datenquellen

> Beide Endpunkte sind **inoffiziell** (werden von den jeweiligen CLIs selbst
> genutzt). Phase 0 verifiziert Format und Stabilität; das Provider-Trait
> kapselt alles, damit Änderungen lokal bleiben.

### 3.1 Claude
- **Token:** `~/.claude/.credentials.json` → `claudeAiOauth.accessToken`
  (+ `expiresAt`, `subscriptionType`, `rateLimitTier` für Plan-Anzeige „Max 5x“ etc.)
- **Request:** `GET https://api.anthropic.com/api/oauth/usage`
  Header: `Authorization: Bearer <token>`, `anthropic-beta: oauth-2025-04-20`
- **Antwort (erwartet):** `five_hour.utilization` (0–100), `five_hour.resets_at`,
  `seven_day.utilization`, `seven_day.resets_at`, optional `seven_day_opus` / `seven_day_sonnet`
- **Rest:** `remaining = 100 − utilization`

### 3.2 ChatGPT / Codex
- **Token:** `~/.codex/auth.json` → `tokens.access_token`, `tokens.account_id`
- **Request:** `GET https://chatgpt.com/backend-api/wham/usage`
  Header: `Authorization: Bearer <token>`, `ChatGPT-Account-Id: <account_id>`
- **Antwort (erwartet):** `plan_type`, `rate_limit.primary_window` (5h) und
  `rate_limit.secondary_window` (Woche) mit `used_percent`, `limit_window_seconds`,
  `reset_after_seconds` / `reset_at`
- ~~Offline-Fallback über `~/.codex/sessions/*.jsonl`~~ – **entfällt** (Phase 0: Codex ≥ 0.16x
  speichert keine Rate-Limits mehr lokal). Stattdessen: Ablaufzeit aus dem JWT (`exp`)
  lokal prüfen, Plan aus dem `id_token`, letzte Werte im Cache.

### 3.3 Sicherheitsregeln
- Tokens werden **nur gelesen**, nie geschrieben, nie geloggt.
- **Kein eigener Token-Refresh** – ein Refresh würde den Refresh-Token rotieren
  und die Login-Session der CLI zerstören. Bei abgelaufenem Token:
  Status „Anmeldung abgelaufen – `claude` / `codex` einmal starten“.
- Keine Telemetrie, Requests nur an die zwei Endpunkte oben.

---

## 4. Architektur

```
src/
├── main.rs            # cosmic::applet::run::<AiQuotaApplet>(())
├── app.rs             # Application-Impl: Message, update(), view(), view_window()
├── config.rs          # Config (CosmicConfigEntry), Versionierung
├── model.rs           # ProviderKind, QuotaWindow, ProviderStatus, Severity
├── providers/
│   ├── mod.rs         # trait QuotaProvider { async fn fetch() -> Result<Usage> }
│   ├── claude.rs
│   └── codex.rs       # inkl. JSONL-Fallback
├── widgets/
│   ├── panel.rs       # Panel-Button: Icon- bzw. Prozent-Modus, horizontal/vertikal
│   ├── quota_bar.rs   # Fortschrittsbalken mit Schwellenfarben
│   └── popup.rs       # Popup-Inhalt + Einstellungsseite
├── icons.rs           # include_bytes!-SVGs → widget::icon::from_svg_bytes
└── i18n.rs
i18n/{de,en}/cosmic_applet_ai_quota.ftl
res/
├── icons/  claude-symbolic.svg, openai-symbolic.svg, ai-quota-symbolic.svg (+ farbig)
└── <APP_ID>.desktop
justfile
```

### 4.1 Datenfluss
1. `subscription()` → `time::every(refresh_interval)` + `notify`-Watcher + Config-Watcher
2. Tick → `Task::perform(provider.fetch())` pro aktivem Dienst (parallel)
3. `Message::Fetched(kind, Result<Usage>)` → State aktualisieren, Zeitstempel setzen
4. `view()` rendert Panel, `view_window()` das Popup
5. Bei HTTP 429/5xx: exponentielles Backoff (max. 30 min), letzter Wert bleibt sichtbar (ausgegraut + „Stand: 14:02“)

### 4.2 Konfiguration (`cosmic-config`, Version 1)
```rust
pub struct Config {
    pub providers: Vec<ProviderEntry>,   // { kind: Claude|Codex, enabled: bool }
    pub display_mode: DisplayMode,       // Icon | Percent
    pub panel_windows: PanelWindows,     // Both | FiveHour | Week
    pub show_as: ShowAs,                 // Remaining (Default) | Used
    pub colored_logos: bool,             // farbig vs. symbolisch (Theme-Farbe)
    pub refresh_secs: u32,               // Default 300, min 60
    pub warn_pct: u8,                    // Default 25 → Warnfarbe
    pub critical_pct: u8,                // Default 10 → Fehlerfarbe
    pub notify_on_critical: bool,        // Desktop-Benachrichtigung
}
```
APP_ID (Platzhalter, vor Release festlegen): `KubWare.aiquota.CosmicApplet`

---

## 5. UI-Konzept (siehe Mockup)

### 5.1 Panel – Modus „Icon“
- Ein symbolisches Gauge-Icon, Größe aus `core.applet.suggested_size()`.
- Kleiner Statuspunkt (Warn-/Fehlerfarbe), sobald irgendein Fenster unter die Schwelle fällt.
- Klick öffnet Popup.

### 5.2 Panel – Modus „Prozent“
- Pro aktivem Dienst: Logo + zwei Werte `5h 62 % · W 81 %`
  (bzw. nur einer, je nach `panel_windows`).
- Unter den Zahlen zwei 2-px-Mini-Balken (bei Panelhöhe ≥ 40 px).
- Vertikales Panel (Dock links/rechts): Logo, darunter die Zahlen gestapelt ohne „%“.
- Werte färben sich nach Schwelle (Theme-`warning` / `destructive`).

### 5.3 Popup
- Kopf: Titel „KI-Kontingent“, Aktualisieren-Button, Zeit der letzten Aktualisierung.
- Je Dienst eine Karte (`cosmic::widget::settings::section`):
  Logo, Name, Plan (z. B. „Max 5x“, „Plus“), zwei Balken mit Restprozent und
  „Reset in 2 Std 14 Min“ / „Reset Do 09:00“.
- Fehlerzustände inline (abgelaufen, offline, kein Login).
- Fuß: „Einstellungen…“ → zweite Popup-Seite.

### 5.4 Einstellungsseite (im Popup)
- Dienste ein/aus (Toggler)
- Panelanzeige: Segmented Button `Icon | Prozent`
- Im Panel zeigen: `Beide | 5 Std | Woche`
- Wert: `Verbleibend | Verbraucht`
- Logos farbig (Toggler), Aktualisierungsintervall (Dropdown 1/5/10/15 min)
- Warnschwellen, Benachrichtigung

### 5.5 Ästhetik
- Ausschließlich Theme-Werte: `theme.cosmic().accent_color()`, `warning`, `destructive`,
  `corner_radii`, `space_*` – damit Hell/Dunkel und Akzentfarbe automatisch passen.
- Symbolische Logos werden mit der Panel-Vordergrundfarbe eingefärbt (`.symbolic(true)`).
- Logos: offizielle Marken-SVGs der Hersteller verwenden (Markenrichtlinien beachten,
  keine Veränderung außer Monochrom-Variante); nicht im Repo „nachzeichnen“.

---

## 6. Integration in COSMIC

`res/KubWare.aiquota.CosmicApplet.desktop`:
```ini
[Desktop Entry]
Name=AI Quota
Name[de]=KI-Kontingent
Comment=Remaining Claude / ChatGPT plan limits
Comment[de]=Verbleibendes Claude-/ChatGPT-Kontingent
Type=Application
Exec=cosmic-applet-ai-quota
Icon=KubWare.aiquota.CosmicApplet-symbolic
Terminal=false
Categories=COSMIC;
Keywords=COSMIC;Applet;Claude;ChatGPT;Codex;Quota;
NoDisplay=true
X-CosmicApplet=true
X-CosmicHoverPopup=Auto
X-OverflowPriority=10
```
`justfile`:
- `just build-release`
- `just install` → Binary nach `/usr/bin`, `.desktop` nach `/usr/share/applications`, Icon nach `/usr/share/icons/hicolor/scalable/apps`
- `just install-local` → `~/.local/bin` + `~/.local/share/...` (Panel-Neustart: `pkill cosmic-panel`)
- Später: RPM-Spec (Fedora/COPR) bzw. Flatpak nicht sinnvoll (Zugriff auf `~/.claude`, `~/.codex`).

Danach erscheint das Applet unter **Einstellungen → Desktop → Panel → Applets → Applet hinzufügen**.

---

## 7. Phasen

| Phase | Inhalt | Ergebnis |
|---|---|---|
| **0 – Spike** ✅ | CLI-Testbinary: beide Endpunkte abfragen, JSON-Format dokumentieren, Fehlerfälle (abgelaufen, 401, 429) provozieren | `docs/api-notes.md`, Fixtures für Tests |
| **1 – Gerüst** | Template generieren, `.desktop`, Install-Recipe, leeres Applet im Panel | Applet hinzufügbar |
| **2 – Provider** | `QuotaProvider`-Trait, Claude + Codex, JSONL-Fallback, Unit-Tests mit Fixtures | Daten im Log |
| **3 – Panel-UI** | Icon- und Prozent-Modus, horizontal/vertikal, Schwellenfarben, Tooltip | Panelanzeige fertig |
| **4 – Popup** | Karten, Balken, Reset-Zeiten, Fehlerzustände, Refresh | Popup fertig |
| **5 – Settings** | cosmic-config, Einstellungsseite, Live-Reload | Konfigurierbar |
| **6 – Feinschliff** | i18n de/en, Benachrichtigung bei kritischem Limit, Backoff, Hell/Dunkel-Test, Panelgrößen XS–XL | Release 0.1 |
| **7 – Paketierung** | RPM-Spec, README, Screenshots | Installierbar |

---

## 8. Risiken

| Risiko | Gegenmaßnahme |
|---|---|
| Inoffizielle Endpunkte ändern sich | Provider gekapselt, tolerante Deserialisierung (`#[serde(default)]`), Fehlermeldung statt Absturz, JSONL-Fallback für Codex |
| Token abgelaufen, CLI länger nicht genutzt | Klarer Hinweis im Popup; kein eigener Refresh |
| Rate-Limiting der Usage-Endpunkte | Default 5 min, min. 60 s, Backoff |
| libcosmic-API ist noch in Bewegung | Git-Rev in `Cargo.lock` pinnen, gegen installierte COSMIC-Version (1.11) testen |
| Markenrechte an Logos | Offizielle Assets, nur für Identifikation, nicht im Applet-Icon selbst |
