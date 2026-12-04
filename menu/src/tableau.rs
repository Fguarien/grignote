//! Tableau de bord « Utilisation et dépenses » (volet des Réglages) : les chiffres d'une période,
//! calculés en pur à partir de `/api/barre` (`depenses.7j`, `depenses.30j`, `periodes.mois`).
//! 90 jours, « Tout », les requêtes et jetons par jour, la carte d'activité sur 12 mois et les
//! échecs de relevé détaillés ne sont pas dans l'API : ils n'apparaissent pas ici (cf. parité).
use crate::carte::{DepFourn, DepModele, Depenses, Donnees};

#[derive(Clone, Debug, PartialEq)]
pub struct JourT {
    pub jour: String,
    pub total: f64,
    /// Jetons et requêtes du jour (objet `usage`) ; 0 si absents.
    pub jetons: f64,
    pub requetes: f64,
    /// Modèles du jour (objet `usage`), sources exclues retirées.
    pub modeles: Vec<crate::carte::DepModele>,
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
    /// Requêtes de la période (objet `usage`) ; `None` sans lui.
    pub requetes: Option<f64>,
    /// Fuseau des statistiques, fixé par l'API.
    pub fuseau: Option<String>,
    pub partiel: bool,
    /// Données du poste périmées (relevé trop ancien) : badge « stale data ».
    pub perime: bool,
    /// Part de la dépense couverte par le détail par modèle (0..=1) ; < 1 = « Partial model breakdown ».
    pub part_modeles: f64,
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
    let usage = d.usage.as_ref().and_then(|u| u.periodes.iter().find(|p| p.0 == periode)).map(|p| &p.1);
    let (src, mois): (&Depenses, bool) = match periode {
        _ if usage.is_some() => (usage?, false),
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
            let (jetons, requetes) = src.jours_detail.iter().find(|x| x.0 == *j).map(|x| (x.1, x.2)).unwrap_or((0.0, 0.0));
            let modeles = src.jours_modeles.iter().find(|x| x.0 == *j).map(|x| x.1.iter().filter(|m| !exclus.contains(&m.fournisseur_id)).cloned().collect()).unwrap_or_default();
            JourT { jour: j.clone(), total: somme, jetons, requetes, modeles, par }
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
    let echecs = d.usage.as_ref().map(|u| u.echecs.len()).unwrap_or_else(|| d.fournisseurs.iter().filter(|p| p.erreur.is_some()).count());
    let part_modeles = if total > 0.0 && !modeles.is_empty() { (modeles.iter().map(|m| m.eur).sum::<f64>() / total).min(1.0) } else { 1.0 };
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
        requetes: usage.map(|u| u.requetes),
        fuseau: d.usage.as_ref().map(|u| u.fuseau.clone()).filter(|f| !f.is_empty()),
        partiel,
        perime: !d.fraiche,
        part_modeles,
        echecs,
    })
}

fn jours_depuis_epoque(y: i64, m: i64, d: i64) -> i64 {
    // Algorithme de Howard Hinnant (jours depuis 1970-01-01).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
fn date_depuis_epoque(z: i64) -> (i64, usize, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m as usize, d)
}
/// « 2026-12-04 » moins `n` jours.
pub fn jour_moins(iso: &str, n: i64) -> Option<String> {
    let (y, m, d) = ymd(iso)?;
    let (y2, m2, d2) = date_depuis_epoque(jours_depuis_epoque(y, m as i64, d) - n);
    Some(format!("{y2:04}-{m2:02}-{d2:02}"))
}

/// Une case de la carte d'activité : colonne (semaine), ligne (0 = lundi), niveau 0..=4.
#[derive(Clone, Debug, PartialEq)]
pub struct Cellule {
    pub col: usize,
    pub ligne: usize,
    pub jour: String,
    pub jetons: f64,
    pub niveau: u8,
    /// Le jour figure dans la série (sinon : pas de relevé ce jour-là).
    pub connu: bool,
}
/// Carte d'activité : `cols` semaines se terminant par la semaine de `aujourdhui` (cases futures omises).
pub fn cellules_activite(heat: &[(String, f64)], aujourdhui: &str, cols: usize) -> Vec<Cellule> {
    let Some((y, m, d)) = ymd(aujourdhui) else { return vec![] };
    let wd = jour_semaine(y, m, d) as i64;
    let max = heat.iter().map(|h| h.1).fold(0.0, f64::max);
    let mut out = vec![];
    for col in 0..cols {
        for ligne in 0..7usize {
            let avant = (cols as i64 - 1 - col as i64) * 7 + (wd - ligne as i64);
            if avant < 0 {
                continue;
            }
            let Some(jour) = jour_moins(aujourdhui, avant) else { continue };
            let trouve = heat.iter().find(|h| h.0 == jour);
            let jetons = trouve.map(|h| h.1).unwrap_or(0.0);
            let niveau = if jetons <= 0.0 || max <= 0.0 { 0 } else { 1 + ((jetons / max * 4.0).ceil() as u8).clamp(1, 4) - 1 };
            out.push(Cellule { col, ligne, jour, jetons, niveau, connu: trouve.is_some() });
        }
    }
    out
}
/// Ce que dessine la carte d'activité selon « View » (CodexBar `SpendActivityViewMode`).
#[derive(Clone, Debug, PartialEq)]
pub struct PlanActivite {
    /// Aucun jeton sur les 12 mois : texte « No activity in the last 12 months », pas de grille.
    pub vide: bool,
    /// Au moins un jour sans relevé : mention « Unavailable ».
    pub inconnu: bool,
    /// Valeur par colonne (semaine) en modes Weekly et Cumulative ; vide en mode Daily.
    pub colonnes: Vec<f64>,
    /// Légende sous la carte : clé de texte (« Each column = 1 week », « Running total ») ou vide.
    pub legende: &'static str,
}
pub fn plan_activite(cases: &[Cellule], mode: &str) -> PlanActivite {
    let vide = cases.iter().all(|c| c.jetons <= 0.0);
    let inconnu = cases.iter().any(|c| !c.connu);
    let cols = cases.iter().map(|c| c.col + 1).max().unwrap_or(0);
    let mut semaine = vec![0.0; cols];
    for c in cases {
        semaine[c.col] += c.jetons;
    }
    let (colonnes, legende) = match mode {
        "semaine" => (semaine, "Each column = 1 week"),
        "cumul" => {
            let mut acc = 0.0;
            (semaine.into_iter().map(|v| { acc += v; acc }).collect(), "Running total")
        }
        _ => (vec![], ""),
    };
    PlanActivite { vide, inconnu, colonnes, legende }
}

/// Étiquettes de mois au-dessus de la carte : (colonne, « janv. »…) à chaque changement de mois.
pub fn mois_de_la_carte(cases: &[Cellule], fr: bool) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = vec![];
    let mut dernier = 0usize;
    for c in cases.iter().filter(|c| c.ligne == 0) {
        if let Some((_, m, _)) = ymd(&c.jour) {
            if m != dernier {
                out.push((c.col, (if fr { MOIS_FR[m - 1] } else { MOIS_EN[m - 1] }).to_string()));
                dernier = m;
            }
        }
    }
    out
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
    fn periodes_90j_et_tout_viennent_de_l_objet_usage() {
        let mut d = donnees();
        assert!(tableau(&d, "90j", &[]).is_none() || tableau(&d, "90j", &[]).unwrap().requetes.is_none(), "sans usage : pas de requêtes");
        let periode = |debut: &str, eur: f64| serde_json::json!({"debut": debut, "fin": "2026-12-04", "eur": eur, "total_eur": eur, "jetons": 300, "requetes": 12,
            "couverture": {"jours": 2, "sur": 2}, "abonnements": {"avec_depense": 1, "total": 2}, "tarification": {"tarifes": 1, "estimes": 0, "non_tarifes": 0, "non_mesures": 1},
            "jetons_detail": {"entree": 200, "sortie": 100, "cache_lu": 0, "cache_ecrit": 0, "raisonnement": 0}, "par_fournisseur": [], "par_modele": []});
        let v = serde_json::json!({"usage": {"aujourdhui": "2026-12-04", "fuseau": "Europe/Brussels",
            "periodes": {"90j": periode("2026-09-06", 50.0), "tout": periode("2026-01-01", 90.0), "7j": periode("2026-11-28", 5.0), "30j": periode("2026-11-04", 20.0), "mois": periode("2026-12-01", 8.0)},
            "jours": [{"jour": "2026-12-03", "jetons": 100, "par_fournisseur": {"claude": {"eur": 2.0, "jetons": 100, "requetes": 7}}},
                      {"jour": "2026-12-04", "jetons": 200, "par_fournisseur": {"claude": {"eur": 3.0, "jetons": 200, "requetes": 5}}}],
            "heatmap": {"jours": [{"jour": "2026-12-04", "jetons": 200}], "jours_releves": 1, "sur": 365, "total_jetons": 200},
            "echecs_releve": {"liste": [{"id": "gemini", "nom": "Gemini", "erreur": "x"}], "nombre": 1, "par_fournisseur": []}}});
        d.usage = crate::carte::analyser(&v).usage;
        let u = d.usage.as_ref().expect("usage lu");
        assert_eq!((u.periodes.len(), u.fuseau.as_str(), u.heat_sur), (5, "Europe/Brussels", 365));
        let t90 = tableau(&d, "90j", &[]).unwrap();
        assert_eq!((t90.total, t90.requetes), (5.0, Some(12.0)), "total = somme de la série (sources exclues retirées)");
        assert_eq!(tableau(&d, "tout", &[]).unwrap().jetons, Some(300.0));
        let j = t90.jours.iter().find(|j| j.jour == "2026-12-04").unwrap();
        assert_eq!((j.jetons, j.requetes, j.total), (200.0, 5.0, 3.0), "jetons et requêtes du jour");
        assert_eq!(t90.fuseau.as_deref(), Some("Europe/Brussels"));
        assert_eq!(t90.echecs, 1, "échecs de relevé comptés par l'API");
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
    fn calendrier_et_carte_d_activite() {
        assert_eq!(jour_moins("2026-12-04", 4).as_deref(), Some("2026-11-30"));
        assert_eq!(jour_moins("2026-03-01", 1).as_deref(), Some("2026-02-28"));
        assert_eq!(jour_moins("2024-03-01", 1).as_deref(), Some("2024-02-29"), "bissextile");
        assert_eq!(jour_moins("2026-01-01", 1).as_deref(), Some("2025-12-31"));
        let heat = vec![("2026-12-04".to_string(), 80.0), ("2026-12-03".to_string(), 20.0), ("2026-11-30".to_string(), 0.0)];
        let cases = cellules_activite(&heat, "2026-12-04", 3); // vendredi 4 déc. = ligne 4
        let auj = cases.iter().find(|c| c.jour == "2026-12-04").unwrap();
        assert_eq!((auj.col, auj.ligne, auj.niveau, auj.connu), (2, 4, 4, true), "dernière colonne, vendredi, niveau max");
        let hier = cases.iter().find(|c| c.jour == "2026-12-03").unwrap();
        assert_eq!((hier.ligne, hier.niveau), (3, 1), "jeudi, quart de l'activité maximale");
        assert!(cases.iter().all(|c| c.jour.as_str() <= "2026-12-04"), "pas de cases dans le futur");
        assert!(cases.iter().filter(|c| c.col == 2).count() == 5, "lundi à vendredi dans la semaine en cours");
        let lundi = cases.iter().find(|c| c.jour == "2026-11-30").unwrap();
        assert!(lundi.connu && lundi.niveau == 0 && lundi.ligne == 0);
        assert!(!cases.iter().find(|c| c.jour == "2026-11-29").unwrap().connu, "jour absent de la série");
        assert!(cellules_activite(&heat, "n'importe quoi", 3).is_empty());
        let mois = mois_de_la_carte(&cellules_activite(&heat, "2026-12-04", 8), true);
        assert!(mois.iter().any(|m| m.1 == "oct.") && mois.iter().any(|m| m.1 == "nov."), "étiquette au premier lundi de chaque mois");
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

    #[test]
    fn plan_de_la_carte_d_activite_par_vue() {
        let heat: Vec<(String, f64)> = vec![("2026-12-03".into(), 30.0), ("2026-12-02".into(), 10.0), ("2026-11-20".into(), 5.0)];
        let cases = cellules_activite(&heat, "2026-12-03", 53);
        let jour = plan_activite(&cases, "jour");
        assert!(!jour.vide && jour.colonnes.is_empty() && jour.legende.is_empty());
        assert!(jour.inconnu, "les jours sans relevé sont signalés");
        let sem = plan_activite(&cases, "semaine");
        assert_eq!(sem.legende, "Each column = 1 week");
        assert_eq!(sem.colonnes.len(), 53);
        assert!((sem.colonnes.iter().sum::<f64>() - 45.0).abs() < 1e-9);
        let cum = plan_activite(&cases, "cumul");
        assert_eq!(cum.legende, "Running total");
        assert!((cum.colonnes[52] - 45.0).abs() < 1e-9, "le cumul finit sur le total");
        assert!(cum.colonnes.windows(2).all(|w| w[0] <= w[1]), "cumul croissant");
        assert!(plan_activite(&cellules_activite(&[], "2026-12-03", 53), "jour").vide, "aucune activité");
    }
}
