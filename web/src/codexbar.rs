//! Données « niveau CodexBar » dérivées de la vue effective : rythme (pace) et réserve des fenêtres de
//! quota, renouvellement de forfait, jetons, tarification et récapitulatif Usage & Spend.
//!
//! Tout est calculé à la requête (le rythme dépend de l'heure) et ajouté **sans retirer** aucun champ
//! existant : `/api/vue` et `/api/barre` restent rétrocompatibles. Rien n'est inventé : une fenêtre
//! dont la durée est inconnue n'a ni rythme ni réserve, comme dans CodexBar.
//! Formules reprises de CodexBar (MIT, Peter Steinberger) : `UsagePace.weekly`.

use serde_json::{json, Map, Value};

fn jours_depuis_epoque(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// `2026-12-15T00:54:01Z` (fraction et fuseau `Z`/`+00:00` tolérés) en secondes depuis l'époque.
pub fn iso_en_secondes(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b' ') {
        return None;
    }
    let n = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    Some(jours_depuis_epoque(y, mo, d) * 86400 + h * 3600 + mi * 60 + se)
}

fn jours_du_mois(y: i64, m: i64) -> i64 {
    jours_depuis_epoque(if m == 12 { y + 1 } else { y }, if m == 12 { 1 } else { m + 1 }, 1) - jours_depuis_epoque(y, m, 1)
}

/// Durée d'une fenêtre en minutes, quand le libellé ou la remise la disent ; `None` sinon.
pub fn duree_minutes(libelle: &str, genre: &str, remise: Option<i64>) -> Option<i64> {
    let l = libelle.to_lowercase();
    let g = genre.to_lowercase();
    if l.contains("weekly") || l.contains("hebdo") || l.contains("week") || g.contains("week") {
        return Some(10080);
    }
    if l == "session" || l.contains("5h") || l.contains("5 h") || g == "5h" {
        return Some(300);
    }
    // Mensuel : libellé explicite, ou remise pile au 1er du mois à 00:00 UTC (Mistral « Included API »).
    let mensuel = l.contains("monthly") || l.contains("mensuel") || g.contains("monthly");
    let r = remise?;
    let premier = r % 86400 == 0 && civil_jour(r / 86400) == 1;
    if mensuel || premier {
        let (y, m, _) = civil(r / 86400 - 1);
        return Some(jours_du_mois(y, m) * 1440);
    }
    None
}

fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn civil_jour(z: i64) -> i64 {
    civil(z).2
}

/// Rythme d'une fenêtre : `(attendu_pct, ecart_pct, tient_jusqu_a_remise, epuise_dans_s)`.
/// `ecart_pct` < 0 = réserve, > 0 = déficit. `None` si la fenêtre n'a pas de rythme (CodexBar : rien).
pub fn rythme(utilise_pct: f64, remise: i64, duree_min: i64, maintenant: i64) -> Option<(f64, f64, bool, Option<i64>)> {
    if duree_min <= 0 {
        return None;
    }
    let duree = (duree_min * 60) as f64;
    let reste = (remise - maintenant) as f64;
    if reste <= 0.0 || reste > duree {
        return None;
    }
    let ecoule = (duree - reste).clamp(0.0, duree);
    let attendu = (ecoule / duree * 100.0).clamp(0.0, 100.0);
    let reel = utilise_pct.clamp(0.0, 100.0);
    if ecoule == 0.0 && reel > 0.0 {
        return None;
    }
    let mut tient = false;
    let mut eta = None;
    if reel >= 100.0 {
        eta = Some(0);
    } else if ecoule > 0.0 && reel > 0.0 {
        let cand = (100.0 - reel) / (reel / ecoule);
        if cand >= reste {
            tient = true;
        } else {
            eta = Some(cand as i64);
        }
    } else if ecoule > 0.0 {
        tient = true;
    }
    Some((attendu, reel - attendu, tient, eta))
}

fn nombre(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(|x| x.as_f64())
}

fn eur30(f: &Value) -> f64 {
    f.pointer("/conso/30j/eur").and_then(|x| x.as_f64()).unwrap_or(0.0)
}

fn jetons(f: &Value, p: &str) -> i64 {
    f.pointer(&format!("/conso/{p}/jetons")).and_then(|x| x.as_i64()).unwrap_or(0)
}

/// Mode de tarification d'un fournisseur sur 30 jours : `estime` (montant calculé), `tarife` (un montant
/// en €), `non_tarife` (des jetons, aucun montant), `non_mesure` (rien).
pub fn tarification(f: &Value) -> &'static str {
    if f.pointer("/etat/source").and_then(|x| x.as_str()) == Some("calculé") {
        "estime"
    } else if eur30(f) > 0.0 {
        "tarife"
    } else if jetons(f, "30j") > 0 || f.pointer("/jetons_30j/total").and_then(|x| x.as_i64()).unwrap_or(0) > 0 {
        "non_tarife"
    } else {
        "non_mesure"
    }
}

fn enrichir_fenetre(w: &mut Value, maintenant: i64) {
    let libelle = w.get("libelle").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let genre = w.get("genre").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let utilise = nombre(w, "utilise_pct");
    if w.get("restant_pct").map(|x| x.is_null()).unwrap_or(true) {
        if let Some(u) = utilise {
            w["restant_pct"] = json!(100.0 - u);
        }
    }
    let remise_s = w.get("remise").and_then(|x| x.as_str()).and_then(iso_en_secondes);
    if let Some(r) = remise_s {
        w["remise_dans_s"] = json!((r - maintenant).max(0));
    }
    // Une durée fournie par la source (relais du poste) prime sur la déduction par libellé.
    let duree = w.get("duree_min").and_then(|x| x.as_i64()).filter(|d| *d > 0).or_else(|| duree_minutes(&libelle, &genre, remise_s));
    if let Some(d) = duree {
        w["duree_min"] = json!(d);
    }
    if let (Some(u), Some(r), Some(d)) = (utilise, remise_s, duree) {
        if let Some((att, ecart, tient, eta)) = rythme(u, r, d, maintenant) {
            w["attendu_pct"] = json!(att);
            w["ecart_pct"] = json!(ecart);
            w["tient_jusqu_a_remise"] = json!(tient);
            if let Some(e) = eta {
                w["epuise_dans_s"] = json!(e);
            }
        }
    }
}

fn par_jour_fournisseur(f: &Value) -> Vec<(String, f64, i64)> {
    f.get("serie").and_then(|x| x.as_array()).map(|a| a.iter().map(|p|
        (p.get("jour").and_then(|x| x.as_str()).unwrap_or("").to_string(), nombre(p, "eur").unwrap_or(0.0),
            p.get("jetons").and_then(|x| x.as_i64()).unwrap_or(0))).collect()).unwrap_or_default()
}

/// Ajoute à chaque fournisseur : `compte`, `maj`, `couleur`, `jetons{}`, `renouvellement`, `credits_remise`,
/// `jours_couverts`, `tarification`, et le rythme de chaque fenêtre ; ajoute `depenses` à la vue.
#[cfg(test)]
pub fn enrichir(vue: &mut Value, maintenant: i64) {
    enrichir_tz(vue, maintenant, crate::fuseau::DEFAUT)
}

/// Comme `enrichir`, avec le fuseau des jours de `usage` (`?fuseau=`). Défaut : jour du relevé (Europe/Brussels).
pub fn enrichir_tz(vue: &mut Value, maintenant: i64, fuseau: &str) {
    let mut cartes: Vec<Value> = Vec::new();
    if let Some(cats) = vue.get_mut("categories").and_then(|x| x.as_array_mut()) {
        for c in cats {
            if let Some(fs) = c.get_mut("fournisseurs").and_then(|x| x.as_array_mut()) {
                for f in fs {
                    enrichir_fournisseur(f, maintenant);
                    cartes.push(f.clone());
                }
            }
        }
    }
    let couv = vue.get("couverture").cloned();
    // Une passerelle (LiteLLM) rejoue le trafic déjà compté dans les cartes des fournisseurs : hors totaux.
    let cartes: Vec<Value> = cartes.into_iter().filter(|f| f.get("passerelle").is_none_or(|p| p.is_null())).collect();
    vue["depenses"] = json!({ "7j": depenses(&cartes, "7j", couv.as_ref()), "30j": depenses(&cartes, "30j", couv.as_ref()) });
    // Usage & Spend : calculé sur l'historique 365 j de chaque carte (masques déjà appliqués, passerelle exclue).
    let auj = if fuseau == crate::fuseau::DEFAUT {
        vue.pointer("/periodes/aujourdhui/debut").and_then(|x| x.as_str()).map(str::to_string)
    } else {
        crate::fuseau::jour_local(maintenant, fuseau)
    };
    if let Some(auj) = auj {
        vue["usage"] = crate::usage::construire(&cartes, &auj, fuseau);
    }
    // L'historique brut ne sort jamais tel quel : `usage` en est la forme publiée.
    if let Some(cats) = vue.get_mut("categories").and_then(|x| x.as_array_mut()) {
        for c in cats {
            for f in c.get_mut("fournisseurs").and_then(|x| x.as_array_mut()).into_iter().flatten() {
                if let Some(o) = f.as_object_mut() {
                    o.remove("historique");
                }
            }
        }
    }
}

fn enrichir_fournisseur(f: &mut Value, maintenant: i64) {
    if let Some(ws) = f.get_mut("fenetres").and_then(|x| x.as_array_mut()) {
        for w in ws {
            enrichir_fenetre(w, maintenant);
        }
    }
    let cb = f.get("codexbar").cloned().unwrap_or(Value::Null);
    // `compte`, `maj`, `renouvellement` et `credits_remise` déjà posés (relais du poste) ne sont pas écrasés.
    if let Some(c) = cb.get("compte").filter(|x| !x.is_null()).filter(|_| f.get("compte").is_none()) {
        f["compte"] = c.clone();
    }
    if let Some(m) = cb.get("maj").filter(|x| !x.is_null()).filter(|_| f.get("maj").is_none()) {
        f["maj"] = m.clone();
    }
    if let Some(c) = cb.get("couleur").filter(|x| !x.is_null()) {
        f["couleur"] = c.clone();
    }
    // Jetons : aujourd'hui (période « aujourdhui ») et 30 j (ventilation du relevé, sinon la période 30j).
    let det = f.get("jetons_30j").cloned().unwrap_or(Value::Null);
    let t30 = det.get("total").and_then(|x| x.as_i64()).unwrap_or_else(|| jetons(f, "30j"));
    let mut j = Map::new();
    j.insert("aujourdhui".into(), json!(jetons(f, "aujourdhui")));
    j.insert("30j".into(), json!(t30));
    for k in ["entree", "sortie", "cache_lu", "cache_ecrit", "raisonnement"] {
        if let Some(v) = det.get(k) {
            j.insert(k.into(), v.clone());
        }
    }
    f["jetons"] = Value::Object(j);
    // Renouvellement du forfait : la remise d'une fenêtre « plan mensuel » quand la source la donne.
    let renouv = f.get("fenetres").and_then(|x| x.as_array()).and_then(|a| a.iter().find(|w| {
        let l = w.get("libelle").and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
        let g = w.get("genre").and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
        (l.contains("plan") || g.contains("plan")) && w.get("remise").map(|r| !r.is_null()).unwrap_or(false)
    })).and_then(|w| w.get("remise").cloned());
    if let Some(r) = renouv.filter(|_| f.get("renouvellement").is_none()) {
        f["renouvellement"] = r;
    }
    // « Limit Reset Credits » : seulement si la source publie `credits` avec un nombre disponible et des délais.
    if let Some(cr) = cb.get("credits").filter(|x| x.is_object()).filter(|_| f.get("credits_remise").is_none()) {
        let dispo = cr.get("available").or_else(|| cr.get("disponibles")).and_then(|x| x.as_i64());
        let delais = cr.get("expiresAt").or_else(|| cr.get("delais")).and_then(|x| x.as_array()).cloned();
        if dispo.is_some() || delais.is_some() {
            f["credits_remise"] = json!({ "disponibles": dispo.or(delais.as_ref().map(|d| d.len() as i64)), "delais": delais.unwrap_or_default() });
        }
    }
    let serie = par_jour_fournisseur(f);
    f["jours_couverts"] = json!(serie.iter().filter(|(_, e, t)| *e > 0.0 || *t > 0).count());
    f["tarification"] = json!(tarification(f));
}

fn depenses(cartes: &[Value], periode: &str, couverture: Option<&Value>) -> Value {
    let n = if periode == "7j" { 7 } else { 30 };
    let mut total = 0.0;
    let mut jet = 0;
    let (mut avec, mut tarifes, mut non_tarifes, mut non_mesures, mut estimes) = (0, 0, 0, 0, 0);
    let mut par_f: Vec<Value> = Vec::new();
    let mut par_m: Vec<Value> = Vec::new();
    let mut detail = [0i64; 5];
    let mut jours: std::collections::BTreeMap<String, (f64, Map<String, Value>)> = std::collections::BTreeMap::new();
    for f in cartes {
        let eur = f.pointer(&format!("/conso/{periode}/eur")).and_then(|x| x.as_f64()).unwrap_or(0.0);
        let jt = jetons(f, periode);
        total += eur;
        jet += jt;
        if eur > 0.0 {
            avec += 1;
        }
        let tar = tarification(f);
        match tar {
            "tarife" => tarifes += 1,
            "non_tarife" => non_tarifes += 1,
            "estime" => estimes += 1,
            _ => non_mesures += 1,
        }
        par_f.push(json!({ "id": f.get("id"), "nom": f.get("nom"), "eur": eur, "jetons": jt, "tarification": tar,
            "couleur": f.get("couleur"), "icone": f.get("icone") }));
        if periode == "30j" {
            for m in f.get("modeles").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
                par_m.push(json!({ "modele": m.get("modele"), "fournisseur_id": f.get("id"), "fournisseur": f.get("nom"),
                    "eur": m.get("eur"), "jetons": m.get("jetons_entree").and_then(|x| x.as_i64()).unwrap_or(0)
                        + m.get("jetons_sortie").and_then(|x| x.as_i64()).unwrap_or(0), "requetes": m.get("requetes") }));
            }
            for (i, k) in ["entree", "sortie", "cache_lu", "cache_ecrit", "raisonnement"].iter().enumerate() {
                detail[i] += f.pointer(&format!("/jetons_30j/{k}")).and_then(|x| x.as_i64()).unwrap_or(0);
            }
        }
        let serie = par_jour_fournisseur(f);
        let debut = serie.len().saturating_sub(n);
        for (jour, eur, _) in &serie[debut..] {
            let e = jours.entry(jour.clone()).or_default();
            e.0 += eur;
            e.1.insert(f.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(), json!(eur));
        }
    }
    let cmp = |a: &Value, b: &Value| b["eur"].as_f64().partial_cmp(&a["eur"].as_f64()).unwrap_or(std::cmp::Ordering::Equal);
    par_f.sort_by(cmp);
    par_m.sort_by(cmp);
    par_m.truncate(30);
    let sur = if periode == "7j" { 7 } else { 30 };
    let jours_c = couverture.and_then(|c| c.get("jours")).and_then(|x| x.as_i64()).unwrap_or(0).min(sur);
    let mut r = json!({ "periode": periode, "total_eur": (total * 100.0).round() / 100.0, "jetons": jet,
        "abonnements": { "total": cartes.len(), "avec_depense": avec },
        "couverture": { "jours": jours_c, "sur": sur },
        "tarifes": tarifes, "non_tarifes": non_tarifes, "non_mesures": non_mesures, "estimes": estimes,
        "par_fournisseur": par_f,
        "par_jour": jours.into_iter().map(|(j, (t, m))| json!({ "jour": j, "total_eur": t, "par_fournisseur": m })).collect::<Vec<_>>() });
    if periode == "30j" {
        r["par_modele"] = json!(par_m);
        r["jetons_detail"] = json!({ "entree": detail[0], "sortie": detail[1], "cache_lu": detail[2],
            "cache_ecrit": detail[3], "raisonnement": detail[4] });
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_vers_secondes() {
        assert_eq!(iso_en_secondes("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(iso_en_secondes("2026-12-15T00:54:01Z"), Some(1_797_296_041));
        assert_eq!(iso_en_secondes("n'importe quoi"), None);
    }

    #[test]
    fn rythme_en_reserve_comme_codexbar() {
        // Fenêtre hebdomadaire, 64 % du temps écoulé, 60 % utilisés : 4 % de réserve, tient jusqu'à la remise.
        let d = 10080 * 60;
        let reste = (d as f64 * 0.36) as i64;
        let (att, ecart, tient, eta) = rythme(60.0, 1_000_000 + reste, 10080, 1_000_000).unwrap();
        assert!((att - 64.0).abs() < 0.01);
        assert!((ecart + 4.0).abs() < 0.01);
        assert!(tient && eta.is_none());
    }

    #[test]
    fn rythme_en_deficit_donne_une_echeance() {
        let d = 10080 * 60;
        let reste = d / 2;
        let (_, ecart, tient, eta) = rythme(80.0, reste, 10080, 0).unwrap();
        assert!(ecart > 0.0 && !tient);
        assert!(eta.unwrap() > 0 && eta.unwrap() < reste);
    }

    #[test]
    fn rythme_absent_sans_duree_ou_hors_fenetre() {
        assert!(rythme(10.0, 100, 0, 0).is_none());
        assert!(rythme(10.0, 100 + 10080 * 60, 10080, 0).is_none());
        assert!(rythme(10.0, 100, 10080, 200).is_none());
    }

    #[test]
    fn durees_connues_seulement() {
        assert_eq!(duree_minutes("Weekly", "", None), Some(10080));
        assert_eq!(duree_minutes("Fable weekly", "", None), Some(10080));
        assert_eq!(duree_minutes("Session", "", None), Some(300));
        assert_eq!(duree_minutes("Credits", "session", Some(iso_en_secondes("2026-12-15T00:54:01Z").unwrap())), None);
        // 1er janvier 00:00 UTC : fenêtre mensuelle de décembre = 31 jours.
        assert_eq!(duree_minutes("Included API", "session", iso_en_secondes("2027-01-01T00:00:00Z")), Some(31 * 1440));
        assert_eq!(duree_minutes("Balance", "session", None), None);
    }

    #[test]
    fn enrichissement_complet() {
        let mut v = json!({"couverture": {"jours": 12, "sur": 30}, "categories": [{"id": "a", "fournisseurs": [
            {"id": "mistral", "nom": "Mistral", "conso": {"7j": {"eur": 1.0, "jetons": 10}, "30j": {"eur": 4.0, "jetons": 100}, "aujourdhui": {"jetons": 3}},
             "fenetres": [{"libelle": "Monthly Plan", "genre": "mistral-monthly-plan", "utilise_pct": 0.0, "remise": "2027-01-01T00:00:00Z"}],
             "codexbar": {"compte": "a@b.c", "maj": "2026-12-04T10:00:00Z", "couleur": "#FF5229", "credits": null},
             "serie": [{"jour": "2026-12-03", "eur": 1.0, "jetons": 5}, {"jour": "2026-12-04", "eur": 0.0, "jetons": 0}]},
            {"id": "x", "nom": "X", "conso": {"7j": {"eur": 0.0, "jetons": 0}, "30j": {"eur": 0.0, "jetons": 0}}, "fenetres": []}]}]});
        enrichir(&mut v, iso_en_secondes("2026-12-04T12:00:00Z").unwrap());
        let m = &v["categories"][0]["fournisseurs"][0];
        assert_eq!(m["compte"], "a@b.c");
        assert_eq!(m["renouvellement"], "2027-01-01T00:00:00Z");
        assert_eq!(m["jetons"]["aujourdhui"], 3);
        assert_eq!(m["jetons"]["30j"], 100);
        assert_eq!(m["jours_couverts"], 1);
        assert_eq!(m["tarification"], "tarife");
        assert_eq!(m["fenetres"][0]["duree_min"], 31 * 1440);
        assert_eq!(m["fenetres"][0]["restant_pct"], 100.0);
        assert!(m["fenetres"][0]["ecart_pct"].as_f64().unwrap() < 0.0);
        assert_eq!(v["categories"][0]["fournisseurs"][1]["tarification"], "non_mesure");
        let d = &v["depenses"]["30j"];
        assert_eq!(d["abonnements"]["avec_depense"], 1);
        assert_eq!(d["abonnements"]["total"], 2);
        assert_eq!(d["couverture"]["jours"], 12);
        assert_eq!(d["tarifes"], 1);
        assert_eq!(d["non_mesures"], 1);
        assert_eq!(d["total_eur"], 4.0);
    }

    #[test]
    fn passerelle_hors_totaux() {
        let mut v = json!({"categories": [{"id": "services", "fournisseurs": [
            {"id": "claude", "nom": "Claude", "fenetres": [], "conso": {"30j": {"eur": 3.0, "jetons": 10}, "7j": {"eur": 1.0}}},
            {"id": "litellm", "nom": "LiteLLM", "fenetres": [], "passerelle": {"inclus_dans_fournisseurs": true},
             "conso": {"30j": {"eur": 9.0, "jetons": 99, "requetes": 5, "echecs": 1}, "7j": {"eur": 4.0}}}]}]});
        enrichir(&mut v, 0);
        assert_eq!(v["depenses"]["30j"]["total_eur"], 3.0);
        assert_eq!(v["depenses"]["30j"]["abonnements"]["total"], 1);
        assert_eq!(v["depenses"]["30j"]["jetons"], 10);
    }

    /// Outil de recette (non exécuté par défaut) : `GRIGNOTE_ENTREE=vue.json GRIGNOTE_SORTIE=eff.json
    /// cargo test -- --ignored ecrit_vue_enrichie` produit la réponse que /api/vue ferait de ce fichier.
    #[test]
    #[ignore]
    fn ecrit_vue_enrichie() {
        let (Ok(e), Ok(s)) = (std::env::var("GRIGNOTE_ENTREE"), std::env::var("GRIGNOTE_SORTIE")) else { return };
        let mut v: Value = serde_json::from_slice(&std::fs::read(&e).unwrap()).unwrap();
        // Réponse de GET /api/parametres pour des paramètres par défaut (recette hors ligne).
        let p = crate::parametres::Parametres::default();
        let get = json!({"parametres": p.to_json(), "catalogue": crate::parametres::catalogue(&v, &p), "avertissement": null,
            "vue_maj": v.get("maj"), "periodes": v.get("periodes")});
        std::fs::write(format!("{s}.parametres"), serde_json::to_vec(&get).unwrap()).unwrap();
        let mut now = iso_en_secondes(&std::env::var("GRIGNOTE_MAINTENANT").unwrap_or("2026-12-04T11:00:00Z".into())).unwrap();
        // Dépôt du poste (recette) : fusionné comme /api/vue, à une minute après son `maj`.
        if let Some(p) = std::env::var("GRIGNOTE_POSTE").ok().and_then(|f| crate::poste::lire(std::path::Path::new(&f))) {
            now = p.get("maj").and_then(|x| x.as_str()).and_then(iso_en_secondes).unwrap_or(now) + 60;
            crate::poste::fusionner(&mut v, &p, now);
        }
        enrichir(&mut v, now);
        std::fs::write(s, serde_json::to_vec(&v).unwrap()).unwrap();
    }
}


/// Aucun message affiché par Grignote ne parle de CodexBar : le mot devient « Grignote » et les phrases qui
/// renvoient à l'interface de CodexBar (menu du fournisseur, source de cookie…) sont retirées.
pub fn sans_codexbar(s: &str) -> String {
    let mut gardees: Vec<&str> = Vec::new();
    let mut debut = 0;
    let oct = s.as_bytes();
    let mut coupures: Vec<usize> = Vec::new();
    for i in 0..oct.len() {
        if matches!(oct[i], b'.' | b'!' | b'?') && oct.get(i + 1) == Some(&b' ') {
            coupures.push(i + 2);
        }
    }
    coupures.push(s.len());
    for fin in coupures {
        let p = &s[debut..fin];
        debut = fin;
        let b = p.to_lowercase();
        if b.contains("provider menu") || b.contains("cookie source") || b.contains("menu bar") {
            continue;
        }
        gardees.push(p);
    }
    let t = gardees.concat();
    let t = t.trim_end().to_string();
    t.replace("Update CodexBar or report this", "Report this to Grignote")
        .replace("CodexBar's", "Grignote's")
        .replace("CodexBar", "Grignote")
}

/// Normalise tout champ `erreur` (texte) de la vue, à n'importe quelle profondeur.
pub fn normaliser_erreurs(v: &mut Value) {
    match v {
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                if k == "erreur" {
                    if let Value::String(s) = x {
                        if s.to_lowercase().contains("codexbar") || s.to_lowercase().contains("provider menu") {
                            *s = sans_codexbar(s);
                        }
                    }
                } else {
                    normaliser_erreurs(x);
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(normaliser_erreurs),
        _ => {}
    }
}

#[cfg(test)]
mod tests_sans_codexbar {
    use super::*;

    #[test]
    fn remplace_et_retire_les_consignes_de_l_interface() {
        assert_eq!(sans_codexbar("Gemini app usage response changed. Update CodexBar or report this."),
            "Gemini app usage response changed. Report this to Grignote.");
        assert_eq!(sans_codexbar("Cookie import failed. Use Refresh beside Cookie source in the provider menu."), "Cookie import failed.");
        assert_eq!(sans_codexbar("CodexBar is up to date"), "Grignote is up to date");
        assert!(!sans_codexbar("Saved in CodexBar's local file").to_lowercase().contains("codexbar"));
    }

    #[test]
    fn normalise_l_erreur_a_toute_profondeur() {
        let mut v = serde_json::json!({"categories": [{"fournisseurs": [{"erreur": "x. Update CodexBar or report this.", "codexbar": {"compte": "a"}}]}]});
        normaliser_erreurs(&mut v);
        assert_eq!(v["categories"][0]["fournisseurs"][0]["erreur"], "x. Report this to Grignote.");
        assert_eq!(v["categories"][0]["fournisseurs"][0]["codexbar"]["compte"], "a");
    }
}
