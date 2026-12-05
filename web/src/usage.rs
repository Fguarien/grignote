//! Tableau de bord « Usage & Spend » (copie du volet de CodexBar) : agrégats par période, série quotidienne par
//! fournisseur et par modèle, heatmap de jetons, échecs de relevé. Calculé à partir de `historique[]` de chaque carte
//! (écrit par le collecteur, 365 j, un jour par fichier relevé), donc APRÈS masques et réglages : une carte masquée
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

pub fn construire(cartes: &[Value], aujourdhui: &str, fuseau: &str) -> Value {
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
        let mut pm: Vec<Value> = modeles_jour.get(z).into_iter().flatten().map(|((fid, m), t)| {
            let mut o = t.json();
            o["fournisseur_id"] = json!(fid);
            o["fournisseur"] = info(fid).and_then(|f| f.get("nom")).cloned().unwrap_or(Value::Null);
            o["modele"] = json!(m);
            o
        }).collect();
        pm.sort_by(|a, b| e(b, "eur").partial_cmp(&e(a, "eur")).unwrap_or(std::cmp::Ordering::Equal).then(n(b, "jetons").cmp(&n(a, "jetons"))));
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
    let mut cred_h = Map::new();
    for f in cartes {
        let id = f.get("id").and_then(|x| x.as_str()).unwrap_or("");
        let hs = f.get("historique").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]);
        let mut fs = Vec::new();
        let mut ss = Vec::new();
        let mut cs = Vec::new();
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
            for c in h.get("credits").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
                cs.push(json!({ "jour": jour, "service": c.get("service"), "credits": c.get("credits"), "unite": c.get("unite").cloned().unwrap_or(json!("USD")) }));
            }
            if let Some(m) = h.get("erreur").and_then(|x| x.as_str()) {
                nb += 1;
                dernier = Some((jour, m));
            }
        }
        if !fs.is_empty() {
            fen_h.insert(id.into(), json!({ "jours": fs, "points": [] }));
        }
        if !cs.is_empty() {
            cred_h.insert(id.into(), json!(cs));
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

    json!({ "fuseau": fuseau, "fuseau_donnees": crate::fuseau::DEFAUT, "conservation_jours": CONSERVATION_JOURS, "aujourdhui": aujourdhui,
        "periodes": Value::Object(sortie_periodes), "jours": jours,
        "heatmap": { "sur": CONSERVATION_JOURS, "jours_releves": releves.len(), "total_jetons": total_jetons, "jours": hm_jours },
        "echecs_releve": { "nombre": echecs.len(), "liste": echecs, "par_fournisseur": err_h },
        "fenetres_historique": Value::Object(fen_h), "soldes_historique": Value::Object(sol_h), "credits_jour": Value::Object(cred_h), "live": {} })
}

/// Fenêtres vues par le poste (historique serveur, `poste-historique.jsonl`) : ajoute à `fenetres_historique[id]`
/// `points` (résolution d'origine, 48 dernières heures) et complète `jours` (dernier point de chaque jour Bruxelles
/// et de chaque fenêtre) pour les jours que le relevé n'a pas couverts. Les cartes masquées sont ignorées.
pub fn fusionner_fenetres_poste(usage: &mut Value, points: &[Value], ids_visibles: &[String], maintenant: i64, fuseau: &str) {
    let Some(fh) = usage.get_mut("fenetres_historique").and_then(|x| x.as_object_mut()) else { return };
    let mut par_id: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
    for p in points {
        if let Some(id) = p["id"].as_str().filter(|i| ids_visibles.iter().any(|v| v == i)) {
            par_id.entry(id.to_string()).or_default().push(p);
        }
    }
    for (id, pts) in par_id {
        let entree = fh.entry(id).or_insert_with(|| json!({ "jours": [], "points": [] }));
        let recents: Vec<Value> = pts.iter().filter(|p| p["t"].as_i64().unwrap_or(0) >= maintenant - 48 * 3600)
            .map(|p| json!({ "t": p["t"], "libelle": p["libelle"], "utilise_pct": p["utilise_pct"] })).collect();
        entree["points"] = json!(recents);
        // dernier point par (jour, fenêtre)
        let mut dernier: BTreeMap<(String, String), (i64, f64)> = BTreeMap::new();
        for p in &pts {
            let (Some(t), Some(l), Some(u)) = (p["t"].as_i64(), p["libelle"].as_str(), p["utilise_pct"].as_f64()) else { continue };
            let k = (crate::fuseau::jour_local(t, fuseau).unwrap_or_default(), l.to_string());
            if dernier.get(&k).is_none_or(|d| d.0 <= t) {
                dernier.insert(k, (t, u));
            }
        }
        let mut jours: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for ((j, l), (_, u)) in dernier {
            jours.entry(j).or_default().push(json!({ "libelle": l, "utilise_pct": u }));
        }
        let deja: Vec<String> = entree["jours"].as_array().map(|a| a.iter().filter_map(|x| x["jour"].as_str().map(String::from)).collect()).unwrap_or_default();
        let mut liste: Vec<Value> = entree["jours"].as_array().cloned().unwrap_or_default();
        for (j, f) in jours {
            if !deja.contains(&j) {
                liste.push(json!({ "jour": j, "fenetres": f }));
            }
        }
        liste.sort_by(|a, b| a["jour"].as_str().cmp(&b["jour"].as_str()));
        entree["jours"] = json!(liste);
    }
}

/// Courbe live (jetons/minute, 60 min) écrite par le collecteur : `usage.live[id]`, cartes visibles seulement,
/// sinon vide. Un fichier de plus de 5 min est ignoré (relevé arrêté) : mieux vaut pas de courbe qu'une courbe figée.
pub fn fusionner_live(usage: &mut Value, live: &Value, ids_visibles: &[String], maintenant: i64) {
    let maj = live.get("maj").and_then(|x| x.as_i64()).unwrap_or(0);
    if maintenant - maj > 300 || maj - maintenant > 300 {
        return;
    }
    let mut sortie = Map::new();
    for (id, pts) in live.get("fournisseurs").and_then(|x| x.as_object()).into_iter().flatten() {
        if id == "litellm" || ids_visibles.iter().any(|v| v == id) {
            sortie.insert(id.clone(), pts.clone());
        }
    }
    usage["live"] = Value::Object(sortie);
    usage["live_maj"] = json!(maj);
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
        let u = construire(&cartes, "2026-12-04", "Europe/Brussels");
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
        let pm = &u["jours"][1]["par_modele"][0]; // 2026-12-03 : modèle m1 de « a »
        assert_eq!(pm["modele"], "m1");
        assert_eq!(pm["fournisseur_id"], "a");
        assert_eq!(pm["fournisseur"], "A");
        assert_eq!(pm["eur"], 2.0);
        assert_eq!(pm["jetons"], 100);
        assert_eq!(pm["requetes"], 4);
        assert!(u["jours"][2].get("par_modele").is_some(), "présent même vide");
        assert_eq!(u["fuseau"], "Europe/Brussels");
    }

    #[test]
    fn fenetres_du_poste_fusionnees_points_recents_et_jours() {
        let mut u = json!({ "fenetres_historique": {} });
        let t0 = crate::usage::ordinal("2026-12-04").unwrap() * 86400 + 10 * 3600;
        let pts = vec![
            json!({ "t": t0 - 5 * 86400, "id": "claude", "libelle": "Weekly", "utilise_pct": 10.0 }),
            json!({ "t": t0 - 600, "id": "claude", "libelle": "Weekly", "utilise_pct": 50.0 }),
            json!({ "t": t0, "id": "claude", "libelle": "Weekly", "utilise_pct": 51.0 }),
            json!({ "t": t0, "id": "cache", "libelle": "Weekly", "utilise_pct": 1.0 })];
        fusionner_fenetres_poste(&mut u, &pts, &["claude".to_string()], t0, "Europe/Brussels");
        let c = &u["fenetres_historique"]["claude"];
        assert_eq!(c["points"].as_array().unwrap().len(), 2, "48 h seulement");
        assert_eq!(c["jours"].as_array().unwrap().len(), 2);
        assert_eq!(c["jours"][1]["fenetres"][0]["utilise_pct"], 51.0, "dernier point du jour");
        assert!(u["fenetres_historique"].get("cache").is_none(), "carte non visible ignorée");
    }

    #[test]
    fn live_filtre_les_cartes_masquees_et_ignore_un_fichier_perime() {
        let live = json!({ "maj": 1000, "fournisseurs": { "hetzner": [{ "t": 940, "jetons": 5 }], "ovh": [{ "t": 940, "jetons": 9 }] } });
        let mut u = json!({ "live": {} });
        fusionner_live(&mut u, &live, &["hetzner".to_string()], 1030);
        assert_eq!(u["live"]["hetzner"][0]["jetons"], 5);
        assert!(u["live"].get("ovh").is_none(), "masquée");
        assert_eq!(u["live_maj"], 1000);
        let mut v = json!({ "live": {} });
        fusionner_live(&mut v, &live, &["hetzner".to_string()], 1000 + 301);
        assert!(v["live"].as_object().unwrap().is_empty(), "fichier périmé ignoré");
        assert!(v.get("live_maj").is_none());
    }

    #[test]
    fn fuseau_los_angeles_decale_aujourd_hui_et_les_periodes() {
        let cartes = vec![carte("a", json!([{ "jour": "2026-12-04", "eur": 1.0 }, { "jour": "2026-12-03", "eur": 2.0 }]))];
        // Bruxelles est déjà le 5 ; Los Angeles est encore le 4 : la période 7j de LA finit le 3, celle de Bruxelles le 4.
        let bru = construire(&cartes, "2026-12-05", "Europe/Brussels");
        let la = construire(&cartes, "2026-12-04", "America/Los_Angeles");
        assert_eq!(bru["periodes"]["7j"]["fin"], "2026-12-04");
        assert_eq!(bru["periodes"]["7j"]["total_eur"], 3.0);
        assert_eq!(la["periodes"]["7j"]["fin"], "2026-12-03");
        assert_eq!(la["periodes"]["7j"]["total_eur"], 2.0);
        assert_eq!(la["fuseau"], "America/Los_Angeles");
        assert_eq!(la["fuseau_donnees"], "Europe/Brussels");
        assert_eq!(la["aujourdhui"], "2026-12-04");
    }

    #[test]
    fn credits_jour_par_service() {
        let c = carte("openrouter", json!([
            { "jour": "2026-12-03", "credits": [{ "service": "litellm-proxy", "credits": 0.62 }] },
            { "jour": "2026-12-02" }]));
        let u = construire(&[c], "2026-12-04", "Europe/Brussels");
        let cj = &u["credits_jour"]["openrouter"];
        assert_eq!(cj.as_array().unwrap().len(), 1);
        assert_eq!(cj[0]["service"], "litellm-proxy");
        assert_eq!(cj[0]["credits"], 0.62);
        assert_eq!(cj[0]["unite"], "USD");
        assert!(u["credits_jour"].get("perplexity").is_none(), "aucune source journalière");
    }

    #[test]
    fn echecs_de_releve_comptes_et_listes() {
        let mut ko = carte("c", json!([]));
        ko["erreur"] = json!("Session expirée");
        let mut ok = carte("d", json!([]));
        ok["erreur"] = json!("x");
        ok["solde"] = json!({ "texte": "1 $" });
        let u = construire(&[ko, ok, carte("e", json!([]))], "2026-12-04", "Europe/Brussels");
        assert_eq!(u["echecs_releve"]["nombre"], 1);
        assert_eq!(u["echecs_releve"]["liste"][0]["id"], "c");
        assert_eq!(u["echecs_releve"]["par_fournisseur"][0]["en_cours"], true);
    }

    #[test]
    fn series_fenetres_soldes_et_jours_en_erreur() {
        let c = carte("m", json!([
            { "jour": "2026-12-02", "fenetres": [{ "libelle": "W", "utilise_pct": 10.0 }], "solde": { "montant": 5.0, "devise": "USD" } },
            { "jour": "2026-12-03", "erreur": "boom", "solde": { "montant": 4.0, "devise": "USD" } }]));
        let u = construire(&[c], "2026-12-04", "Europe/Brussels");
        assert_eq!(u["fenetres_historique"]["m"]["jours"][0]["fenetres"][0]["utilise_pct"], 10.0);
        assert_eq!(u["soldes_historique"]["m"].as_array().unwrap().len(), 2);
        let e = &u["echecs_releve"]["par_fournisseur"][0];
        assert_eq!(e["jours_en_erreur"], 1);
        assert_eq!(e["dernier_message"], "boom");
        assert_eq!(e["en_cours"], false);
    }
}
