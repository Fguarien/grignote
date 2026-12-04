# Grignote

Tableau des dépenses du parc : ce que coûtent les fournisseurs cloud, les abonnements à quotas,
les API au jeton et les API métier, au jour, à la semaine et au mois.

- **Données** : `vue.json`, produit toutes les 30 min par `the collector` (dépôt
  `Fguarien/grignote`) à partir de LiteLLM, OpenRouter, CodexBar, OVH, Infomaniak, Hetzner et du
  registre des abonnements. Cette appli ne collecte rien : elle lit et affiche.
- **Catégories** (classées selon la façon dont on paie) :
  - Cloud Providers : Hetzner, OVHcloud, Infomaniak ;
  - Frontier Model Providers : Claude, Grok, Gemini ;
  - Tokens Providers : OpenRouter, Moonshot, DeepSeek, Mistral, xAI, Claude Platform ;
  - Services Providers : ElevenLabs, Hugging Face.
- **Carte** : montant de la période, requêtes, jetons ; utilisé / restant / limite quand une source
  le donne ; fenêtres de quota ; courbe des 30 derniers jours. Tout en euros, dollars convertis au
  taux BCE du jour.
- **Socle** : `src/oidc_gate.rs` v4 (repris de grignote : PKCE, groupe exigé, porte de secours),
  thème Auto/Clair/Sombre, FR/EN, pied de page légal et analytics par le CMP example.org.
- **Paramètres** (onglet Paramètres, `/params/parametres.json`, écriture atomique + `.prev`) : comptes (ajouter, masquer,
  supprimer, renommer, ranger), séparations nommées FR/EN et ordonnées, durée de conservation (appliquée par
  `the collector`), règles d'alerte (quota %, dépense €). Aucune clé d'API saisie : la page affiche la commande `set-secret`.
- **Fiche** : clic sur une carte (`#/f/<id>`) — plan, compte, fenêtres et remises à zéro, crédits, coût par période,
  historique 30 j, modèles, clés, état du relevé.
- **Serveur** : HTTP/1.1 écrit à la main, crates serde_json, rustls, webpki-roots, ring.

## Routes

| Route | Accès |
|---|---|
| `/healthz` | public : âge de `vue.json`, jamais son contenu |
| `/`, `/static/*`, `/icons/*` | session OIDC (groupe `authentik Admins`) |
| `/api/vue` | session OIDC ; vue effective (paramètres appliqués), `?brut=1` = `vue.json` du relevé |
| `GET/PUT /api/parametres` | session OIDC ; PUT : session humaine (jamais un appel de service), `Content-Type: application/json`, `revision` de la lecture (409 sinon) |
| `/api/barre`, `/api/alertes` | publics dans l'appli, filtrés par Caddy ; séparations, noms, masques et suppressions appliqués |

## Construction et déploiement

`docs grignote --reel --build` (vault du parc). Les tests passent avant
le binaire dans le Dockerfile : un test rouge ne produit pas d'image.

## Licences

Code : MIT. Icônes des fournisseurs : `static/icons/`, reprises de CodexBar (MIT,
github.com/steipete/CodexBar) et du parc ; les marques restent à leurs propriétaires.
