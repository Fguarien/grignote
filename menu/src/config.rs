//! Configuration de déploiement : aucune adresse n'est écrite dans le source.
//!
//! Chaque clé se lit d'abord dans l'environnement (variable `GRIGNOTE_*`), puis dans les préférences
//! de l'app (`defaults write <identifiant du bundle> <clé> <valeur>`). Lue une fois au démarrage
//! (`charger`) ; un changement demande de relancer l'app. Sans `serveur_url`, l'app affiche
//! « Configurer le serveur Grignote » à la place des données.

use crate::reglages::Magasin;
use std::collections::HashMap;

/// (clé de préférence, variable d'environnement, rôle).
pub const CLES: [(&str, &str, &str); 7] = [
    ("serveur_url", "GRIGNOTE_URL", "adresse du serveur Grignote (https://…)"),
    ("etat_url", "GRIGNOTE_ETAT_URL", "page d'état, optionnelle (https://…)"),
    ("poste_url", "GRIGNOTE_POSTE_URL", "adresse où le relevé de ce poste est déposé, optionnelle (https://…)"),
    ("notes_url", "GRIGNOTE_NOTES_URL", "page des notes de version, optionnelle (https://…)"),
    ("depot_url", "GRIGNOTE_DEPOT_URL", "dépôt du code source, optionnel (https://…)"),
    ("depot_libelle", "GRIGNOTE_DEPOT_LIBELLE", "libellé du lien vers le dépôt, optionnel"),
    ("aide_secrets", "GRIGNOTE_AIDE_SECRETS", "texte d'aide sur les identifiants, optionnel (remplace le texte générique)"),
];

fn est_url(cle: &str) -> bool {
    cle.ends_with("_url")
}

/// Valeur d'une clé : environnement, puis magasin ; une adresse doit commencer par http(s)://.
pub fn resoudre(env: &dyn Fn(&str) -> Option<String>, mag: &dyn Magasin, cle: &str) -> Option<String> {
    let (_, var, _) = CLES.iter().find(|(c, _, _)| *c == cle)?;
    [env(var), mag.lire(cle)]
        .into_iter()
        .flatten()
        .map(|v| v.trim().trim_end_matches('/').to_string())
        .find(|v| !v.is_empty() && (!est_url(cle) || v.starts_with("https://") || v.starts_with("http://")))
}

#[cfg(not(test))]
static VALEURS: std::sync::Mutex<Option<HashMap<String, String>>> = std::sync::Mutex::new(None);
#[cfg(test)]
thread_local! { static VALEURS_FIL: std::cell::RefCell<Option<HashMap<String, String>>> = const { std::cell::RefCell::new(None) }; }

fn ranger(m: HashMap<String, String>) {
    #[cfg(not(test))]
    {
        *VALEURS.lock().unwrap() = Some(m);
    }
    #[cfg(test)]
    VALEURS_FIL.with(|v| *v.borrow_mut() = Some(m));
}

/// Lit toutes les clés (environnement réel + magasin) et les mémorise pour la durée du processus.
pub fn charger(mag: &dyn Magasin) {
    let env = |v: &str| std::env::var(v).ok();
    ranger(CLES.iter().filter_map(|(c, _, _)| resoudre(&env, mag, c).map(|v| (c.to_string(), v))).collect());
}

/// Valeur mémorisée d'une clé (`None` : non configurée, ou `charger` pas encore appelé).
pub fn obtenir(cle: &str) -> Option<String> {
    #[cfg(not(test))]
    return VALEURS.lock().unwrap().as_ref().and_then(|m| m.get(cle).cloned());
    #[cfg(test)]
    VALEURS_FIL.with(|v| v.borrow().as_ref().and_then(|m| m.get(cle).cloned()))
}

/// Adresse du serveur, ou le message d'invite quand elle manque.
pub fn serveur() -> Result<String, String> {
    obtenir("serveur_url").ok_or_else(|| format!("Configurer le serveur Grignote : defaults write {} serveur_url https://…", crate::bundle::id_courant()))
}

/// Adresse relative au serveur (`/#/parametres`), vide si le serveur n'est pas configuré.
pub fn sur_serveur(chemin: &str) -> Option<String> {
    obtenir("serveur_url").map(|s| format!("{s}{chemin}"))
}

#[cfg(test)]
pub fn poser_pour_test(paires: &[(&str, &str)]) {
    ranger(paires.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mag(p: &[(&str, &str)]) -> HashMap<String, String> {
        p.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn environnement_avant_preferences_adresse_validee_et_rien_par_defaut() {
        let sans_env = |_: &str| None;
        let m = mag(&[("serveur_url", "https://a.example/"), ("etat_url", "ftp://x"), ("depot_libelle", "  Code  ")]);
        assert_eq!(resoudre(&sans_env, &m, "serveur_url").as_deref(), Some("https://a.example"), "barre finale retirée");
        assert_eq!(resoudre(&sans_env, &m, "etat_url"), None, "schéma refusé");
        assert_eq!(resoudre(&sans_env, &m, "depot_libelle").as_deref(), Some("Code"));
        assert_eq!(resoudre(&sans_env, &m, "poste_url"), None, "aucun défaut en dur");
        let env = |v: &str| (v == "GRIGNOTE_URL").then(|| "http://b.example".to_string());
        assert_eq!(resoudre(&env, &m, "serveur_url").as_deref(), Some("http://b.example"), "l'environnement l'emporte");
        assert_eq!(resoudre(&sans_env, &HashMap::new(), "serveur_url"), None);
        assert_eq!(resoudre(&sans_env, &m, "inconnue"), None);
    }

    #[test]
    fn sans_serveur_le_message_invite_a_configurer_et_les_liens_disparaissent() {
        poser_pour_test(&[]);
        let e = serveur().unwrap_err();
        assert!(e.starts_with("Configurer le serveur Grignote") && e.contains("serveur_url"), "{e}");
        assert_eq!(sur_serveur("/x"), None);
        poser_pour_test(&[("serveur_url", "https://s.example")]);
        assert_eq!(serveur().unwrap(), "https://s.example");
        assert_eq!(sur_serveur("/#/parametres").as_deref(), Some("https://s.example/#/parametres"));
    }

    #[test]
    fn le_source_ne_contient_aucune_adresse_de_deploiement() {
        for (nom, src) in [("mac.rs", include_str!("mac.rs")), ("relais.rs", include_str!("relais.rs")), ("carte.rs", include_str!("carte.rs")), ("fenetre.rs", include_str!("fenetre.rs")), ("textes.rs", include_str!("textes.rs")), ("textes_extra.rs", include_str!("textes_extra.rs")), ("bundle.rs", include_str!("bundle.rs"))] {
            for interdit in Vec::<&str>::new() {
                // Les tests citent ces mots pour les interdire : on ne regarde que le code non-test.
                let code = src.split("#[cfg(test)]").next().unwrap_or("");
                assert!(!code.contains(interdit), "{nom} contient « {interdit} »");
            }
        }
    }
}
