//! OpenRouter : crédit (`GET /credits`) et activité des 30 derniers jours complets (`GET /activity`).
//!
//! `/credits` rend `{"data": {"total_credits", "total_usage"}}` ; `/activity` rend
//! `{"data": [{"date", "model", "usage", "requests", "prompt_tokens", "completion_tokens",
//! "reasoning_tokens", ...}]}`, une ligne par jour, modèle et point de terminaison. `/activity`
//! demande une clé de gestion. Seul `usage` (la dépense facturée par OpenRouter, en USD) est compté.

use crate::date::Jour;
use crate::http::Http;
use crate::modele::{Fournisseur, Ligne, Solde, JOURS};
use serde_json::Value;

fn nombre(v: &Value, cle: &str) -> f64 {
    v.get(cle).and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(0.0).max(0.0)
}

pub fn lire_credit(corps: &str) -> Result<Solde, String> {
    let v: Value = serde_json::from_str(corps).map_err(|e| format!("réponse non JSON : {e}"))?;
    let d = v.get("data").ok_or("pas de champ « data »")?;
    let limite = d.get("total_credits").and_then(Value::as_f64).ok_or("pas de total_credits")?;
    let utilise = d.get("total_usage").and_then(Value::as_f64).ok_or("pas de total_usage")?;
    Ok(Solde { utilise, limite, restant: limite - utilise, source: "OpenRouter /credits".to_string() })
}

/// Ne garde que les jours de la fenêtre `[aujourdhui - 29, aujourdhui]`.
pub fn lire_activite(corps: &str, aujourdhui: Jour) -> Result<Vec<Ligne>, String> {
    let v: Value = serde_json::from_str(corps).map_err(|e| format!("réponse non JSON : {e}"))?;
    let rows = v.get("data").and_then(Value::as_array).ok_or("pas de tableau « data »")?;
    let debut = aujourdhui.plus(-(JOURS - 1));
    let mut sortie = Vec::new();
    for r in rows {
        let Some(jour) = r.get("date").and_then(Value::as_str).and_then(Jour::lire) else { continue };
        if jour < debut || jour > aujourdhui {
            continue;
        }
        let modele = r.get("model").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("(inconnu)");
        let mut l = Ligne::nouvelle(jour, modele);
        l.usd = nombre(r, "usage");
        l.requetes = nombre(r, "requests") as u64;
        l.entree = nombre(r, "prompt_tokens") as u64;
        l.sortie = nombre(r, "completion_tokens") as u64;
        l.raisonnement = nombre(r, "reasoning_tokens") as u64;
        sortie.push(l);
    }
    Ok(sortie)
}

pub fn recuperer(http: &dyn Http, base: &str, cle: &str, aujourdhui: Jour) -> Fournisseur {
    let mut f = Fournisseur::nouveau("openrouter", "OpenRouter");
    let entetes = vec![format!("Authorization: Bearer {cle}")];
    let base = base.trim_end_matches('/');
    let mut erreurs: Vec<String> = Vec::new();
    match http.get(&format!("{base}/credits"), &entetes) {
        Ok((200, corps)) => match lire_credit(&corps) {
            Ok(s) => f.solde = Some(s),
            Err(e) => erreurs.push(format!("/credits : {e}")),
        },
        Ok((code, _)) => erreurs.push(format!("/credits : HTTP {code}")),
        Err(e) => erreurs.push(e),
    }
    match http.get(&format!("{base}/activity"), &entetes) {
        Ok((200, corps)) => match lire_activite(&corps, aujourdhui) {
            Ok(mut l) => f.lignes.append(&mut l),
            Err(e) => erreurs.push(format!("/activity : {e}")),
        },
        Ok((403, _)) => erreurs.push("/activity : HTTP 403 (une clé de gestion est requise)".to_string()),
        Ok((code, _)) => erreurs.push(format!("/activity : HTTP {code}")),
        Err(e) => erreurs.push(e),
    }
    if !erreurs.is_empty() {
        f.erreur = Some(erreurs.join(" ; "));
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::faux::Faux;

    const AUJOURDHUI: Jour = Jour(20_792); // 2026-12-05

    #[test]
    fn credit() {
        let s = lire_credit(include_str!("../fixtures/openrouter_credits.json")).unwrap();
        assert!((s.limite - 50.0).abs() < 1e-9 && (s.utilise - 31.6).abs() < 1e-9 && (s.restant - 18.4).abs() < 1e-9);
        assert!(lire_credit("{\"data\":{}}").unwrap_err().contains("total_credits"));
        assert!(lire_credit("{}").unwrap_err().contains("data"));
    }

    #[test]
    fn activite_gardee_dans_la_fenetre() {
        let l = lire_activite(include_str!("../fixtures/openrouter_activity.json"), AUJOURDHUI).unwrap();
        // 5 lignes dans le fichier : une est antérieure à la fenêtre, une n'a pas de date lisible.
        assert_eq!(l.len(), 3);
        assert!((l.iter().map(|x| x.usd).sum::<f64>() - 1.1).abs() < 1e-9);
        assert_eq!(l.iter().map(|x| x.requetes).sum::<u64>(), 40);
        assert_eq!(l.iter().map(|x| x.raisonnement).sum::<u64>(), 500);
        assert!(l.iter().all(|x| x.jour <= AUJOURDHUI));
    }

    #[test]
    fn recuperation_complete() {
        let http = Faux::nouveau((404, ""))
            .avec("/credits", 200, include_str!("../fixtures/openrouter_credits.json"))
            .avec("/activity", 200, include_str!("../fixtures/openrouter_activity.json"));
        let f = recuperer(&http, "https://openrouter.example.org/api/v1/", "cle-de-test", AUJOURDHUI);
        assert!(f.erreur.is_none());
        assert_eq!(f.lignes.len(), 3);
        assert!(f.solde.is_some());
        let appels = http.appels.borrow();
        assert_eq!(appels[0].0, "https://openrouter.example.org/api/v1/credits");
        assert_eq!(appels[0].1, vec!["Authorization: Bearer cle-de-test".to_string()]);
    }

    #[test]
    fn une_cle_ordinaire_donne_le_credit_mais_pas_l_activite() {
        let http = Faux::nouveau((404, "")).avec("/credits", 200, include_str!("../fixtures/openrouter_credits.json")).avec("/activity", 403, "{\"error\":{\"message\":\"Only management keys\"}}");
        let f = recuperer(&http, "https://openrouter.example.org/api/v1", "cle-de-test", AUJOURDHUI);
        assert!(f.solde.is_some() && f.lignes.is_empty());
        let e = f.erreur.unwrap();
        assert!(e.contains("HTTP 403") && e.contains("clé de gestion"), "{e}");
    }
}
