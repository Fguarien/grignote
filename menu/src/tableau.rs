//! Tableau de bord « Utilisation et dépenses » (volet des Réglages) : les chiffres d'une période,
//! calculés en pur à partir de `/api/barre` (`depenses.7j`, `depenses.30j`, `periodes.mois`).
//! 90 jours, « Tout », les requêtes et jetons par jour, la carte d'activité sur 12 mois et les
//! échecs de relevé détaillés ne sont pas dans l'API : ils n'apparaissent pas ici (cf. parité).
use crate::carte::{DepFourn, DepModele, Depenses, Donnees};

#[derive(Clone, Debug, PartialEq)]
pub struct JourT {
    pub jour: String,
    pub total: f64,
    /// (id, €) du plus gros au plus petit, sans les zéros.
    pub par: Vec<(String, f64)>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Tableau {
    pub periode: String,
    pub debut: String,
    pub fin: String,
    pub total: f64,
    /// Jetons suivis ; `None` si l'API ne les donne pas pour cette période (mois en cours).
    pub jetons: Option<f64>,
    pub detail: Option<[f64; 5]>,
    pub abonnements: usize,
    pub avec_depense: usize,
    pub tarifes: usize,
    pub non_tarifes: usize,
    pub non_mesures: usize,
    pub estimes: usize,
    pub jours: Vec<JourT>,
    pub fournisseurs: Vec<DepFourn>,
    pub modeles: Vec<DepModele>,
    /// Jours couverts / jours de la période.
    pub couverture: (usize, usize),
    pub partiel: bool,
    /// Fournisseurs en erreur au dernier relevé.
    pub echecs: usize,
}
impl Tableau {
    /// Jour le plus dépensier (jour, €).
    pub fn max_jour(&self) -> Option<(&str, f64)> {
        self.jours.iter().filter(|j| j.total > 0.0).max_by(|a, b| a.total.total_cmp(&b.total)).map(|j| (j.jour.as_str(), j.total))
    }
}

fn nettoyer(par: &[(String, f64)], exclus: &[String]) -> Vec<(String, f64)> {
    let mut v: Vec<(String, f64)> = par.iter().filter(|(id, x)| *x > 0.0 && !exclus.contains(id)).cloned().collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    v
}

/// `periode` : « 7j », « 30j » ou « mois ». Rien si l'API n'a pas de dépenses.
pub fn tableau(d: &Donnees, periode: &str, exclus: &[String]) -> Option<Tableau> {
    let (src, mois): (&Depenses, bool) = match periode {
        "7j" => (d.depenses_7j.as_ref().or(d.depenses.as_ref())?, false),
        "mois" => (d.depenses.as_ref()?, true),
        _ => (d.depenses.as_ref()?, false),
    };
    let debut_mois = d.debut_mois.clone().unwrap_or_default();
    let jours: Vec<JourT> = src
        .par_jour
        .iter()
        .filter(|(j, _, _)| !mois || debut_mois.is_empty() || *j >= debut_mois)
        .map(|(j, total, par)| {
            let par = nettoyer(par, exclus);
            let somme: f64 = if exclus.is_empty() { *total } else { par.iter().map(|a| a.1).sum() };
            JourT { jour: j.clone(), total: somme, par }
        })
        .collect();
    let total: f64 = jours.iter().map(|j| j.total).sum();
    // Fournisseurs : l'API pour 7/30 jours, la somme des jours pour le mois.
    let noms = |id: &str| d.fournisseurs.iter().find(|p| p.id == id).map(|p| p.nom.clone()).unwrap_or_else(|| id.to_string());
    let mut fournisseurs: Vec<DepFourn> = if mois {
        let mut m: Vec<(String, f64)> = vec![];
        for j in &jours {
            for (id, x) in &j.par {
                match m.iter_mut().find(|a| a.0 == *id) {
                    Some(a) => a.1 += x,
                    None => m.push((id.clone(), *x)),
                }
            }
        }
        m.into_iter()
            .map(|(id, eur)| {
                let base = src.par_fournisseur.iter().find(|p| p.id == id);
                DepFourn { nom: base.map(|p| p.nom.clone()).unwrap_or_else(|| noms(&id)), jetons: 0.0, tarification: base.map(|p| p.tarification.clone()).unwrap_or_default(), couleur: base.and_then(|p| p.couleur), id, eur }
            })
            .collect()
    } else {
        src.par_fournisseur.iter().filter(|p| p.eur > 0.0 && !exclus.contains(&p.id)).cloned().collect()
    };
    fournisseurs.sort_by(|a, b| b.eur.total_cmp(&a.eur));
    let modeles: Vec<DepModele> = if mois { vec![] } else { src.modeles.iter().filter(|m| !exclus.contains(&m.fournisseur_id)).cloned().collect() };
    let (debut, fin) = (jours.first().map(|j| j.jour.clone()).unwrap_or_default(), jours.last().map(|j| j.jour.clone()).unwrap_or_default());
    let couvre = jours.iter().filter(|j| j.total > 0.0).count();
    let (c_jours, c_sur) = if mois { (jours.len().min(couvre.max(jours.len())), jours.len()) } else { (src.jours, src.sur) };
    let partiel = src.non_tarifes + src.non_mesures > 0 || c_jours < c_sur || src.estimes > 0;
    let echecs = d.fournisseurs.iter().filter(|p| p.erreur.is_some()).count();
    Some(Tableau {
        periode: periode.to_string(),
        debut,
        fin,
        total,
        jetons: if mois { None } else { Some(src.jetons) },
        detail: if mois { None } else { src.detail },
        abonnements: src.abonnements,
        avec_depense: src.avec_depense,
        tarifes: src.tarifes,
        non_tarifes: src.non_tarifes,
        non_mesures: src.non_mesures,
        estimes: src.estimes,
        jours,
        fournisseurs,
        modeles,
        couverture: (c_jours, c_sur),
        partiel,
        echecs,
    })
}

/// Jour voisin dans le graphique : `cur` (ou le dernier) décalé de `d`, borné à `0..n`.
pub fn jour_voisin(cur: Option<usize>, n: usize, d: i64) -> usize {
    let dernier = n.saturating_sub(1) as i64;
    (cur.map(|x| x as i64).unwrap_or(dernier) + d).clamp(0, dernier) as usize
}

const MOIS_FR: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
const MOIS_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const JOURS_FR: [&str; 7] = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."];
const JOURS_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
fn ymd(iso: &str) -> Option<(i64, usize, i64)> {
    let mut it = iso.get(..10)?.split('-');
    let (y, m, d) = (it.next()?.parse::<i64>().ok()?, it.next()?.parse::<usize>().ok()?, it.next()?.parse::<i64>().ok()?);
    (1..=12).contains(&m).then_some((y, m, d))
}
/// Jour de la semaine (0 = lundi) d'une date ISO.
fn jour_semaine(y: i64, m: usize, d: i64) -> usize {
    // Algorithme de Sakamoto, 0 = dimanche.
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    let w = (y + y / 4 - y / 100 + y / 400 + t[m - 1] + d).rem_euclid(7) as usize;
    (w + 6) % 7
}
/// « 2026-12-03 » → « 3 déc. 2026 » / « Dec 3, 2026 ».
pub fn date_courte(iso: &str, fr: bool) -> String {
    match ymd(iso) {
        Some((y, m, d)) if fr => format!("{d} {} {y}", MOIS_FR[m - 1]),
        Some((y, m, d)) => format!("{} {d}, {y}", MOIS_EN[m - 1]),
        None => iso.to_string(),
    }
}
/// « 2026-12-03 » → « jeu. 3 déc. » / « Thu, Dec 3 ».
pub fn jour_court(iso: &str, fr: bool) -> String {
    match ymd(iso) {
        Some((y, m, d)) if fr => format!("{} {d} {}", JOURS_FR[jour_semaine(y, m, d)], MOIS_FR[m - 1]),
        Some((y, m, d)) => format!("{}, {} {d}", JOURS_EN[jour_semaine(y, m, d)], MOIS_EN[m - 1]),
        None => iso.to_string(),
    }
}
/// « 12-03 » : étiquette d'axe.
pub fn jour_axe(iso: &str, fr: bool) -> String {
    match ymd(iso) {
        Some((_, m, d)) if fr => format!("{d} {}", MOIS_FR[m - 1]),
        Some((_, m, d)) => format!("{} {d}", MOIS_EN[m - 1]),
        None => iso.to_string(),
    }
}

/// 1 234 567 → « 1,2M » ; 171 000 → « 171K » ; 0 → « — ».
pub fn compact(x: f64) -> String {
    if x <= 0.0 {
        return "—".into();
    }
    let (v, u) = if x >= 1e9 { (x / 1e9, "G") } else if x >= 1e6 { (x / 1e6, "M") } else if x >= 1e3 { (x / 1e3, "K") } else { return format!("{}", x.round() as i64) };
    let s = if v >= 100.0 { format!("{}", v.round() as i64) } else { format!("{:.1}", v).replace('.', ",").trim_end_matches(",0").to_string() };
    format!("{s}{u}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::carte::analyser;
    use serde_json::json;

    fn donnees() -> Donnees {
        let dep30 = json!({"total_eur": 10.0, "jetons": 1000000.0, "abonnements": {"total": 3, "avec_depense": 2}, "couverture": {"jours": 3, "sur": 4}, "tarifes": 2, "non_tarifes": 1, "non_mesures": 0, "estimes": 0,
          "jetons_detail": {"entree": 600000.0, "sortie": 300000.0, "cache_lu": 100000.0, "cache_ecrit": 0.0, "raisonnement": 0.0},
          "par_fournisseur": [{"id":"claude","nom":"Claude","eur":6.0,"jetons":0,"tarification":"tarife"},{"id":"grok","nom":"Grok","eur":4.0,"jetons":1000000.0,"tarification":"estime"}],
          "par_modele": [{"modele":"m1","fournisseur_id":"grok","fournisseur":"Grok","eur":4.0,"jetons":1000000.0,"requetes":42}],
          "par_jour": [{"jour":"2026-11-30","total_eur":1.0,"par_fournisseur":{"claude":1.0}},{"jour":"2026-12-01","total_eur":3.0,"par_fournisseur":{"claude":2.0,"grok":1.0}},{"jour":"2026-12-02","total_eur":0.0,"par_fournisseur":{}},{"jour":"2026-12-03","total_eur":6.0,"par_fournisseur":{"claude":3.0,"grok":3.0}}]});
        let dep7 = json!({"total_eur": 9.0, "jetons": 900000.0, "abonnements": {"total": 3, "avec_depense": 2}, "couverture": {"jours": 7, "sur": 7}, "par_fournisseur": [], "par_modele": [], "par_jour": []});
        analyser(&json!({"maj":"2026-12-04T09:00:00Z","vue_fraiche":true,"periodes":{"mois":{"debut":"2026-12-01","fin":"2026-12-04"}},"depenses":{"30j":dep30,"7j":dep7},
          "fournisseurs":[{"id":"claude","nom":"Claude","categorie":"abonnement","conso":{},"fenetres":[],"erreur":"Not logged in"},{"id":"grok","nom":"Grok","categorie":"tokens","conso":{},"fenetres":[],"erreur":null}]}))
    }

    #[test]
    fn trente_jours_complets() {
        let t = tableau(&donnees(), "30j", &[]).unwrap();
        assert_eq!(t.total, 10.0);
        assert_eq!(t.jetons, Some(1_000_000.0));
        assert_eq!(t.detail, Some([600000.0, 300000.0, 100000.0, 0.0, 0.0]));
        assert_eq!((t.debut.as_str(), t.fin.as_str()), ("2026-11-30", "2026-12-03"));
        assert_eq!(t.couverture, (3, 4));
        assert!(t.partiel, "non tarifés > 0 et couverture incomplète");
        assert_eq!(t.echecs, 1);
        assert_eq!(t.max_jour(), Some(("2026-12-03", 6.0)));
        assert_eq!(t.fournisseurs.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["claude", "grok"]);
        assert_eq!(t.modeles.len(), 1);
        assert_eq!(t.jours[3].par[0].0, "claude");
    }
    #[test]
    fn sept_jours_vient_de_l_api() {
        let t = tableau(&donnees(), "7j", &[]).unwrap();
        assert_eq!(t.jetons, Some(900_000.0));
        assert_eq!(t.couverture, (7, 7));
        assert!(t.jours.is_empty(), "série vide : le graphique le dit");
    }
    #[test]
    fn mois_en_cours_recalcule_depuis_les_jours() {
        let t = tableau(&donnees(), "mois", &[]).unwrap();
        assert_eq!(t.jours.len(), 3, "le 30 novembre est hors du mois");
        assert_eq!(t.total, 9.0);
        assert_eq!(t.jetons, None, "jetons du mois : pas dans l'API");
        assert!(t.modeles.is_empty());
        let claude = t.fournisseurs.iter().find(|p| p.id == "claude").unwrap();
        assert_eq!(claude.eur, 5.0);
        assert_eq!(claude.nom, "Claude");
    }
    #[test]
    fn sources_exclues_retirees_partout() {
        let t = tableau(&donnees(), "30j", &["grok".to_string()]).unwrap();
        assert_eq!(t.total, 6.0);
        assert!(t.fournisseurs.iter().all(|p| p.id != "grok"));
        assert!(t.modeles.is_empty());
        assert!(t.jours.iter().all(|j| j.par.iter().all(|a| a.0 != "grok")));
    }
    #[test]
    fn sans_depenses_rien() {
        assert!(tableau(&Donnees::default(), "30j", &[]).is_none());
    }
    #[test]
    fn dates_et_jours_de_semaine() {
        assert_eq!(date_courte("2026-12-03", true), "3 déc. 2026");
        assert_eq!(date_courte("2026-12-03", false), "Dec 3, 2026");
        assert_eq!(jour_court("2026-12-04", false), "Fri, Dec 4", "capture de référence : Fri, Dec 4");
        assert_eq!(jour_court("2026-11-30", false), "Mon, Nov 30");
        assert_eq!(jour_court("2026-12-01", true), "mar. 1 déc.");
        assert_eq!(jour_axe("2026-11-05", false), "Nov 5");
        assert_eq!(date_courte("n'importe quoi", true), "n'importe quoi");
    }
    #[test]
    fn jour_voisin_borne() {
        assert_eq!(jour_voisin(None, 5, -1), 3, "sans sélection : part du dernier jour");
        assert_eq!(jour_voisin(Some(0), 5, -1), 0);
        assert_eq!(jour_voisin(Some(4), 5, 1), 4);
        assert_eq!(jour_voisin(Some(2), 5, 1), 3);
        assert_eq!(jour_voisin(None, 0, 1), 0);
    }
    #[test]
    fn nombres_compacts() {
        assert_eq!(compact(0.0), "—");
        assert_eq!(compact(950.0), "950");
        assert_eq!(compact(171_000.0), "171K");
        assert_eq!(compact(1_234_567.0), "1,2M");
        assert_eq!(compact(2_078_137_298.0), "2,1G");
        assert_eq!(compact(1_000_000.0), "1M");
    }
}
