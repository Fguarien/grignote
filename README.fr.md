# Grignote

*Ça grignote tes tokens.* Suivez ce que coûtent vos fournisseurs de LLM et ce qu'il reste de chaque quota,
dans un **tableau de bord web** et une **app de barre des menus macOS**. Adaptation du design de
[CodexBar](https://github.com/steipete/CodexBar) (MIT), dont le projet s'inspire.

[English](README.md) · Français

Page du projet : https://grignote.savethemall.app

> **État : alpha (0.6.0).** Le projet tourne tous les jours chez son auteur, mais le contrat de données et les
> réglages peuvent encore changer entre versions mineures. Un collecteur générique minimal (LiteLLM, OpenRouter) est fourni dans [`collector/`](collector/README.fr.md).

![Grignote web, aperçu](docs/screenshots/web-overview.png)

*Toutes les captures utilisent des données fictives (`web/examples/vue.json`).*

## Ce que ça fait

- **Web** (`web/`) : une carte par fournisseur (utilisé / restant / limite), fenêtres de quota avec marqueur de
  rythme (réserve ou déficit), dépenses par période (7 j / 30 j / 90 j / mois / tout), par modèle, graphique
  quotidien, carte d'activité sur 12 mois, soldes prépayés, règles d'alerte, FR/EN, thème Auto/Clair/Sombre, vue iPhone (PWA).
- **Barre des menus** (`menu/`, macOS) : icône à deux jauges, sélecteur de fournisseurs, cartes de quota, même
  tableau Usage & Spend, éditeur de bande, notifications au franchissement d'un seuil de quota ou de budget.
- **Catalogue** : 113 fournisseurs connus de CodexBar (clé API, cookie, CLI, OAuth, local) ajoutables depuis les
  réglages ; la page indique la variable d'environnement dont le collecteur a besoin.

Barre des menus (macOS) :

| | |
|---|---|
| ![Menu, clair](docs/screenshots/menu-overview-light.png) | ![Menu, sombre](docs/screenshots/menu-claude-dark.png) |

## Architecture

```
 API des fournisseurs, CodexBar serve, LiteLLM, ...      un Mac avec CodexBar
            │                                                │ POST /api/poste/releve (jeton porteur)
            ▼                                                ▼
   votre collecteur ──► vue.json ──► web (Rust, port 8080) ──► /api/vue  (navigateur, connexion OIDC)
                                          │                  └► /api/barre (app Mac, agents d'alerte)
                                          └─ params/parametres.json (comptes, séparations, alertes)
```

- `web/` ne fait que lire vos données : il ne collecte rien et ne conserve aucun identifiant de fournisseur.
  Il n'écrit que son fichier de paramètres.
- [`collector/`](collector/README.fr.md) est un collecteur générique minimal (LiteLLM, OpenRouter). Pour le reste, le
  collecteur est à écrire chez vous : tout processus qui écrit périodiquement `vue.json` selon le schéma
  ([docs/vue-schema.md](docs/vue-schema.md)). Un exemple fictif complet : `web/examples/vue.json`.
- `menu/` lit `/api/barre` sur votre serveur Grignote en HTTPS (via `curl`) et peut relayer ce que seul un
  CodexBar du Mac voit (Claude Max par exemple) vers `POST /api/poste/releve`.

## Essai rapide (web, en local)

Rust 1.99+. Rien ne sort de la machine ; aucune connexion dans ce mode (boucle locale seulement).

```bash
cargo build --release -p grignote --locked
GRIGNOTE_AUTH=none GRIGNOTE_BIND=127.0.0.1 \
GRIGNOTE_VUE=web/examples/vue.json GRIGNOTE_PARAMS=/tmp/grignote-params.json \
GRIGNOTE_POSTE=/tmp/grignote-poste.json GRIGNOTE_POSTE_HISTORIQUE=/tmp/grignote-poste.jsonl \
PORT=8080 ./target/release/grignote
# ouvrir http://127.0.0.1:8080
```

## Collecter vos données (collecteur)

```bash
cargo build --release -p grignote-collector --locked
LITELLM_BASE_URL=http://litellm.example.org:4000 LITELLM_API_KEY=... OPENROUTER_API_KEY=... \
  target/release/grignote-collector --out web/data/vue.json      # ou --demo pour des données fictives
```

LiteLLM et OpenRouter, une exécution par collecte (cron, timer systemd, ou `--every`). Fichier de configuration, clés
(environnement seulement), exemples systemd, cron et Docker Compose : [collector/README.fr.md](collector/README.fr.md).

## Déploiement (web)

```bash
cp web/.env.example web/.env      # renseigner le client OIDC et le secret de session
mkdir -p web/data web/params && chown 1000:1000 web/params
cp /chemin/vers/votre/vue.json web/data/vue.json
docker compose -f web/docker-compose.yml up -d --build
```

Mettez un reverse proxy TLS devant le port 8080. Variables d'environnement (liste complète dans le
[README anglais](README.md#deploy-web)) : `BASE_URL`, `OIDC_ISSUER`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET`,
`SESSION_SECRET` (32 caractères minimum), `OIDC_REQUIRE_GROUP`, `OIDC_PUBLIC_PATHS`
(`/api/barre,/api/alertes` pour l'app Mac, **uniquement derrière un filtre réseau**), `GRIGNOTE_POSTE_TOKEN`.
`/api/barre` et `/api/alertes` sont **fermés par défaut**.

## App de barre des menus (macOS)

```bash
cargo build --release -p grignote-menu --locked
./target/release/grignote-menu bundle build/ --install   # assemble dans build/, signe, copie dans ~/Applications
```

L'app n'embarque aucune adresse de serveur. Elle lit une variable d'environnement, puis le domaine `defaults`
de macOS ; sans adresse, elle affiche un écran « Configurer le serveur Grignote ».

```bash
defaults write io.github.fguarien.grignote-menu serveur_url "https://grignote.example.org"
```

Clés : `serveur_url` (`GRIGNOTE_URL`), `etat_url`, `poste_url` (défaut `<serveur_url>/api/poste/releve`),
`notes_url`, `depot_url`, `depot_libelle`, `aide_secrets` (variables `GRIGNOTE_<CLÉ en majuscules>`). Un lien sans
adresse configurée est masqué. Identifiant de bundle par défaut : `io.github.fguarien.grignote-menu`.

## Données

Le web lit `vue.json`. Schéma, routes et paramètres : [docs/vue-schema.md](docs/vue-schema.md). Limites connues :
les jours sont coupés en `Europe/Brussels` ; la table de ~50 fuseaux est écrite à la main ; l'app Mac n'existe
que sous macOS.

## Contribuer, licence

[CONTRIBUTING.md](CONTRIBUTING.md) (build, tests, règle de version), [SECURITY.md](SECURITY.md),
[CHANGELOG.md](CHANGELOG.md). Licence MIT ([LICENSE](LICENSE)). Grignote adapte le design de **CodexBar**
(Peter Steinberger, MIT) et reprend son catalogue et ses icônes ; la notice est conservée dans [NOTICE](NOTICE).
Les noms et logos des fournisseurs appartiennent à leurs propriétaires. Projet indépendant, sans lien avec CodexBar
ni avec aucun fournisseur.
