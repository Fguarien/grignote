# Security policy

Grignote is alpha software. It reads provider usage data and can hold session cookies and API keys
(in the collector's environment), so please report vulnerabilities privately.

## Reporting

Use GitHub **Security Advisories**: go to the *Security* tab of this repository, then
*Report a vulnerability*. Do not open a public issue and do not post secrets or real usage data.

You should get an answer within about a week. Fixes are released as a patch version and credited in the
changelog unless you prefer otherwise.

## Scope and design notes

- The web app has no write access to provider accounts and never stores API keys: keys are set in the
  collector's environment and the settings page only displays the variable names.
- `/api/barre` and `/api/alertes` are closed by default. Opening them (`OIDC_PUBLIC_PATHS`) is only safe behind
  a network filter.
- `GRIGNOTE_AUTH=none` disables authentication and refuses to start unless the server listens on the loopback
  interface.
- The OIDC client verifies `iss`, `aud`, `exp` and `nonce` but, by design, not the id_token signature (it comes
  straight from the token endpoint over TLS, OpenID Connect Core 3.1.3.7 rule 6).

Supported versions: the latest release only.
