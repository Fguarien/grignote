//! LiteLLM : journaux de dépenses (`GET /spend/logs`), un appel par jour sur 30 jours.
//!
//! Le point d'accès rend, avec `summarize=false`, une ligne par requête (`startTime`, `model`,
//! `spend` en USD, `prompt_tokens`, `completion_tokens`, `status`) ; sans lui, un agrégat par jour
//! (`startTime`, `spend`, `models{modèle: dépense}`). Les deux formes sont lues. Seuls ces champs
//! sont utilisés : ni les messages ni les réponses ne sont demandés ni conservés.

use crate::date::Jour;
use crate::http::Http;
use crate::modele::{Fournisseur, Ligne, JOURS};
use serde_json::Value;

fn nombre(v: &Value, cle: &str) -> f64 {
    v.get(cle).and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(0.0).max(0.0)
}

fn entier(v: &Value, cle: &str) -> u64 {
    nombre(v, cle) as u64
}

/// Lit une réponse de `/spend/logs`. Ne garde que les lignes du jour demandé : la borne de fin de
/// l'API n'est pas la même partout, et une ligne vue deux jours de suite serait comptée deux fois.
pub fn lire_lignes(corps: &str, jour_attendu: Jour) -> Result<Vec<Ligne>, String> {
    let v: Value = serde_json::from_str(corps).map_err(|e| format!("réponse non JSON : {e}"))?;
    let lignes: &[Value] = match &v {
        Value::Array(a) => a.as_slice(),
        Value::Object(o) => o.get("data").and_then(Value::as_array).map(Vec::as_slice).ok_or("objet sans tableau « data »")?,
        _ => return Err("forme de réponse inattendue".to_string()),
    };
    let mut sortie = Vec::new();
    for r in lignes {
        let jour = ["startTime", "date"].iter().filter_map(|k| r.get(*k).and_then(Value::as_str)).find_map(Jour::lire);
        if jour != Some(jour_attendu) {
            continue;
        }
        if r.get("model").is_none() {
            if let Some(modeles) = r.get("models").and_then(Value::as_object) {
                for (nom, depense) in modeles {
                    let mut l = Ligne::nouvelle(jour_attendu, nom);
                    l.usd = depense.as_f64().filter(|x| x.is_finite()).unwrap_or(0.0).max(0.0);
                    sortie.push(l);
                }
                continue;
            }
        }
        let modele = r.get("model").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("(inconnu)");
        let mut l = Ligne::nouvelle(jour_attendu, modele);
        l.usd = nombre(r, "spend");
        l.entree = entier(r, "prompt_tokens");
        l.sortie = entier(r, "completion_tokens");
        l.requetes = 1;
        if r.get("status").and_then(Value::as_str) == Some("failure") {
            l.echecs = 1;
        }
        sortie.push(l);
    }
    Ok(sortie)
}

pub fn recuperer(http: &dyn Http, base: &str, cle: &str, aujourdhui: Jour) -> Fournisseur {
    let mut f = Fournisseur::nouveau("litellm", "LiteLLM");
    let entetes = vec![format!("Authorization: Bearer {cle}")];
    let base = base.trim_end_matches('/');
    let mut erreur: Option<String> = None;
    for n in 0..JOURS {
        let jour = aujourdhui.plus(-n);
        let url = format!("{base}/spend/logs?summarize=false&start_date={}&end_date={}", jour.iso(), jour.plus(1).iso());
        match http.get(&url, &entetes) {
            Ok((200, corps)) => match lire_lignes(&corps, jour) {
                Ok(mut l) => f.lignes.append(&mut l),
                Err(e) => {
                    erreur = Some(format!("/spend/logs : {e}"));
                    break;
                }
            },
            Ok((code, _)) => {
                erreur = Some(format!("/spend/logs : HTTP {code}"));
                break;
            }
            Err(e) => {
                erreur = Some(e);
                break;
            }
        }
    }
    f.erreur = erreur;
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::faux::Faux;

    const JOUR: Jour = Jour(20_791); // 2026-12-04

    #[test]
    fn le_jour_de_reference_est_bien_celui_des_fixtures() {
        assert_eq!(JOUR.iso(), "2026-12-04");
    }

    #[test]
    fn lignes_par_requete() {
        let l = lire_lignes(include_str!("../fixtures/litellm_spend_logs_2026-12-04.json"), JOUR).unwrap();
        // 5 lignes dans le fichier, dont une du 5 décembre : ignorée.
        assert_eq!(l.len(), 4);
        let large: Vec<&Ligne> = l.iter().filter(|x| x.modele == "acme-large-1").collect();
        assert_eq!(large.len(), 2);
        assert!((large.iter().map(|x| x.usd).sum::<f64>() - 0.0321).abs() < 1e-9);
        assert_eq!(large.iter().map(|x| x.entree).sum::<u64>(), 3200);
        assert_eq!(large.iter().map(|x| x.sortie).sum::<u64>(), 700);
        assert_eq!(l.iter().map(|x| x.echecs).sum::<u64>(), 1);
        assert!(l.iter().any(|x| x.modele == "(inconnu)"));
    }

    #[test]
    fn forme_agregee_par_jour() {
        let l = lire_lignes(include_str!("../fixtures/litellm_spend_logs_summarized.json"), JOUR).unwrap();
        assert_eq!(l.len(), 2);
        assert!((l.iter().map(|x| x.usd).sum::<f64>() - 1.25).abs() < 1e-9);
        assert!(l.iter().all(|x| x.requetes == 0));
    }

    #[test]
    fn formes_invalides() {
        assert!(lire_lignes("pas du json", JOUR).unwrap_err().contains("non JSON"));
        assert!(lire_lignes("{\"detail\":\"x\"}", JOUR).unwrap_err().contains("data"));
        assert!(lire_lignes("42", JOUR).unwrap_err().contains("inattendue"));
        assert!(lire_lignes("[]", JOUR).unwrap().is_empty());
    }

    #[test]
    fn recuperation_sur_trente_jours_avec_la_cle_en_en_tete() {
        let http = Faux::nouveau((200, "[]")).avec("start_date=2026-12-04&", 200, include_str!("../fixtures/litellm_spend_logs_2026-12-04.json"));
        let f = recuperer(&http, "http://litellm.example.org:4000/", "cle-de-test", Jour(20_792));
        assert!(f.erreur.is_none());
        assert_eq!(f.lignes.len(), 4);
        let appels = http.appels.borrow();
        assert_eq!(appels.len(), 30);
        assert!(appels[0].0.starts_with("http://litellm.example.org:4000/spend/logs?summarize=false&start_date=2026-12-05&end_date=2026-12-06"));
        assert_eq!(appels[0].1, vec!["Authorization: Bearer cle-de-test".to_string()]);
        assert!(!appels[0].0.contains("cle-de-test"), "la clé ne figure jamais dans l'URL");
    }

    #[test]
    fn un_refus_arrete_la_collecte_et_se_dit_sans_secret() {
        let http = Faux::nouveau((401, "{\"error\":\"bad key cle-de-test\"}"));
        let f = recuperer(&http, "http://litellm.example.org:4000", "cle-de-test", JOUR);
        assert_eq!(f.erreur.as_deref(), Some("/spend/logs : HTTP 401"));
        assert_eq!(http.appels.borrow().len(), 1);
    }
}
