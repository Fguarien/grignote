# Grignote

*It nibbles your tokens.* Track what your LLM providers cost and how much of each quota you have left,
in one **web dashboard** and one **macOS menu bar app**. Inspired by, and a design adaptation of,
[CodexBar](https://github.com/steipete/CodexBar) (MIT).

English · [Français](README.fr.md)

Project page: https://grignote.savethemall.app

> **Status: alpha (0.6.0).** It runs every day for its author, but the data contract and the settings may still
> change between minor versions. A minimal generic collector (LiteLLM, OpenRouter) ships in [`collector/`](collector/README.md).

![Grignote web, overview](docs/screenshots/web-overview.png)

*All screenshots use fictitious data (`web/examples/vue.json`).*

## What it does

- **Web dashboard** (`web/`): per-provider cards with used / remaining / limit, quota windows with a pace
  marker (reserve or deficit), spend by period (7 d / 30 d / 90 d / month / all), by model, a daily chart,
  a 12-month token activity map, prepaid balances, alert rules, FR/EN, Auto/Light/Dark, an iPhone view (PWA).
- **Menu bar app** (`menu/`, macOS): two-bar status icon, provider switcher, quota cards, the same Usage & Spend
  dashboard, a status-strip editor, notifications when a quota or a budget threshold is crossed.
- **Provider catalogue**: 113 providers known from CodexBar (API key, web cookie, CLI, OAuth or local modes) can be
  added from the settings; the page tells you which environment variable the collector needs.

| | |
|---|---|
| ![Provider detail](docs/screenshots/web-claude.png) | ![Settings](docs/screenshots/web-settings.png) |

Menu bar app (macOS):

| | |
|---|---|
| ![Menu, light](docs/screenshots/menu-overview-light.png) | ![Menu, dark](docs/screenshots/menu-claude-dark.png) |

## Architecture

```
 provider APIs, CodexBar serve, LiteLLM, ...        a Mac running CodexBar
            │                                              │ POST /api/poste/releve (bearer token)
            ▼                                              ▼
      your collector ──► vue.json ──► web (Rust, port 8080) ──► /api/vue  (browser, OIDC login)
                                          │                  └► /api/barre (menu bar app, alert agents)
                                          └─ params/parametres.json (accounts, groups, alert rules)
```

- `web/` is read-only on your data: it never collects anything and never stores provider credentials.
  The only thing it writes is its settings file.
- [`collector/`](collector/README.md) is a minimal generic collector (LiteLLM, OpenRouter). For anything else the
  collector is yours to write: any process that periodically writes `vue.json` in the documented schema
  ([docs/vue-schema.md](docs/vue-schema.md)). A complete fictitious example is in `web/examples/vue.json`.
- `menu/` reads `/api/barre` from your Grignote server over HTTPS (through `curl`), and can relay what a
  Mac-only CodexBar sees (Claude Max, for instance) to `POST /api/poste/releve`.

## Quick start (web, local trial)

Needs Rust 1.99+. Nothing is sent anywhere; no login in this mode (loopback only).

```bash
cargo build --release -p grignote --locked
GRIGNOTE_AUTH=none GRIGNOTE_BIND=127.0.0.1 \
GRIGNOTE_VUE=web/examples/vue.json GRIGNOTE_PARAMS=/tmp/grignote-params.json \
GRIGNOTE_POSTE=/tmp/grignote-poste.json GRIGNOTE_POSTE_HISTORIQUE=/tmp/grignote-poste.jsonl \
PORT=8080 ./target/release/grignote
# open http://127.0.0.1:8080
```

The example file has a fixed date: for fresh-looking "today" numbers, shift its dates or write your own.

## Collect your data (collector)

```bash
cargo build --release -p grignote-collector --locked
LITELLM_BASE_URL=http://litellm.example.org:4000 LITELLM_API_KEY=... OPENROUTER_API_KEY=... \
  target/release/grignote-collector --out web/data/vue.json      # or --demo for fictitious data
```

LiteLLM and OpenRouter, one run per collection (cron, systemd timer, or `--every`). Configuration file, keys
(environment only), systemd, cron and Docker Compose examples: [collector/README.md](collector/README.md).

## Deploy (web)

```bash
cp web/.env.example web/.env      # fill in the OIDC client and the session secret
mkdir -p web/data web/params && chown 1000:1000 web/params
cp /path/to/your/vue.json web/data/vue.json
docker compose -f web/docker-compose.yml up -d --build
```

Put a TLS reverse proxy in front of port 8080. Configuration is by environment variables:

| Variable | Meaning |
|---|---|
| `BASE_URL` | public URL of the app (builds the OIDC callback) |
| `OIDC_ISSUER`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET` | any OpenID Connect provider with discovery (tested with Authentik) |
| `SESSION_SECRET` | 32+ characters, signs the session cookie |
| `OIDC_REQUIRE_GROUP` | only members of this group get in (deny by default) |
| `OIDC_PUBLIC_PATHS` | paths served without a session, e.g. `/api/barre,/api/alertes` for the menu bar app: **only behind a network filter** |
| `OIDC_TRUSTED_PROXIES` | proxies allowed to set `X-Forwarded-For` (default loopback) |
| `GRIGNOTE_POSTE_TOKEN` | bearer token for the workstation relay; empty = relay closed |
| `GRIGNOTE_VUE`, `GRIGNOTE_PARAMS`, `GRIGNOTE_POSTE`, `GRIGNOTE_POSTE_HISTORIQUE` | file locations |
| `GRIGNOTE_AUTH=none` + `GRIGNOTE_BIND=127.0.0.1` | local trial without login (refuses any other bind address) |
| `OIDC_BREAKGLASS_*`, `OIDC_WAN_EDGE` | optional emergency login, see [docs/break-glass.md](docs/break-glass.md) |

## Menu bar app (macOS)

```bash
cargo build --release -p grignote-menu --locked
./target/release/grignote-menu bundle build/ --install   # assembles "Grignote Menu.app" in build/, signs it, copies it to ~/Applications and adds a login item
```

The app has no built-in server address. It reads, in this order, an environment variable then the macOS
`defaults` domain of the app; without a server URL it shows a "Configure the Grignote server" screen.

| Key (`defaults`) | Variable | Meaning |
|---|---|---|
| `serveur_url` | `GRIGNOTE_URL` | your Grignote server, e.g. `https://grignote.example.org` |
| `etat_url` | `GRIGNOTE_ETAT_URL` | optional status page link |
| `poste_url` | `GRIGNOTE_POSTE_URL` | workstation relay endpoint (default `<serveur_url>/api/poste/releve`) |
| `notes_url` | `GRIGNOTE_NOTES_URL` | release notes link |
| `depot_url`, `depot_libelle` | `GRIGNOTE_DEPOT_URL`, `GRIGNOTE_DEPOT_LIBELLE` | repository link and its label in *About* |
| `aide_secrets` | `GRIGNOTE_AIDE_SECRETS` | text shown to explain where provider secrets live |

A link whose address is not configured is hidden. Example:

```bash
defaults write io.github.fguarien.grignote-menu serveur_url "https://grignote.example.org"
```

The bundle identifier defaults to `io.github.fguarien.grignote-menu` (build variable `GRIGNOTE_BUNDLE_ID`).
The relay uses the `CodexBarCLI` of an installed CodexBar to read what only your Mac can see.
The signing certificate is a local self-signed one, created in a dedicated keychain, so that the code
signature stays stable between builds; nothing is uploaded.

## Data

The web app reads `vue.json`. Schema, endpoints (`/api/vue`, `/api/barre`, `/api/alertes`,
`/api/poste/releve`), the `usage` object and the time-zone parameter are in
[docs/vue-schema.md](docs/vue-schema.md) (French field names, English-readable).

Known limits: days are cut in `Europe/Brussels` (the collector's time zone of the author); the closed table of
~50 time zones is hand-written (no tzdata); the menu app is macOS only.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) (build, tests, versioning rule) and [SECURITY.md](SECURITY.md).
Changes: [CHANGELOG.md](CHANGELOG.md).

## Credits and licence

MIT, see [LICENSE](LICENSE). Grignote adapts the design of **CodexBar** by Peter Steinberger (MIT) and reuses its
provider catalogue and icons; the notice is kept in [NOTICE](NOTICE). Provider names and logos are trademarks of
their owners. This project is independent and not affiliated with CodexBar or any provider.
