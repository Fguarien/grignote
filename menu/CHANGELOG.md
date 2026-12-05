# Grignote Menu : journal des versions

Règle de version : mineure +1 pour chaque lot qui ajoute des fonctions visibles, patch +1 pour un correctif
seul. La version de `Cargo.toml` est celle du bundle (`Info.plist`), affichée dans « À propos » et dans le
menu ; un test échoue si elles diffèrent ou si cette page n'a pas de section pour la version courante.

## 0.6.0 (2026-12-05)

- Aucun changement fonctionnel : version alignée sur celle du web, qui reçoit un collecteur générique (`collector/`).
- Le test de non-fuite compare des empreintes SHA-256 au lieu de lister les motifs interdits.

## 0.5.0 (2026-12-05)

- Sélecteur de fournisseurs aux métriques de CodexBar : rangées et répartition (`switcherRowCount`,
  `splitRows`), boutons de largeur uniforme, libellés 8 / 9 pt regular en gris secondaire tronqués en queue,
  soulignés d'usage de 2 pt posés seulement avec une mesure, noms « Moonshot » et « Claude Platform ».
- Vibrancy : les vues du menu dessinent leurs libellés et icônes dans un calque vibrant (la pastille bleue
  reste hors vibrancy), comme les contrôles natifs de CodexBar.
- Icône de barre colorée lisible : piste et contour suivent la couleur du texte de la barre, seul le
  remplissage garde la teinte du fournisseur.
- Signature stable (certificat « Grignote Local Signing », trousseau dédié) : l'exigence désignée ne change
  plus d'un build à l'autre, les règles d'un pare-feu applicatif survivent.
- Lien « Notes de version » dans « À propos ».
- Configuration de déploiement : serveur, page d'état, dépôt du relevé, notes de version, dépôt du code et texte
  d'aide sur les identifiants se lisent dans l'environnement puis dans les préférences de l'app, plus aucune
  adresse dans le source ; sans serveur configuré, l'app invite à le configurer. Identifiant de bundle fixé
  au bundling : `~/Library/Application Support/Grignote/installation.toml` (`bundle_id = "…"`), sinon
  `io.github.fguarien.grignote-menu` ; `bundle` refuse si une app Grignote est installée sous un autre
  identifiant sans ce fichier (pas de seconde app silencieuse).

## 0.4.0 (2026-12-04)

- Usage & Spend : tableau de bord alimenté par l'objet `usage` de `/api/barre` (périodes, jours, modèles du
  jour, fuseau des statistiques), graphes de menu (plan, burndown, crédits, services, courbe live).
- Éditeur de bande de la barre et jetons conditionnels (bibliothèque, éditeur, duplication, par fournisseur).
- Carte d'activité de 12 mois (Daily / Weekly / Cumulative, légende Less / More, Unavailable, état vide).
- « Fusionner les icônes » : désactivé, une icône de barre par fournisseur activé, chacune avec son menu.
- Périodes de comparaison 7 / 30 / 90 jours dans la carte Coût.

## 0.3.0

- Version initiale de l'application de barre des menus (carte par fournisseur, Réglages).
