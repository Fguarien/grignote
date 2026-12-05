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

    /// SHA-256 minimal (FIPS 180-4), pour comparer des empreintes sans écrire les motifs en clair.
    fn sha256(m: &[u8]) -> [u8; 32] {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
            0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
            0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
            0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
        ];
        let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
        let mut d = m.to_vec();
        d.push(0x80);
        while d.len() % 64 != 56 {
            d.push(0);
        }
        d.extend_from_slice(&((m.len() as u64) * 8).to_be_bytes());
        for bloc in d.chunks(64) {
            let mut w = [0u32; 64];
            for i in 0..16 {
                w[i] = u32::from_be_bytes([bloc[4 * i], bloc[4 * i + 1], bloc[4 * i + 2], bloc[4 * i + 3]]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
            }
            let mut v = h;
            for i in 0..64 {
                let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
                let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
                let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
                let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
                let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
                let t2 = s0.wrapping_add(maj);
                v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
            }
            for i in 0..8 {
                h[i] = h[i].wrapping_add(v[i]);
            }
        }
        let mut out = [0u8; 32];
        for (i, x) in h.iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
        }
        out
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn sha256_connu() {
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }

    /// Empreintes SHA-256 (longueur, hex) de motifs d'infrastructure à ne jamais retrouver dans le
    /// code non-test : le test les compare à toutes les fenêtres du source, sans écrire un motif en
    /// clair (un test qui énumère les motifs les publie). Liste complémentaire facultative lue dans
    /// `GRIGNOTE_MOTIFS_INTERDITS` (séparés par des virgules ; la CI peut la poser, jamais le dépôt).
    const EMPREINTES_INTERDITES: [(usize, &str); 6] = [
        (11, "9152eb5064f172ab725bde0d558b21d44f6331afc61eca06595db382b6e29fdb"),
        (7, "76cf646a639a087baac3aa8325a6f9c516cf5306ae132862c86395940917f881"),
        (7, "946b42930dae6b8e76904f3cddb64bda2433754043d24fae2582954d5abb244f"),
        (7, "aaf81349f9cc3bd9562b34178a2ca8519e0af301e29f2d7682b11ee14508df85"),
        (7, "07a80d4ee0cb58016eae69276cd6d00c98c5dd1c95ab6bbbd7e0567aa28444ba"),
        (5, "6ccce4863b70f258d691f59609d31b4502e1ba5199942d3bc5d35d17a4ce771d"),
    ];

    fn cherche_interdit(code: &str) -> Option<usize> {
        let b = code.to_lowercase().into_bytes();
        let mut longueurs: Vec<usize> = EMPREINTES_INTERDITES.iter().map(|(l, _)| *l).collect();
        longueurs.sort_unstable();
        longueurs.dedup();
        for l in longueurs {
            for (pos, fenetre) in b.windows(l).enumerate() {
                let e = hex(&sha256(fenetre));
                if EMPREINTES_INTERDITES.iter().any(|(ll, h)| *ll == l && *h == e) {
                    return Some(pos);
                }
            }
        }
        None
    }

    #[test]
    fn la_recherche_d_empreintes_trouve_un_motif_connu() {
        // Témoin : « gitea » (5 caractères) est dans la liste ; la recherche doit le voir, sinon le test de non-fuite ne mesure rien.
        let motif: String = ['g', 'i', 't', 'e', 'a'].iter().collect();
        assert_eq!(cherche_interdit(&format!("ab {motif} cd")), Some(3));
        assert_eq!(cherche_interdit("rien à signaler ici"), None);
    }

    #[test]
    fn le_source_ne_contient_aucune_adresse_de_deploiement() {
        let supplement: Vec<String> = std::env::var("GRIGNOTE_MOTIFS_INTERDITS").unwrap_or_default().split(',').map(|m| m.trim().to_lowercase()).filter(|m| !m.is_empty()).collect();
        for (nom, src) in [("mac.rs", include_str!("mac.rs")), ("relais.rs", include_str!("relais.rs")), ("carte.rs", include_str!("carte.rs")), ("fenetre.rs", include_str!("fenetre.rs")), ("textes.rs", include_str!("textes.rs")), ("textes_extra.rs", include_str!("textes_extra.rs")), ("bundle.rs", include_str!("bundle.rs")), ("config.rs", include_str!("config.rs"))] {
            // Les tests citent des mots pour les interdire : on ne regarde que le code non-test.
            let code = src.split("#[cfg(test)]").next().unwrap_or("");
            assert!(cherche_interdit(code).is_none(), "{nom} contient un motif d'infrastructure interdit (position {:?})", cherche_interdit(code));
            let bas = code.to_lowercase();
            for m in &supplement {
                assert!(!bas.contains(m.as_str()), "{nom} contient un motif de GRIGNOTE_MOTIFS_INTERDITS");
            }
        }
    }
}
