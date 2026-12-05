# grignote-collector

Collecteur générique minimal pour Grignote. Il lit **LiteLLM** et **OpenRouter** et écrit le `vue.json` que l'appli
web sert ([schéma](../docs/vue-schema.md), [exemple](../web/examples/vue.json)).

[English](README.md) · Français

Alpha (0.6.0). Volontairement minimal : deux sources, une catégorie, pas de fenêtres de quota. Tout le reste
(factures cloud, quotas de CLI, autres fournisseurs) est à ajouter chez vous : écrire `vue.json` vous-même, ou
étendre ce crate.

## Ce qu'il collecte

| Source | Points d'accès | Donne |
|---|---|---|
| **LiteLLM** (proxy, clé admin) | `GET /spend/logs?summarize=false&start_date=…&end_date=…`, un appel par jour, 30 jours | dépense, requêtes, échecs, jetons d'entrée/sortie, par modèle et par jour |
| **OpenRouter** (clé de gestion) | `GET /api/v1/credits`, `GET /api/v1/activity` | solde prépayé ; dépense, requêtes, jetons (raisonnement compris) par modèle et par jour, 30 derniers jours UTC complets |

Volontairement absents : les API d'usage d'Anthropic et d'OpenAI (clés d'administrateur d'organisation, sémantique de
facturation différente) — le format de sortie est ouvert, ajoutez-les au besoin. Le collecteur ne demande jamais le
contenu des messages : seuls les champs numériques et le nom du modèle, listés dans `src/litellm.rs` et
`src/openrouter.rs`, sont lus.

Les formes de réponse suivent la documentation publique de chaque projet. Les tests utilisent des réponses
**enregistrées mais fictives** (`fixtures/`), pas des captures d'un vrai déploiement : si votre version de LiteLLM
répond autrement, ouvrez un ticket avec la forme (anonymisée).

## Installer

```bash
cargo build --release -p grignote-collector --locked     # Rust 1.99+ ; curl à l'exécution
install -m 0755 target/release/grignote-collector /usr/local/bin/
```

ou `docker build -f collector/Dockerfile -t grignote-collector .` depuis la racine du dépôt.

## Essayer sans aucune clé

```bash
grignote-collector --demo --out /tmp/vue.json            # données fictives, aucun réseau
GRIGNOTE_AUTH=none GRIGNOTE_BIND=127.0.0.1 GRIGNOTE_VUE=/tmp/vue.json \
GRIGNOTE_PARAMS=/tmp/grignote-params.json GRIGNOTE_POSTE=/tmp/grignote-poste.json \
GRIGNOTE_POSTE_HISTORIQUE=/tmp/grignote-poste.jsonl PORT=8080 ./target/release/grignote
```

## Configurer

Un fichier TOML ([`examples/collector.toml`](examples/collector.toml)) et/ou des variables d'environnement ; l'environnement
l'emporte. **Aucune clé d'API n'est lue dans le fichier** (une entrée `key`, `api_key`, `token`, `secret`… est
refusée) : le fichier nomme la variable d'environnement qui porte la clé (`cle_env`).

| Variable d'environnement | Sens |
|---|---|
| `LITELLM_BASE_URL`, `LITELLM_API_KEY` | proxy LiteLLM et sa clé admin (active la source) |
| `OPENROUTER_API_KEY`, `OPENROUTER_BASE_URL` | clé de gestion OpenRouter (active la source) ; base par défaut `https://openrouter.ai/api/v1` |
| `GRIGNOTE_VUE` | où `vue.json` est écrit (l'appli web lit la même variable) |
| `GRIGNOTE_USD_PAR_EUR` | taux fixe, dollars par euro (défaut 1,08) : les deux sources facturent en USD, `vue.json` compte en euros |
| `GRIGNOTE_COLLECTOR_CONFIG` | chemin du fichier TOML (comme `--config`) |

```
grignote-collector [--config collector.toml] [--out vue.json] [--every SECONDES] [--demo]
```

Une exécution = une collecte (cron, timer systemd). `--every N` reste en boucle (conteneurs). Code de sortie : 0 tout va
bien, 1 une source a échoué (`vue.json` est quand même écrit, la carte en défaut porte `erreur`), 2 configuration invalide.
La clé passe à `curl` sur son entrée standard, jamais dans `argv`, et ne figure ni dans la sortie ni dans les URL.

## Le lancer toutes les 5 minutes

- systemd : [`examples/grignote-collector.service`](examples/grignote-collector.service) + [`.timer`](examples/grignote-collector.timer)
- cron : [`examples/crontab.example`](examples/crontab.example)
- Docker : [`docker-compose.yml`](docker-compose.yml) (web + collecteur partageant `./data`), clés dans `collector.env`
  (voir [`examples/collector.env.example`](examples/collector.env.example))

`vue.json` est écrit de façon atomique (fichier temporaire puis renommage) : l'appli web ne lit jamais un fichier à moitié écrit.

## Limites

- Les jours sont des **jours UTC** (le « aujourd'hui » de l'appli web peut différer pour un fuseau décalé).
- LiteLLM : une requête par jour (30 par passe) ; un proxy à très gros volume quotidien peut tronquer `/spend/logs`.
  Les jetons de cache ne sont pas lus (0).
- OpenRouter : seul `usage` (ce qu'OpenRouter facture) est compté, pas `byok_usage_inference`. `/activity` exige une clé
  de *gestion* ; avec une clé ordinaire vous gardez le solde et la carte dit pourquoi le reste manque.
- Une catégorie (`tokens`), pas de fenêtres de quota, pas de règles d'alerte.

## Tests

`cargo test -p grignote-collector --locked` : analyseurs sur fixtures fictives, couche HTTP simulée (aucun réseau),
configuration, arithmétique des périodes, et un test de contrat qui vérifie que la sortie porte tous les champs de la
carte OpenRouter de `web/examples/vue.json`.

MIT, voir [../LICENSE](../LICENSE).
