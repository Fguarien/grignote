# grignote-collector

A small, generic collector for Grignote. It reads **LiteLLM** and **OpenRouter** and writes the `vue.json`
the web app serves ([schema](../docs/vue-schema.md), [example](../web/examples/vue.json)).

English · [Français](README.fr.md)

Alpha (0.6.0). It is deliberately minimal: two sources, one category, no quota windows. Anything else you track
(cloud bills, CLI quotas, other providers) is yours to add: write `vue.json` yourself, or extend this crate.

## What it collects

| Source | Endpoints | Gives |
|---|---|---|
| **LiteLLM** (proxy, admin key) | `GET /spend/logs?summarize=false&start_date=…&end_date=…`, one call per day, 30 days | spend, requests, failures, input/output tokens, per model and per day |
| **OpenRouter** (management key) | `GET /api/v1/credits`, `GET /api/v1/activity` | prepaid balance; spend, requests, tokens (incl. reasoning) per model and day, last 30 completed UTC days |

Not included, on purpose: the Anthropic and OpenAI usage APIs (organization admin keys, different billing
semantics) — the output format is open, add them if you need them. The collector never asks for message
contents: only the numeric and model-name fields listed in `src/litellm.rs` and `src/openrouter.rs` are read.

The response shapes follow each project's public documentation. The tests use **recorded but fictitious**
responses (`fixtures/`), not captures from a real deployment: if your LiteLLM version answers differently,
open an issue with the (sanitised) shape.

## Install

```bash
cargo build --release -p grignote-collector --locked     # needs Rust 1.99+ and curl at run time
install -m 0755 target/release/grignote-collector /usr/local/bin/
```

or `docker build -f collector/Dockerfile -t grignote-collector .` from the repository root.

## Try it without any key

```bash
grignote-collector --demo --out /tmp/vue.json            # fictitious data, no network
GRIGNOTE_AUTH=none GRIGNOTE_BIND=127.0.0.1 GRIGNOTE_VUE=/tmp/vue.json \
GRIGNOTE_PARAMS=/tmp/grignote-params.json GRIGNOTE_POSTE=/tmp/grignote-poste.json \
GRIGNOTE_POSTE_HISTORIQUE=/tmp/grignote-poste.jsonl PORT=8080 ./target/release/grignote
```

## Configure

A TOML file ([`examples/collector.toml`](examples/collector.toml)) and/or environment variables; the environment wins.
**API keys are never read from the file** (a `key`, `api_key`, `token`, `secret`… entry is refused): the file
names the environment variable that carries the key (`cle_env`).

| Environment variable | Meaning |
|---|---|
| `LITELLM_BASE_URL`, `LITELLM_API_KEY` | LiteLLM proxy and its admin key (enables the source) |
| `OPENROUTER_API_KEY`, `OPENROUTER_BASE_URL` | OpenRouter management key (enables the source); default base `https://openrouter.ai/api/v1` |
| `GRIGNOTE_VUE` | where `vue.json` is written (the web app reads the same variable) |
| `GRIGNOTE_USD_PAR_EUR` | fixed rate, dollars per euro (default 1.08): both sources bill in USD, `vue.json` counts in EUR |
| `GRIGNOTE_COLLECTOR_CONFIG` | path of the TOML file (same as `--config`) |

```
grignote-collector [--config collector.toml] [--out vue.json] [--every SECONDS] [--demo]
```

One run = one collection (cron, systemd timer). `--every N` stays in a loop (containers). Exit code: 0 all good,
1 a source failed (`vue.json` is still written and the failing card carries `erreur`), 2 invalid configuration.
The key travels to `curl` on its standard input, never in `argv`, and never appears in the output or in the URLs.

## Run it every 5 minutes

- systemd: [`examples/grignote-collector.service`](examples/grignote-collector.service) + [`.timer`](examples/grignote-collector.timer)
- cron: [`examples/crontab.example`](examples/crontab.example)
- Docker: [`docker-compose.yml`](docker-compose.yml) (web + collector sharing `./data`), keys in `collector.env` (see
  [`examples/collector.env.example`](examples/collector.env.example))

`vue.json` is written atomically (temporary file, then rename): the web app never reads a half-written file.

## Limits

- Days are **UTC days** (the web app's own "today" can differ for a time zone with an offset).
- LiteLLM: one request per day (30 per run); a proxy with a very large daily volume may truncate `/spend/logs`.
  Cache tokens are not read (0).
- OpenRouter: only `usage` (what OpenRouter bills) is counted, not `byok_usage_inference`. `/activity` needs a
  *management* key; with an ordinary key you still get the balance and the card says why the rest is missing.
- One category (`tokens`), no quota windows, no alert rules.

## Tests

`cargo test -p grignote-collector --locked`: parsers on fictitious fixtures, a fake HTTP layer (no network),
configuration, period arithmetic, and a contract test that checks the output carries every field of
`web/examples/vue.json`'s OpenRouter card.

MIT, see [../LICENSE](../LICENSE).
