//! Configuration : un fichier TOML facultatif (sous-ensemble : sections, chaînes, nombres) puis
//! les variables d'environnement, qui l'emportent. Aucune clé d'API dans le fichier : il nomme la
//! variable d'environnement qui la porte (`cle_env`).

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub base_url: String,
    /// Nom de la variable d'environnement qui porte la clé.
    pub cle_env: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Chemin du `vue.json` écrit (le même que `GRIGNOTE_VUE` côté web).
    pub sortie: String,
    /// Taux fixe USD par EUR : les sources facturent en dollars, `vue.json` compte en euros.
    pub usd_par_eur: f64,
    pub litellm: Option<Source>,
    pub openrouter: Option<Source>,
}

const CLES_CONNUES: [&str; 6] = ["sortie", "usd_par_eur", "litellm.base_url", "litellm.cle_env", "openrouter.base_url", "openrouter.cle_env"];
const NOMS_DE_SECRET: [&str; 8] = ["key", "api_key", "apikey", "cle", "cle_api", "token", "secret", "password"];

struct Toml {
    valeurs: BTreeMap<String, String>,
    sections: BTreeSet<String>,
}

/// Retire un commentaire `# ...` hors d'une chaîne entre guillemets.
fn sans_commentaire(ligne: &str) -> String {
    let mut sortie = String::new();
    let mut dans_chaine = false;
    let mut echappe = false;
    for c in ligne.chars() {
        if dans_chaine {
            sortie.push(c);
            if echappe {
                echappe = false;
            } else if c == '\\' {
                echappe = true;
            } else if c == '"' {
                dans_chaine = false;
            }
        } else if c == '#' {
            break;
        } else {
            if c == '"' {
                dans_chaine = true;
            }
            sortie.push(c);
        }
    }
    sortie
}

fn valeur_toml(brut: &str, ligne: usize) -> Result<String, String> {
    let v = brut.trim();
    if let Some(reste) = v.strip_prefix('"') {
        let mut r = String::new();
        let mut echappe = false;
        let mut ferme = false;
        for c in reste.chars() {
            if ferme {
                return Err(format!("ligne {ligne} : texte après la chaîne"));
            }
            if echappe {
                r.push(match c {
                    'n' => '\n',
                    't' => '\t',
                    autre => autre,
                });
                echappe = false;
            } else if c == '\\' {
                echappe = true;
            } else if c == '"' {
                ferme = true;
            } else {
                r.push(c);
            }
        }
        if !ferme {
            return Err(format!("ligne {ligne} : chaîne non fermée"));
        }
        return Ok(r);
    }
    if v.is_empty() || v.starts_with('[') || v.starts_with('{') || v.starts_with('\'') {
        return Err(format!("ligne {ligne} : valeur non prise en charge (chaîne entre guillemets doubles ou nombre seulement)"));
    }
    Ok(v.to_string())
}

fn lire_toml(texte: &str) -> Result<Toml, String> {
    let mut valeurs = BTreeMap::new();
    let mut sections = BTreeSet::new();
    let mut section = String::new();
    for (i, brute) in texte.lines().enumerate() {
        let n = i + 1;
        let ligne = sans_commentaire(brute);
        let ligne = ligne.trim();
        if ligne.is_empty() {
            continue;
        }
        if let Some(nom) = ligne.strip_prefix('[') {
            let nom = nom.strip_suffix(']').ok_or(format!("ligne {n} : section mal fermée"))?.trim();
            if nom.is_empty() || nom.contains('[') || nom.contains('.') {
                return Err(format!("ligne {n} : nom de section non pris en charge"));
            }
            section = nom.to_string();
            sections.insert(section.clone());
            continue;
        }
        let (cle, brut) = ligne.split_once('=').ok_or(format!("ligne {n} : « clé = valeur » attendu"))?;
        let cle = cle.trim();
        let dernier = cle.rsplit('.').next().unwrap_or(cle);
        if NOMS_DE_SECRET.contains(&dernier) {
            return Err(format!("ligne {n} : « {cle} » ressemble à un secret. Jamais de clé dans le fichier : nommez la variable d'environnement qui la porte (cle_env)"));
        }
        let complete = if section.is_empty() { cle.to_string() } else { format!("{section}.{cle}") };
        if !CLES_CONNUES.contains(&complete.as_str()) {
            return Err(format!("ligne {n} : clé inconnue « {complete} » (connues : {})", CLES_CONNUES.join(", ")));
        }
        valeurs.insert(complete, valeur_toml(brut, n)?);
    }
    Ok(Toml { valeurs, sections })
}

fn source(t: &Toml, nom: &str, base_defaut: Option<&str>, cle_defaut: &str, env: &dyn Fn(&str) -> Option<String>, prefixe_env: &str) -> Option<Source> {
    let base_env = env(&format!("{prefixe_env}_BASE_URL"));
    let base_fichier = t.valeurs.get(&format!("{nom}.base_url")).cloned();
    let active = t.sections.contains(nom) || base_env.is_some() || base_fichier.is_some() || env(&format!("{prefixe_env}_API_KEY")).is_some();
    if !active {
        return None;
    }
    let base_url = base_env.or(base_fichier).or(base_defaut.map(str::to_string))?;
    let cle_env = t.valeurs.get(&format!("{nom}.cle_env")).cloned().unwrap_or_else(|| cle_defaut.to_string());
    Some(Source { base_url, cle_env })
}

/// Fichier (facultatif) puis environnement. Ne vérifie pas qu'une source existe : `--demo` n'en veut aucune.
pub fn charger(texte: Option<&str>, env: &dyn Fn(&str) -> Option<String>) -> Result<Config, String> {
    let t = lire_toml(texte.unwrap_or(""))?;
    let sortie = env("GRIGNOTE_VUE").or_else(|| t.valeurs.get("sortie").cloned()).unwrap_or_else(|| "vue.json".to_string());
    let taux_brut = env("GRIGNOTE_USD_PAR_EUR").or_else(|| t.valeurs.get("usd_par_eur").cloned());
    let usd_par_eur = match taux_brut {
        Some(b) => b.trim().parse::<f64>().ok().filter(|x| x.is_finite() && *x > 0.0).ok_or(format!("usd_par_eur : nombre strictement positif attendu, reçu « {b} »"))?,
        None => 1.08,
    };
    let litellm = source(&t, "litellm", None, "LITELLM_API_KEY", env, "LITELLM");
    if t.sections.contains("litellm") && litellm.is_none() {
        return Err("[litellm] sans base_url (ni LITELLM_BASE_URL)".to_string());
    }
    let openrouter = source(&t, "openrouter", Some("https://openrouter.ai/api/v1"), "OPENROUTER_API_KEY", env, "OPENROUTER");
    Ok(Config { sortie, usd_par_eur, litellm, openrouter })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sans_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn l_exemple_du_depot_se_lit() {
        let c = charger(Some(include_str!("../examples/collector.toml")), &sans_env).unwrap();
        assert_eq!(c.sortie, "/data/vue.json");
        assert_eq!(c.litellm.as_ref().unwrap().cle_env, "LITELLM_API_KEY");
        assert_eq!(c.litellm.as_ref().unwrap().base_url, "http://litellm.example.org:4000");
        assert_eq!(c.openrouter.as_ref().unwrap().base_url, "https://openrouter.ai/api/v1");
        assert!((c.usd_par_eur - 1.08).abs() < 1e-9);
    }

    #[test]
    fn rien_de_configure_rend_zero_source() {
        let c = charger(None, &sans_env).unwrap();
        assert!(c.litellm.is_none() && c.openrouter.is_none());
        assert_eq!(c.sortie, "vue.json");
    }

    #[test]
    fn l_environnement_l_emporte_et_active_une_source() {
        let env = |k: &str| match k {
            "GRIGNOTE_VUE" => Some("/tmp/x.json".to_string()),
            "LITELLM_BASE_URL" => Some("http://env.example.org".to_string()),
            "OPENROUTER_API_KEY" => Some("valeur-de-test".to_string()),
            "GRIGNOTE_USD_PAR_EUR" => Some("1.25".to_string()),
            _ => None,
        };
        let c = charger(Some("sortie = \"/data/vue.json\"\n[litellm]\nbase_url = \"http://fichier.example.org\"\n"), &env).unwrap();
        assert_eq!(c.sortie, "/tmp/x.json");
        assert_eq!(c.litellm.unwrap().base_url, "http://env.example.org");
        assert!(c.openrouter.is_some());
        assert!((c.usd_par_eur - 1.25).abs() < 1e-9);
    }

    #[test]
    fn une_cle_en_dur_est_refusee() {
        for ligne in ["[litellm]\nbase_url = \"http://a\"\napi_key = \"sk-xxx\"\n", "[openrouter]\nkey = \"x\"\n", "token = \"x\"\n"] {
            let e = charger(Some(ligne), &sans_env).unwrap_err();
            assert!(e.contains("Jamais de clé dans le fichier"), "{e}");
            assert!(!e.contains("sk-xxx"), "le message ne répète pas la valeur");
        }
    }

    #[test]
    fn les_fautes_de_frappe_et_les_formes_non_prises_en_charge_sont_refusees() {
        assert!(charger(Some("sortir = \"x\"\n"), &sans_env).unwrap_err().contains("clé inconnue"));
        assert!(charger(Some("sortie = [\"x\"]\n"), &sans_env).unwrap_err().contains("non prise en charge"));
        assert!(charger(Some("sortie = \"x\n"), &sans_env).unwrap_err().contains("non fermée"));
        assert!(charger(Some("usd_par_eur = 0\n"), &sans_env).unwrap_err().contains("strictement positif"));
        assert!(charger(Some("[litellm]\n"), &sans_env).unwrap_err().contains("sans base_url"));
    }

    #[test]
    fn un_diese_dans_une_chaine_n_est_pas_un_commentaire() {
        let c = charger(Some("sortie = \"/data/a#b.json\" # vrai commentaire\n"), &sans_env).unwrap();
        assert_eq!(c.sortie, "/data/a#b.json");
    }
}
