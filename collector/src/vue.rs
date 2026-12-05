//! Assemblage de `vue.json` (schéma : docs/vue-schema.md, exemple : web/examples/vue.json).
//! Les sources comptent en dollars ; le fichier compte en euros au taux fixe de la configuration.

use crate::date::Jour;
use crate::modele::{Fournisseur, JOURS};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::BTreeMap;

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

#[derive(Default)]
struct Quotidien {
    usd: f64,
    entree: u64,
    sortie: u64,
    cache_lu: u64,
    cache_ecrit: u64,
    raisonnement: u64,
    requetes: u64,
    echecs: u64,
    /// modèle -> (usd, jetons, requêtes)
    modeles: BTreeMap<String, (f64, u64, u64)>,
}

impl Quotidien {
    fn jetons(&self) -> u64 {
        self.entree + self.sortie
    }
}

#[derive(Default)]
struct ModeleTotal {
    usd: f64,
    entree: u64,
    sortie: u64,
    requetes: u64,
    echecs: u64,
}

/// Un enregistrement par jour de `[debut, fin]`, même les jours sans consommation.
fn par_jour(f: &Fournisseur, debut: Jour, fin: Jour) -> BTreeMap<Jour, Quotidien> {
    let mut m: BTreeMap<Jour, Quotidien> = BTreeMap::new();
    let mut j = debut;
    while j <= fin {
        m.insert(j, Quotidien::default());
        j = j.plus(1);
    }
    for l in &f.lignes {
        if let Some(a) = m.get_mut(&l.jour) {
            a.usd += l.usd;
            a.entree += l.entree;
            a.sortie += l.sortie;
            a.cache_lu += l.cache_lu;
            a.cache_ecrit += l.cache_ecrit;
            a.raisonnement += l.raisonnement;
            a.requetes += l.requetes;
            a.echecs += l.echecs;
            let e = a.modeles.entry(l.modele.clone()).or_insert((0.0, 0, 0));
            e.0 += l.usd;
            e.1 += l.entree + l.sortie;
            e.2 += l.requetes;
        }
    }
    m
}

fn periode(jours: &BTreeMap<Jour, Quotidien>, debut: Jour, fin: Jour, taux: f64) -> Value {
    let (mut usd, mut jetons, mut requetes, mut echecs) = (0.0, 0u64, 0u64, 0u64);
    for a in jours.range(debut..=fin).map(|(_, a)| a) {
        usd += a.usd;
        jetons += a.jetons();
        requetes += a.requetes;
        echecs += a.echecs;
    }
    json!({"debut": debut.iso(), "fin": fin.iso(), "eur": r2(usd / taux), "jetons": jetons, "requetes": requetes, "echecs": echecs})
}

fn plus_cher_d_abord(a: f64, b: f64) -> Ordering {
    b.partial_cmp(&a).unwrap_or(Ordering::Equal)
}

fn carte(f: &Fournisseur, t: Jour, taux: f64) -> Value {
    // 31 jours : « mois » peut remonter à 30 jours avant aujourd'hui (le 31).
    let jours = par_jour(f, t.plus(-30), t);
    let fenetre = t.plus(-(JOURS - 1));
    let conso = json!({
        "aujourdhui": periode(&jours, t, t, taux),
        "recent": periode(&jours, t.plus(-1), t.plus(-1), taux),
        "7j": periode(&jours, t.plus(-6), t, taux),
        "30j": periode(&jours, fenetre, t, taux),
        "mois": periode(&jours, t.debut_de_mois(), t, taux),
    });

    let mut historique = Vec::new();
    let mut serie = Vec::new();
    let (mut entree, mut sortie, mut cache_lu, mut cache_ecrit, mut raisonnement) = (0u64, 0u64, 0u64, 0u64, 0u64);
    for (j, a) in jours.range(fenetre..=t) {
        let mut modeles: Vec<(&String, &(f64, u64, u64))> = a.modeles.iter().collect();
        modeles.sort_by(|x, y| plus_cher_d_abord(x.1 .0, y.1 .0));
        let modeles: Vec<Value> = modeles.iter().map(|(nom, m)| json!({"modele": nom, "eur": r2(m.0 / taux), "jetons": m.1, "requetes": m.2})).collect();
        historique.push(json!({
            "jour": j.iso(), "eur": r2(a.usd / taux), "jetons": a.jetons(), "requetes": a.requetes,
            "entree": a.entree, "sortie": a.sortie, "cache_lu": a.cache_lu, "cache_ecrit": a.cache_ecrit,
            "modeles": modeles,
        }));
        serie.push(json!({"jour": j.iso(), "eur": r2(a.usd / taux), "jetons": a.jetons()}));
        entree += a.entree;
        sortie += a.sortie;
        cache_lu += a.cache_lu;
        cache_ecrit += a.cache_ecrit;
        raisonnement += a.raisonnement;
    }

    let mut par_modele: BTreeMap<&str, ModeleTotal> = BTreeMap::new();
    for l in f.lignes.iter().filter(|l| l.jour >= fenetre && l.jour <= t) {
        let m = par_modele.entry(l.modele.as_str()).or_default();
        m.usd += l.usd;
        m.entree += l.entree;
        m.sortie += l.sortie;
        m.requetes += l.requetes;
        m.echecs += l.echecs;
    }
    let mut modeles: Vec<(&str, ModeleTotal)> = par_modele.into_iter().collect();
    modeles.sort_by(|a, b| plus_cher_d_abord(a.1.usd, b.1.usd));
    let modeles: Vec<Value> = modeles
        .iter()
        .map(|(nom, m)| json!({"modele": nom, "eur": r2(m.usd / taux), "jetons_entree": m.entree, "jetons_sortie": m.sortie, "requetes": m.requetes, "echecs": m.echecs}))
        .collect();

    let mut v = json!({
        "id": f.id, "nom": f.nom, "icone": f.icone,
        "conso": conso, "historique": historique, "serie": serie, "modeles": modeles,
        "jetons_30j": {"entree": entree, "sortie": sortie, "cache_lu": cache_lu, "cache_ecrit": cache_ecrit, "raisonnement": raisonnement, "total": entree + sortie},
        "erreur": f.erreur,
    });
    if let (Some(s), Some(o)) = (&f.solde, v.as_object_mut()) {
        o.insert("solde".to_string(), json!({"texte": format!("Balance: ${:.2}", s.restant), "montant": r2(s.restant), "devise": "USD"}));
        o.insert(
            "etat".to_string(),
            json!({"libelle": format!("${:.2} left", s.restant), "utilise": r2(s.utilise), "limite": r2(s.limite), "restant": r2(s.restant), "source": s.source}),
        );
    }
    v
}

/// `maj` : horodatage ISO 8601 UTC de la collecte. `taux` : dollars par euro.
pub fn assembler(fournisseurs: &[Fournisseur], t: Jour, maj: &str, taux: f64) -> Value {
    let cartes: Vec<Value> = fournisseurs.iter().map(|f| carte(f, t, taux)).collect();
    let bornes = |debut: Jour, fin: Jour| json!({"debut": debut.iso(), "fin": fin.iso()});
    json!({
        "maj": maj,
        "couverture": {"jours": JOURS, "sur": JOURS},
        "taux": {"date": t.iso(), "usd_par_eur": taux},
        "periodes": {
            "aujourdhui": bornes(t, t),
            "recent": bornes(t.plus(-1), t.plus(-1)),
            "7j": bornes(t.plus(-6), t),
            "30j": bornes(t.plus(-(JOURS - 1)), t),
            "mois": bornes(t.debut_de_mois(), t),
        },
        "alertes": [],
        "categories": [{"id": "tokens", "fournisseurs": cartes}],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::{Ligne, Solde};

    const T: Jour = Jour(20_792); // 2026-12-05

    fn ligne(jour: Jour, modele: &str, usd: f64, entree: u64, sortie: u64) -> Ligne {
        let mut l = Ligne::nouvelle(jour, modele);
        l.usd = usd;
        l.entree = entree;
        l.sortie = sortie;
        l.requetes = 1;
        l
    }

    fn exemple() -> Fournisseur {
        let mut f = Fournisseur::nouveau("litellm", "LiteLLM");
        f.lignes.push(ligne(T, "m-a", 1.08, 100, 50));
        f.lignes.push(ligne(T, "m-b", 2.16, 10, 5));
        f.lignes.push(ligne(T.plus(-1), "m-a", 1.08, 1, 1));
        f.lignes.push(ligne(T.plus(-6), "m-a", 1.08, 1, 1));
        f.lignes.push(ligne(T.plus(-7), "m-a", 1.08, 1, 1));
        f.lignes.push(ligne(T.plus(-29), "m-a", 1.08, 1, 1));
        f.lignes.push(ligne(T.plus(-30), "m-a", 1.08, 1, 1));
        f
    }

    #[test]
    fn periodes_et_conversion_en_euros() {
        let v = assembler(&[exemple()], T, "2026-12-05T10:00:00Z", 1.08);
        let c = &v["categories"][0]["fournisseurs"][0]["conso"];
        assert_eq!(c["aujourdhui"]["eur"], 3.0);
        assert_eq!(c["aujourdhui"]["jetons"], 165);
        assert_eq!(c["aujourdhui"]["requetes"], 2);
        assert_eq!(c["recent"]["debut"], "2026-12-04");
        assert_eq!(c["recent"]["eur"], 1.0);
        assert_eq!(c["7j"]["eur"], 5.0); // aujourd'hui (3) + hier (1) + J-6 (1)
        assert_eq!(c["30j"]["eur"], 7.0); // + J-7 + J-29 ; J-30 est hors fenêtre
        assert_eq!(c["mois"]["debut"], "2026-12-01");
        assert_eq!(c["mois"]["eur"], 4.0); // 5 décembre (3) + 4 décembre (1)
        assert_eq!(v["periodes"]["30j"]["debut"], "2026-11-06");
        assert_eq!(v["taux"]["usd_par_eur"], 1.08);
    }

    #[test]
    fn historique_trente_jours_modeles_et_jetons() {
        let v = assembler(&[exemple()], T, "2026-12-05T10:00:00Z", 1.08);
        let f = &v["categories"][0]["fournisseurs"][0];
        assert_eq!(f["historique"].as_array().unwrap().len(), 30);
        assert_eq!(f["serie"].as_array().unwrap().len(), 30);
        assert_eq!(f["historique"][29]["jour"], "2026-12-05");
        assert_eq!(f["historique"][29]["modeles"][0]["modele"], "m-b"); // le plus cher d'abord
        assert_eq!(f["modeles"][0]["modele"], "m-a"); // sur 30 jours, m-a pèse 5,40 $ contre 2,16 $
        assert_eq!(f["modeles"][0]["jetons_entree"], 104);
        assert_eq!(f["modeles"][1]["modele"], "m-b");
        assert_eq!(f["jetons_30j"]["entree"], 114);
        assert_eq!(f["jetons_30j"]["total"], 114 + 59);
        assert!(f["erreur"].is_null());
        assert!(f.get("solde").is_none());
    }

    #[test]
    fn solde_et_etat_quand_la_source_les_donne() {
        let mut f = Fournisseur::nouveau("openrouter", "OpenRouter");
        f.solde = Some(Solde { utilise: 31.6, limite: 50.0, restant: 18.4, source: "OpenRouter /credits".to_string() });
        f.erreur = Some("/activity : HTTP 403".to_string());
        let v = assembler(&[f], T, "x", 1.08);
        let c = &v["categories"][0]["fournisseurs"][0];
        assert_eq!(c["solde"]["texte"], "Balance: $18.40");
        assert_eq!(c["solde"]["devise"], "USD");
        assert_eq!(c["etat"]["libelle"], "$18.40 left");
        assert_eq!(c["etat"]["limite"], 50.0);
        assert_eq!(c["erreur"], "/activity : HTTP 403");
    }

    #[test]
    fn le_31_du_mois_le_mois_garde_son_premier_jour() {
        let t = Jour::de_ymd(2026, 12, 31);
        let mut f = Fournisseur::nouveau("litellm", "LiteLLM");
        f.lignes.push(ligne(Jour::de_ymd(2026, 12, 1), "m", 1.08, 1, 1));
        let v = assembler(&[f], t, "x", 1.08);
        assert_eq!(v["categories"][0]["fournisseurs"][0]["conso"]["mois"]["eur"], 1.0);
    }

    #[test]
    fn aucune_ligne_donne_des_zeros_pas_une_absence() {
        let v = assembler(&[Fournisseur::nouveau("litellm", "LiteLLM")], T, "x", 1.08);
        let f = &v["categories"][0]["fournisseurs"][0];
        assert_eq!(f["conso"]["30j"]["eur"], 0.0);
        assert_eq!(f["modeles"].as_array().unwrap().len(), 0);
    }
}
