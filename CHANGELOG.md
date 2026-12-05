# Changelog

All notable changes to Grignote (web app and Mac menu bar app) are listed here. One version number
covers both; see [CONTRIBUTING.md](CONTRIBUTING.md#versioning) for the rule. Format:
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versioning: [SemVer](https://semver.org/).
Detailed notes per component (French): [web/CHANGELOG.md](web/CHANGELOG.md), [menu/CHANGELOG.md](menu/CHANGELOG.md).

## [Unreleased]

## [0.6.0] - 2026-12-05

### Added
- `collector/` (`grignote-collector`): a minimal, generic collector that writes `vue.json` from **LiteLLM**
  (`/spend/logs`) and **OpenRouter** (`/credits`, `/activity`). TOML file plus environment variables
  (API keys are read from the environment only), `--demo` mode with fictitious data, example systemd
  unit/timer, cron line and Docker Compose (web + collector), English and French README, CI job and image.

### Changed
- The version of the web app and of the menu app is aligned on 0.6.0 (no functional change in them).
- The menu's no-leak test compares SHA-256 fingerprints instead of listing the forbidden patterns.

## [0.5.0] - 2026-12-05

First public release (alpha).

### Added
- Web: complete *Usage & Spend* (7 d / 30 d / 90 d / month / all, providers and models, daily chart,
  12-month token activity map), live tokens-per-minute curve, `?fuseau=<IANA>` time zone parameter,
  server-side history of the workstation quota windows, Perplexity API credit.
- Menu: provider switcher with CodexBar metrics, vibrancy layers, readable coloured status icon,
  stable code signature, release notes link in *About*.
- Open-source packaging: MIT licence, NOTICE (CodexBar attribution), English and French READMEs,
  CI, security policy, issue templates, `GRIGNOTE_AUTH=none` local mode for the web app.

### Changed
- Web: `/api/barre` and `/api/alertes` are no longer unauthenticated by default
  (`OIDC_PUBLIC_PATHS` opens them); OIDC issuer, trusted proxies and break-glass networks are configured
  only through environment variables, with neutral defaults.

## [0.4.0] - 2026-12-04

### Added
- Web: iPhone view (PWA, sticky tab strip, folding cards), readable errors, French quota window labels.
- Menu: Usage & Spend dashboard, status-strip editor with conditional tokens, 12-month activity map,
  *Merge icons* switch, 7 / 30 / 90 day comparison periods.

## [0.3.0]

Web and Mac app share one version number from here on. Initial CodexBar-style interface.

[Unreleased]: https://github.com/Fguarien/grignote/compare/v0.6.0...HEAD
[0.6.0]: https://github.com/Fguarien/grignote/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/Fguarien/grignote/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/Fguarien/grignote/releases/tag/v0.4.0
