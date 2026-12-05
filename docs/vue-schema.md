# Grignote — data schema and HTTP API / Schéma des données et API HTTP

> Reference (in French, field names are French). Produced by a collector; the repo ships a minimal generic one (`collector/`: LiteLLM, OpenRouter), the rest of this schema describes what a fuller collector can add.

## Schéma ajouté à `/api/barre` (et `/api/vue`) — pour l'app Mac `grignote-menu` et les widgets de barre

Tous les champs sont **ajoutés** : aucun champ existant n'est retiré ni renommé. Un champ absent ou `null` = la source
ne le donne pas (rien n'est inventé). Par entrée de `fournisseurs[]` :

| Champ | Sens |
|---|---|
| `compte` | e-mail / identifiant du compte (CodexBar `identity.accountEmail`) ; absent si la source n'en donne pas |
| `plan` | libellé du forfait (CodexBar `identity.plan`, ex. « Max 20x » quand le compte est en OAuth) |
| `maj` | ISO du relevé de ce fournisseur (CodexBar `updatedAt`) |
| `couleur` | couleur d'accent CodexBar (`#RRGGBB`) quand fournie |
| `icone` | chemin de l'icône (`icons/<id>.svg`) |
| `fenetres[].libelle`, `utilise_pct` | inchangés |
| `fenetres[].restant_pct` | % restant |
| `fenetres[].remise` | ISO de la remise à zéro ; `remise_dans_s` : secondes restantes à la requête |
| `fenetres[].duree_min` | durée de la fenêtre en minutes, **seulement si connue** : libellé « Weekly »/« week » = 10080, « Session » = 300, mensuel (libellé « monthly » ou remise le 1er du mois à 00:00 UTC) = jours du mois précédent × 1440 |
| `fenetres[].attendu_pct`, `ecart_pct` | rythme CodexBar (`UsagePace.weekly`) : % attendu à cet instant et écart ; **`ecart_pct` < 0 = réserve, > 0 = déficit** ; présents seulement avec `remise` + `duree_min` |
| `fenetres[].tient_jusqu_a_remise` | `true` = « Lasts until reset » ; sinon `epuise_dans_s` = « Runs out in … » |
| `jetons.aujourdhui`, `jetons["30j"]` | jetons (entrée + sortie) du jour et des 30 derniers jours |
| `jetons.entree`, `sortie`, `cache_lu`, `cache_ecrit`, `raisonnement` | ventilation 30 j (LiteLLM/OpenRouter/Infomaniak ; 0 si la source ne distingue pas) |
| `renouvellement` | ISO du renouvellement du forfait (fenêtre « plan » : ex. Mistral « Monthly Plan ») |
| `credits_remise` | `{disponibles: n, delais: [ISO…]}` — « Limit Reset Credits », **seulement si CodexBar serve publie `credits`** (jamais le cas aujourd'hui : serve 0.84 ne les expose pas) |
| `jours_couverts` | jours (sur 30) où ce fournisseur a une consommation relevée |
| `tarification` | `"tarife"` (montant en €), `"non_tarife"` (jetons sans montant), `"non_mesure"` (rien), `"estime"` (montant calculé, ex. Hetzner au tarif courant) |

`/api/vue` ajoute en plus `depenses` : `{"7j": …, "30j": …}`, chacun `{periode, total_eur, jetons, abonnements{total,
avec_depense}, couverture{jours, sur}, tarifes, non_tarifes, non_mesures, estimes, par_fournisseur[], par_jour[]}` et,
pour `30j` seulement, `par_modele[]` et `jetons_detail{}` ; `version_app`. `/api/barre` reprend `depenses` et `taux`.

`categories` (ordre) : séparations **effectives** (paramètres appliqués) dans l'ordre choisi, avec `nom_fr`/`nom_en` et
la liste d'ids de leurs comptes ; `fournisseurs[].categorie` en porte l'id. `masques` : ids des comptes masqués dans les
Réglages (ils sont **absents** de `fournisseurs`) ; l'agent Mac peut les ignorer ou les afficher à part.

**Données que les sources ne donnent pas** : détail horaire (tout est agrégé par jour : section « Hourly » absente) ;
`credits_remise` (non publié par serve 0.84) ; `compte`/`plan` « Max 20x » et fenêtres Session/Weekly de Claude (le serve
du serveur lit l'Admin API, pas l'OAuth du compte : seul le CodexBar du poste les voit) ; OpenCode, z.ai/GLM,
Perplexity, LiteLLM, TypeSafe, Kimi Code ne sont pas dans le snapshot serve (non activés côté serveur) ; période « All »
(la série de 30 jours borne le graphique).

## Usage & Spend (`usage`) — pour l'app Mac et le web

Objet racine `usage` de `/api/vue` et `/api/barre`, calculé par `src/usage.rs` APRÈS masques et réglages (carte masquée = absente ;
la passerelle LiteLLM est exclue, son trafic est déjà dans les cartes des fournisseurs). Source : `historique[]` de chaque carte
(le collecteur, un fichier par jour, 365 j), retiré de la sortie publique. Jours = jours du relevé, **Europe/Brussels** (`fuseau`).
Absent tant que le relevé n'a pas écrit d'historique.

```
usage{ fuseau, conservation_jours:365, aujourdhui:"YYYY-MM-DD",
  periodes{ "7j"|"30j"|"90j"|"mois"|"tout": {          # 7j/30j/90j = jours COMPLETS précédant aujourd'hui ; mois = 1er..aujourd'hui ; tout = 1er jour relevé..aujourd'hui
      debut, fin, eur, total_eur (=eur), jetons, requetes,
      jetons_detail{entree,sortie,cache_lu,cache_ecrit,raisonnement},
      abonnements{total,avec_depense}, couverture{jours,sur},   # jours relevés / jours de la période
      tarification{tarifes,non_tarifes,non_mesures,estimes},
      par_fournisseur[{id,nom,couleur,icone,eur,jetons,requetes,tarification,modeles[{modele,eur,jetons,requetes}]}],   # trié par eur
      par_modele[{modele,fournisseur_id,fournisseur,eur,jetons,requetes}] } },
  jours[{ jour, total_eur, jetons, requetes, jetons_detail{..},                # 365 j, jours RELEVÉS seulement
          par_fournisseur{<id>:{eur,jetons,requetes}},
          par_modele[{modele,fournisseur_id,fournisseur,eur,jetons,requetes}] }],   # « Models for this day » : toujours présent (tableau, vide si aucune ventilation), trié par eur
  heatmap{ sur:365, jours_releves, total_jetons, jours[{jour,jetons}] },       # jour absent de la liste = non relevé (hachuré)
  echecs_releve{ nombre, liste[{id,nom,erreur}],                               # « Refresh failures: N » : carte en erreur sans aucune donnée
                 par_fournisseur[{id,nom,jours_en_erreur,en_cours,dernier_jour,dernier_message}] },  # compteur sur 365 j (jour = dernier instantané du jour en erreur)
  credits_jour{ <id>:[{jour, service, credits, unite}] },                      # crédits consommés par jour et par service : OpenRouter seulement (usd_jour de chaque clé, compteur du jour UTC lu au dernier relevé du jour)
  live{ <id>:[{t, jetons}] }, live_maj,                                        # 60 points d'1 min (t = epoch s de la minute), jetons prompt+completion, fournisseurs alimentés par LiteLLM + « litellm » (total) ; vide si le relevé live a plus de 5 min
  fenetres_historique{ <id>:{ jours[{jour, fenetres[{libelle,utilise_pct}]}],  # un point par jour (dernier instantané du jour), 365 j
                              points[{t,libelle,utilise_pct}] } },            # burndown intra-jour : points d'origine (t = epoch s) des 48 dernières heures, fenêtres vues par le Mac seulement
  soldes_historique{ <id>:[{jour, montant, devise}] } }                          # crédit prépayé par jour (OpenRouter, DeepSeek, Mistral…, Perplexity API)
```

Données qui n'existent dans **aucune source** (donc 0 ou absentes, jamais inventées) : jetons des forfaits à prix fixe (Claude, Codex,
Gemini, Grok, z.ai… : seuls des % de fenêtre) ; ventilation par modèle hors familles LiteLLM et Infomaniak AI ; requêtes hors LiteLLM ;
**burndown / historique fin des fenêtres** : seul le dernier instantané de chaque jour est conservé (le fichier du jour est réécrit toutes les 30 min), donc un point par jour, pas de courbe intra-jour ;
fenêtres de **Claude, Codex, Grok** (relais du poste) : absentes des `jours/*.json` ; le serveur les historise lui-même à chaque POST valide de `/api/poste/releve` (voir ci-dessous), donc **seulement depuis le déploiement de cette fonction** ;
crédit prépayé : un point par jour seulement pour les sources qui exposent un montant (OpenRouter, Perplexity API, soldes lus par CodexBar), et seulement depuis l'ajout de ce champ (pas de rétro-remplissage) ;
compteur d'échecs : jours dont le dernier instantané était en erreur, pas le nombre de tentatives ratées ;
avant le déploiement du relevé 365 j, l'historique ne remonte qu'aux fichiers déjà écrits (la `couverture` le dit). Pas de ventilation
horaire (déjà dit : `cb.hourly.absent`).

### Historique des fenêtres du poste (`/params/poste-historique.jsonl`)

À chaque POST valide de `/api/poste/releve`, le serveur ajoute une ligne JSON `{"t":<epoch s>,"id","libelle","utilise_pct"}` par fenêtre,
**au plus une toutes les 5 min par (id, fenêtre)** (dédoublonnage lu dans les 128 Kio de queue du fichier). Bornage : lignes plus vieilles que
`conservation_jours` des réglages (365 j par défaut, comme le relevé) retirées à l'écriture ; au-delà de 40 Mio, le quart le plus ancien est élagué.
Écriture sous le verrou de l'état ; échec journalisé, jamais bloquant pour le relais. Chemin : `GRIGNOTE_POSTE_HISTORIQUE`.
Exposé dans `usage.fenetres_historique[id]` (`points` 48 h + `jours` complétés pour les jours que le relevé n'a pas), cartes visibles seulement.
L'app Mac n'a rien à historiser : un seul endroit stocke, web et Mac lisent la même chose.

### `?fuseau=<IANA>` (`/api/vue`, `/api/barre`)

Défaut `Europe/Brussels`. Valeur hors table → **400** `{"error":"fuseau inconnu","pris_en_charge":[…]}` (table fermée d'une cinquantaine de fuseaux courants, heure d'été UE/US/Australie
sud-est calculée à la main : l'image n'a pas de tzdata). Ce que ça recalcule : `aujourdhui`, les bornes de `7j/30j/90j/mois` (le « jour » courant et le 1er du mois du fuseau),
le jour des points de `fenetres_historique`. `usage.fuseau` rend le fuseau demandé, `usage.fuseau_donnees` celui des données.
**Ce que ça ne peut PAS recalculer** : les agrégats `jours[]` et `par_modele` par jour sont des totaux journaliers écrits par le relevé en jours Europe/Brussels (aucune source sous la journée pour les € ni pour les jetons
hors `live`) ; ils ne sont pas redécoupés dans un autre fuseau. Pour un fuseau très décalé, la dernière journée d'un fuseau peut donc être partielle ou décalée d'un jour.

### Courbe live (`usage.live`)

Le collecteur (timer 1 min) lit les spend logs de LiteLLM par un rôle Postgres en lecture seule (SELECT par **colonnes** : startTime, model, model_group, custom_llm_provider, api_base,
prompt_tokens, completion_tokens, total_tokens, spend, status — jamais `messages`/`response`) et écrit `live.json` à côté de `vue.json` ; le serveur le relit à chaque requête (fraîcheur ≤ 1 min + durée de la requête).
Fournisseurs hors LiteLLM : pas de champ live.

## Routes

| Route | Accès |
|---|---|
| `/healthz` | public : âge de `vue.json`, jamais son contenu |
| `/`, `/static/*`, `/icons/*` | session OIDC (groupe `authentik Admins`) |
| `/api/vue` | session OIDC ; vue effective (paramètres appliqués, rythme et `depenses` calculés), `?brut=1` = `vue.json` du relevé |
| `GET/PUT /api/parametres` | session OIDC ; PUT : session humaine (jamais un appel de service), `Content-Type: application/json`, `revision` de la lecture (409 sinon) |
| `POST /api/poste/releve` | jeton porteur `GRIGNOTE_POSTE_TOKEN` (à filtrer aussi par IP dans le reverse proxy) ; voir « Relais du poste » |
| `/api/barre`, `/api/alertes` | fermés par défaut : `OIDC_PUBLIC_PATHS=/api/barre,/api/alertes` les ouvre (derrière un filtre réseau) ; séparations, noms, masques et suppressions appliqués |

## Soldes prépayés (`solde`)

Le snapshot de CodexBar serve ne porte que des pourcentages ; les textes de solde viennent de `/usage` de serve (même point d'accès). Le collecteur les range dans `vue.json` : carte `solde{texte, montant, devise}` (texte de la fenêtre principale — « $1.00 (Paid: $1.00 / Granted: $0.00) » pour DeepSeek, « €1.00 / €10.00 · €9.00 left » pour Mistral, « 1,000 / 10,000 credits » pour ElevenLabs — sinon la connexion quand elle dit « Balance: … », ex. Moonshot, OpenRouter) ; `montant` et `devise` sont parsés quand le texte porte `$` ou `€`, sinon `null`. `/api/barre` et `/api/vue` les exposent par fournisseur ; la carte web les affiche sous la barre.

## Ajouter un compte : la liste de CodexBar

Réglages › Fournisseurs › « Add an account » propose les 113 fournisseurs de CodexBar 0.85 (ordre et noms affichés de `UsageProvider` / descripteurs ; OpenCode et OpenCode Go exclus volontairement), plus « Custom ». Données : `static/catalogue-codexbar.json` (id, nom, modes d'authentification `api|web|cli|oauth|local`, variable d'environnement de la clé, aide CodexBar, ligne d'activation du `config.json` du serve), extraites du source de CodexBar (MIT) ; icônes `ProviderIcon-<id>.svg` embarquées (`src/icones_codexbar.rs`). Choisir un fournisseur crée le compte (id et icône de CodexBar) et affiche : la variable d'environnement à poser côté collecteur (clé API, jamais de saisie du secret), la mention « Se connecter » (cookie navigateur), « via le relais du poste » (CLI, OAuth, local), et la ligne à activer dans le `config.json` de CodexBar serve (Paramètres ne peut pas l'écrire). Limites : l'extraction des variables est automatique ; quand elle n'en trouve pas, la consigne renvoie à la doc CodexBar du fournisseur.

## Passerelle LiteLLM (`passerelle`)

La carte LiteLLM est une **vue de passerelle** : `conso` (par période : `eur`, `requetes`, `echecs`, `jetons`) et `modeles` couvrent TOUT le trafic du proxy (relevé `jours/*.json` › `litellm.lignes[]`), pas la seule clé de CodexBar. Ce trafic est déjà ventilé vers les cartes des fournisseurs : la carte porte `passerelle:{inclus_dans_fournisseurs:true}` et est **exclue** de `depenses` (totaux, nombre d'abonnements, jetons, répartition par modèle) et des règles d'alerte `depense_eur`. `/api/barre` ajoute `passerelle:{inclus_dans_fournisseurs, trafic:{<période>:{eur,requetes,echecs,jetons}}, modeles:[10 premiers : modele, eur, requetes, echecs]}`. La dépense propre de la clé (`providerCost` de CodexBar, « Personal spend ») reste en détail dans `lignes[]`.

## Relais du poste (`POST /api/poste/releve`)

Le poste (un Mac) dépose ce que son CodexBar voit et que le serve du serveur ne voit pas. En-tête `Authorization: Bearer <GRIGNOTE_POSTE_TOKEN>` (comparaison en temps constant ; 401 sinon, 503 si le jeton serveur est absent), `Content-Type: application/json`, corps :

```json
{"source":"mac-pro","maj":"2026-12-04T12:00:00Z","fournisseurs":[{"id":"claude","compte":"a@b.c","plan":"Max 20x",
  "fenetres":[{"libelle":"Session","utilise_pct":2.0,"remise":"2026-12-04T15:00:00Z","duree_min":300},
              {"libelle":"Weekly","utilise_pct":32.0,"remise":"2026-12-06T08:00:00Z","duree_min":10080}],
  "credits_remise":{"disponibles":3,"delais":["2026-12-10T00:00:00Z"]},"renouvellement":"2027-01-01T00:00:00Z"}]}
```

Obligatoires : `source`, `maj` (ISO 8601 UTC), `fournisseurs[].id` (`[a-z0-9._-]`) et `fenetres[]` (`libelle`, `utilise_pct` 0-100). Le reste est facultatif ; 422 si le corps est invalide. Le dépôt est écrit atomiquement dans `/params/poste.json` (`GRIGNOTE_POSTE`). Il est fusionné dans `/api/vue` et `/api/barre` pour le fournisseur `id` (compte, plan, fenêtres, crédits, renouvellement remplacés), puis `restant_pct`, `attendu_pct`, `ecart_pct`, `tient_jusqu_a_remise`, `epuise_dans_s`, `remise_dans_s` sont recalculés. **Contrat v2 (facultatif, rétrocompatible)** : chaque entrée peut porter en plus `nom` (libellé affiché), `cout` (`{utilise, limite?, devise?, periode?}` ; avec une `limite` il se lit aussi comme budget `etat`), `lignes` (`[{libelle, valeur?, secondaire?}]`, 20 au plus : crédits, soldes…) et `erreur` (texte) et `solde` (`{texte, montant?, devise?}` : solde prépayé tel que CodexBar l'affiche, ex. `{"texte":"$1.00 (Paid: $1.00 / Granted: $0.00)","montant":1.0,"devise":"USD"}` ; comblé seulement si le serveur n'en a pas). Les `id` `opencode*` sont ignorés (plus utilisés). Un `id` **absent du relevé serveur crée sa carte** (catégorie `frontier`, puis les réglages la classent, nomment ou masquent comme les autres ; `source:"mac"` affiché discrètement). Quand le serveur a déjà une carte pour l'`id`, il prime : le poste ne comble que les champs absents (`nom`, `cout`, `lignes`, `erreur` si la carte est muette) ; compte, plan, fenêtres, crédits et renouvellement restent remplacés (v1). Un dépôt dont `maj` a plus de 30 min (ou plus de 5 min dans le futur) est ignoré : la donnée du serve reprend la main.

## Construction et déploiement

`docker build -f web/Dockerfile .` depuis la racine du dépôt (voir `web/docker-compose.yml`). Les tests passent avant
le binaire dans le Dockerfile : un test rouge ne produit pas d'image.

