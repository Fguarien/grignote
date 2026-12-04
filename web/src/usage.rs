//! Tableau de bord « Usage & Spend » (copie du volet de CodexBar) : agrégats par période, série quotidienne par
//! fournisseur et par modèle, heatmap de jetons, échecs de relevé. Calculé à partir de `historique[]` de chaque carte
//! (écrit par the collector, 365 j, un jour par fichier relevé), donc APRÈS masques et réglages : une carte masquée
//! n'y figure pas, la passerelle (LiteLLM) non plus (son trafic est déjà dans les cartes des fournisseurs).
//! Les jours sont ceux du relevé : Europe/Brussels. Schéma : README, § `usage`.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Nombre de jours de conservation exposés (fenêtre du relevé).
pub const CONSERVATION_JOURS: i64 = 365;

/// `YYYY-MM-DD` -> numéro de jour (jours depuis 1970-01-01), calendrier grégorien.
pub fn ordinal(jour: &str) -> Option<i64> {
    let mut p = jour.split('-');
    let (y, m, d): (i64, i64, i64) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

/// Numéro de jour -> `YYYY-MM-DD`.
pub fn jour_texte(z: i64) -> String {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

fn n(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|y| y as i64))).unwrap_or(0)
}
fn e(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0)
}
fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

#[derive(Default, Clone)]
struct Tot {
    eur: f64,
    jetons: i64,
    requetes: i64,
}
impl Tot {
    fn ajoute(&mut self, o: &Value) {
        self.eur += e(o, "eur");
        self.jetons += n(o, "jetons");
        self.requetes += n(o, "requetes");
    }
    fn json(&self) -> Value {
        json!({ "eur": r2(self.eur), "jetons": self.jetons, "requetes": self.requetes })
    }
}

/// Une carte est « en échec de relevé » quand elle porte une erreur sans aucune donnée (ni fenêtre, ni solde, ni montant).
fn en_echec(f: &Value) -> bool {
    f.get("erreur").is_some_and(|x| x.as_str().is_some_and(|s| !s.is_empty()))
        && f.get("fenetres").and_then(|x| x.as_array()).is_none_or(|a| a.is_empty())
        && f.get("solde").is_none_or(|x| x.is_null())
}

pub fn construire(cartes: &[Value], aujourdhui: &str) -> Value {
    let Some(auj) = ordinal(aujourdhui) else { return Value::Null };
    let debut_mois = ordinal(&format!("{}-01", &aujourdhui[..7])).unwrap_or(auj);
    // Premier jour relevé de toutes les cartes, borné à la conservation.
    let premier = cartes.iter().flat_map(|f| f.get("historique").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]).iter())
        .filter_map(|h| h.get("jour").and_then(|x| x.as_str()).and_then(ordinal)).min().unwrap_or(auj).max(auj - (CONSERVATION_JOURS - 1));
    let periodes: [(&str, i64, i64); 5] = [("7j", auj - 7, auj - 1), ("30j", auj - 30, auj - 1), ("90j", auj - 90, auj - 1),
        ("mois", debut_mois, auj), ("tout", premier, auj)];

    // Indexation : (jour) -> fournisseur -> Tot ; modèles par (jour, fournisseur, modèle) ; jetons ventilés.
    let mut par_jour: BTreeMap<i64, BTreeMap<String, Tot>> = BTreeMap::new();
    let mut modeles_jour: BTreeMap<i64, BTreeMap<(String, String), Tot>> = BTreeMap::new();
    let mut detail_jour: BTreeMap<i64, [i64; 5]> = BTreeMap::new();
    let mut releves: std::collections::BTreeSet<i64> = Default::default();
    for f in cartes {
        let id = f.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
        for h in f.get("historique").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
            let Some(z) = h.get("jour").and_then(|x| x.as_str()).and_then(ordinal) else { continue };
            if z > auj || z < auj - (CONSERVATION_JOURS - 1) {
                continue;
            }
            releves.insert(z);
            par_jour.entry(z).or_default().entry(id.clone()).or_default().ajoute(h);
            let d = detail_jour.entry(z).or_default();
            for (i, k) in ["entree", "sortie", "cache_lu", "cache_ecrit", "raisonnement"].iter().enumerate() {
                d[i] += n(h, k);
            }
            for m in h.get("modeles").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
                let nom = m.get("modele").and_then(|x| x.as_str()).unwrap_or("").to_string();
                modeles_jour.entry(z).or_default().entry((id.clone(), nom)).or_default().ajoute(m);
            }
        }
    }
    let info = |id: &str| cartes.iter().find(|f| f.get("id").and_then(|x| x.as_str()) == Some(id));

    let mut sortie_periodes = Map::new();
    for (nom, de, a) in periodes {
        let sur = a - de + 1;
        let mut total = Tot::default();
        let mut detail = [0i64; 5];
        let mut par_f: BTreeMap<String, Tot> = BTreeMap::new();
        let mut par_m: BTreeMap<(String, String), Tot> = BTreeMap::new();
        let mut jours_releves = 0;
        for z in de..=a {
            if releves.contains(&z) {
                jours_releves += 1;
            }
            if let Some(m) = par_jour.get(&z) {
                for (id, t) in m {
                    total.eur += t.eur;
                    total.jetons += t.jetons;
                    total.requetes += t.requetes;
                    let x = par_f.entry(id.clone()).or_default();
                    x.eur += t.eur;
                    x.jetons += t.jetons;
                    x.requetes += t.requetes;
                }
            }
            if let Some(d) = detail_jour.get(&z) {
                for (i, v) in d.iter().enumerate() {
                    detail[i] += v;
                }
            }
            if let Some(m) = modeles_jour.get(&z) {
                for (k, t) in m {
                    let x = par_m.entry(k.clone()).or_default();
                    x.eur += t.eur;
                    x.jetons += t.jetons;
                    x.requetes += t.requetes;
                }
            }
        }
        let (mut tarifes, mut non_tarifes, mut non_mesures, mut estimes) = (0, 0, 0, 0);
        for f in cartes {
            match crate::codexbar::tarification(f) {
                "tarife" => tarifes += 1,
                "non_tarife" => non_tarifes += 1,
                "estime" => estimes += 1,
                _ => non_mesures += 1,
            }
        }
        let mut fournisseurs: Vec<Value> = par_f.iter().map(|(id, t)| {
            let f = info(id);
            let mut modeles: Vec<Value> = par_m.iter().filter(|((fid, _), _)| fid == id).map(|((_, m), x)| {
                let mut o = x.json();
                o["modele"] = json!(m);
                o
            }).collect();
            modeles.sort_by(|a, b| e(b, "eur").partial_cmp(&e(a, "eur")).unwrap_or(std::cmp::Ordering::Equal).then(n(b, "jetons").cmp(&n(a, "jetons"))));
            let mut o = t.json();
            o["id"] = json!(id);
            o["nom"] = f.and_then(|f| f.get("nom")).cloned().unwrap_or(Value::Null);
            o["couleur"] = f.and_then(|f| f.get("couleur")).cloned().unwrap_or(Value::Null);
            o["icone"] = f.and_then(|f| f.get("icone")).cloned().unwrap_or(Value::Null);
            o["tarification"] = json!(f.map(crate::codexbar::tarification).unwrap_or("non_mesure"));
            o["modeles"] = json!(modeles);
            o
        }).collect();
        fournisseurs.sort_by(|a, b| e(b, "eur").partial_cmp(&e(a, "eur")).unwrap_or(std::cmp::Ordering::Equal).then(n(b, "jetons").cmp(&n(a, "jetons"))));
        let mut modeles: Vec<Value> = par_m.iter().map(|((fid, m), x)| {
            let mut o = x.json();
            o["modele"] = json!(m);
            o["fournisseur_id"] = json!(fid);
            o["fournisseur"] = info(fid).and_then(|f| f.get("nom")).cloned().unwrap_or(Value::Null);
            o
        }).collect();
        modeles.sort_by(|a, b| e(b, "eur").partial_cmp(&e(a, "eur")).unwrap_or(std::cmp::Ordering::Equal).then(n(b, "jetons").cmp(&n(a, "jetons"))));
        let avec = fournisseurs.iter().filter(|f| e(f, "eur") > 0.0).count();
        let mut o = total.json();
        o["total_eur"] = o["eur"].clone(); // même nom que `depenses`
        o["debut"] = json!(jour_texte(de));
        o["fin"] = json!(jour_texte(a));
        o["jetons_detail"] = json!({ "entree": detail[0], "sortie": detail[1], "cache_lu": detail[2], "cache_ecrit": detail[3], "raisonnement": detail[4] });
        o["abonnements"] = json!({ "total": cartes.len(), "avec_depense": avec });
        o["couverture"] = json!({ "jours": jours_releves, "sur": sur });
        o["tarification"] = json!({ "tarifes": tarifes, "non_tarifes": non_tarifes, "non_mesures": non_mesures, "estimes": estimes });
        o["par_fournisseur"] = json!(fournisseurs);
        o["par_modele"] = json!(modeles);
        sortie_periodes.insert(nom.into(), o);
    }

    // Série quotidienne (365 j, jours relevés seulement) : par fournisseur et par modèle.
    let jours: Vec<Value> = releves.iter().map(|z| {
        let mut tot = Tot::default();
        let mut pf = Map::new();
        for (id, t) in par_jour.get(z).into_iter().flatten() {
            tot.eur += t.eur;
            tot.jetons += t.jetons;
            tot.requetes += t.requetes;
            pf.insert(id.clone(), t.json());
        }
        let pm: Vec<Value> = modeles_jour.get(z).into_iter().flatten().map(|((fid, m), t)| {
            let mut o = t.json();
            o["fournisseur_id"] = json!(fid);
            o["modele"] = json!(m);
            o
        }).collect();
        let d = detail_jour.get(z).copied().unwrap_or_default();
        json!({ "jour": jour_texte(*z), "total_eur": r2(tot.eur), "jetons": tot.jetons, "requetes": tot.requetes,
            "jetons_detail": { "entree": d[0], "sortie": d[1], "cache_lu": d[2], "cache_ecrit": d[3], "raisonnement": d[4] },
            "par_fournisseur": pf, "par_modele": pm })
    }).collect();

    // Heatmap de jetons : un jour = un total (tous fournisseurs hors passerelle), couverture = jours relevés / 365.
    let hm_jours: Vec<Value> = releves.iter().map(|z| {
        json!({ "jour": jour_texte(*z), "jetons": par_jour.get(z).map(|m| m.values().map(|t| t.jetons).sum::<i64>()).unwrap_or(0) })
    }).collect();
    let total_jetons: i64 = hm_jours.iter().map(|j| n(j, "jetons")).sum();

    // Séries par fournisseur : fenêtres de quota (% utilisé, dernier instantané du jour), crédit prépayé, jours en erreur.
    let mut fen_h = Map::new();
    let mut sol_h = Map::new();
    let mut err_h: Vec<Value> = Vec::new();
    for f in cartes {
        let id = f.get("id").and_then(|x| x.as_str()).unwrap_or("");
        let hs = f.get("historique").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]);
        let mut fs = Vec::new();
        let mut ss = Vec::new();
        let (mut nb, mut dernier): (i64, Option<(&str, &str)>) = (0, None);
        for h in hs {
            let jour = h.get("jour").and_then(|x| x.as_str()).unwrap_or("");
            if ordinal(jour).is_none_or(|z| z > auj || z < auj - (CONSERVATION_JOURS - 1)) {
                continue;
            }
            if let Some(w) = h.get("fenetres").filter(|w| w.as_array().is_some_and(|a| !a.is_empty())) {
                fs.push(json!({ "jour": jour, "fenetres": w }));
            }
            if let Some(s) = h.get("solde").filter(|s| s.get("montant").is_some_and(|m| m.is_number())) {
                ss.push(json!({ "jour": jour, "montant": s["montant"], "devise": s.get("devise") }));
            }
            if let Some(m) = h.get("erreur").and_then(|x| x.as_str()) {
                nb += 1;
                dernier = Some((jour, m));
            }
        }
        if !fs.is_empty() {
            fen_h.insert(id.into(), json!(fs));
        }
        if !ss.is_empty() {
            sol_h.insert(id.into(), json!(ss));
        }
        let en_cours = en_echec(f);
        if nb > 0 || en_cours {
            err_h.push(json!({ "id": id, "nom": f.get("nom"), "jours_en_erreur": nb, "en_cours": en_cours,
                "dernier_jour": dernier.map(|d| d.0),
                "dernier_message": if en_cours { f.get("erreur").cloned() } else { dernier.map(|d| json!(d.1)) } }));
        }
    }

    let echecs: Vec<Value> = cartes.iter().filter(|f| en_echec(f)).map(|f| json!({
        "id": f.get("id"), "nom": f.get("nom"), "erreur": f.get("erreur") })).collect();

    json!({ "fuseau": "Europe/Brussels", "conservation_jours": CONSERVATION_JOURS, "aujourdhui": aujourdhui,
        "periodes": Value::Object(sortie_periodes), "jours": jours,
        "heatmap": { "sur": CONSERVATION_JOURS, "jours_releves": releves.len(), "total_jetons": total_jetons, "jours": hm_jours },
        "echecs_releve": { "nombre": echecs.len(), "liste": echecs, "par_fournisseur": err_h },
        "fenetres_historique": Value::Object(fen_h), "soldes_historique": Value::Object(sol_h) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinal_aller_retour() {
        assert_eq!(ordinal("1970-01-01"), Some(0));
        assert_eq!(ordinal("2026-12-04"), Some(20791));
        for z in [0, 59, 60, 365, 11016, 20791, 20820] {
            assert_eq!(ordinal(&jour_texte(z)), Some(z));
        }
        assert_eq!(jour_texte(20791), "2026-12-04");
        assert!(ordinal("2026-13-01").is_none());
    }

    fn carte(id: &str, h: Value) -> Value {
        json!({ "id": id, "nom": id.to_uppercase(), "erreur": null, "fenetres": [], "historique": h })
    }

    #[test]
    fn periodes_totaux_modeles_et_couverture() {
        let cartes = vec![
            carte("a", json!([
                { "jour": "2026-12-03", "eur": 2.0, "jetons": 100, "requetes": 4, "entree": 60, "sortie": 40,
                  "modeles": [{ "modele": "m1", "eur": 2.0, "jetons": 100, "requetes": 4 }] },
                { "jour": "2026-12-04", "eur": 1.0, "jetons": 50, "requetes": 1 },
                { "jour": "2026-10-01", "eur": 5.0, "jetons": 10 } ])),
            carte("b", json!([{ "jour": "2026-12-03", "eur": 0.5 }])),
        ];
        let u = construire(&cartes, "2026-12-04");
        // 7 j = 27 nov. .. 3 déc. : le 4 déc. (aujourd'hui) n'en fait pas partie.
        let p7 = &u["periodes"]["7j"];
        assert_eq!(p7["total_eur"], 2.5);
        assert_eq!(p7["jetons"], 100);
        assert_eq!(p7["requetes"], 4);
        assert_eq!(p7["jetons_detail"]["entree"], 60);
        assert_eq!(p7["couverture"]["jours"], 1);
        assert_eq!(p7["couverture"]["sur"], 7);
        assert_eq!(p7["par_fournisseur"][0]["id"], "a");
        assert_eq!(p7["par_fournisseur"][0]["modeles"][0]["modele"], "m1");
        assert_eq!(p7["par_modele"][0]["fournisseur_id"], "a");
        // mois = 1er..4 déc. ; tout = depuis le 1er octobre.
        assert_eq!(u["periodes"]["mois"]["total_eur"], 3.5);
        assert_eq!(u["periodes"]["tout"]["total_eur"], 8.5);
        assert_eq!(u["periodes"]["tout"]["debut"], "2026-10-01");
        assert_eq!(u["periodes"]["90j"]["total_eur"], 7.5); // sans aujourd'hui, comme 7j et 30j
        assert_eq!(u["heatmap"]["jours_releves"], 3);
        assert_eq!(u["heatmap"]["sur"], 365);
        assert_eq!(u["jours"].as_array().unwrap().len(), 3);
        assert_eq!(u["jours"][2]["par_fournisseur"]["a"]["eur"], 1.0);
        assert_eq!(u["fuseau"], "Europe/Brussels");
    }

    #[test]
    fn echecs_de_releve_comptes_et_listes() {
        let mut ko = carte("c", json!([]));
        ko["erreur"] = json!("Session expirée");
        let mut ok = carte("d", json!([]));
        ok["erreur"] = json!("x");
        ok["solde"] = json!({ "texte": "1 $" });
        let u = construire(&[ko, ok, carte("e", json!([]))], "2026-12-04");
        assert_eq!(u["echecs_releve"]["nombre"], 1);
        assert_eq!(u["echecs_releve"]["liste"][0]["id"], "c");
        assert_eq!(u["echecs_releve"]["par_fournisseur"][0]["en_cours"], true);
    }

    #[test]
    fn series_fenetres_soldes_et_jours_en_erreur() {
        let c = carte("m", json!([
            { "jour": "2026-12-02", "fenetres": [{ "libelle": "W", "utilise_pct": 10.0 }], "solde": { "montant": 5.0, "devise": "USD" } },
            { "jour": "2026-12-03", "erreur": "boom", "solde": { "montant": 4.0, "devise": "USD" } }]));
        let u = construire(&[c], "2026-12-04");
        assert_eq!(u["fenetres_historique"]["m"][0]["fenetres"][0]["utilise_pct"], 10.0);
        assert_eq!(u["soldes_historique"]["m"].as_array().unwrap().len(), 2);
        let e = &u["echecs_releve"]["par_fournisseur"][0];
        assert_eq!(e["jours_en_erreur"], 1);
        assert_eq!(e["dernier_message"], "boom");
        assert_eq!(e["en_cours"], false);
    }
}
