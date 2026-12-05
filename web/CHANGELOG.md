# Changelog

Une seule version pour Grignote, web et app Mac. Mineure +1 pour un lot de fonctions visibles, patch +1 pour un correctif.

## 0.6.0 — 2026-12-05

- Aucun changement fonctionnel dans l'appli web : version alignée. Nouveau dans le dépôt : `collector/`, un collecteur générique minimal (LiteLLM, OpenRouter) qui écrit le `vue.json` que le web sert.

## 0.5.0 — 2026-12-05

- Usage & Spend complet dans l'Aperçu : périodes 7 j / 30 j / 90 j / mois / tout, Providers / Models, graphique cliquable avec détail du jour et « Modèles de ce jour », tableau quotidien, activité en jetons sur 365 jours (Daily / Weekly / Cumulative) avec couverture, échecs de relevé.
- Données `usage` dans `/api/vue` et `/api/barre` (schéma dans le README) : série quotidienne par fournisseur et par modèle, fenêtres de quota et soldes par jour, compteur d'échecs, crédits consommés par jour (OpenRouter).
- Courbe live : jetons par minute sur 60 minutes (`usage.live`), lue dans les spend logs de LiteLLM par un rôle Postgres en lecture par colonnes.
- Fuseau : `?fuseau=<IANA>` recalcule « aujourd'hui » et les périodes ; défaut Europe/Brussels, valeur inconnue = 400.
- Historique serveur des fenêtres de quota vues par le Mac (un point par fenêtre toutes les 5 min).
- Crédit API Perplexity affiché sur sa carte (« Crédit API : x,xx $ »).
- Lien « Remerciements » vers le fork https://github.com/Fguarien/CodexBar.

## 0.4.0 — 2026-12-04

- Vue iPhone (PWA, bandeau d'onglets collé, Réglages en pile, cartes dépliables), libellés de fenêtre en français, erreurs lisibles, aucun message ne cite CodexBar hors mention de licence.
- Conservation du défilement du bandeau d'onglets à l'actualisation.

## 0.3.0

- Version de départ alignée sur l'app Mac `grignote-menu`.
