//! Jetons conditionnels de la bande de la barre des menus (CodexBar : `MenuBarLayoutConditionalEditor`) :
//! « SI <conditions> ALORS <jetons> SINON <jetons> », évalués sur les fenêtres du fournisseur.
//! Stockage : une chaîne, un conditionnel par ligne, champs séparés par une tabulation.

use crate::carte::Fournisseur;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lien {
    Et,
    Ou,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sens {
    Utilise,
    Restant,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmp {
    Sup,
    Inf,
    SupEgal,
    InfEgal,
}
/// Grandeur testée : fenêtres par rang ou la métrique automatique.
pub const METRIQUES: &[&str] = &["session", "hebdo", "auto", "remise_dans", "rythme"];

#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub lien: Lien,
    pub metrique: String,
    pub sens: Sens,
    pub cmp: Cmp,
    pub seuil: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Conditionnel {
    pub nom: String,
    pub conditions: Vec<Condition>,
    pub alors: Vec<String>,
    pub sinon: Vec<String>,
}

/// Jeton de bande : `cond:<nom>`.
pub fn jeton(nom: &str) -> String {
    format!("cond:{nom}")
}
/// Un nom valide n'est pas vide et ne contient aucun séparateur de stockage.
pub fn nom_valide(nom: &str) -> bool {
    let n = nom.trim();
    !n.is_empty() && !n.contains(['\t', '\n', ';', ',', ':'])
}

fn lien_s(l: Lien) -> &'static str { if l == Lien::Et { "et" } else { "ou" } }
fn sens_s(s: Sens) -> &'static str { if s == Sens::Utilise { "u" } else { "r" } }
fn cmp_s(c: Cmp) -> &'static str { match c { Cmp::Sup => "gt", Cmp::Inf => "lt", Cmp::SupEgal => "ge", Cmp::InfEgal => "le" } }

pub fn encoder(liste: &[Conditionnel]) -> String {
    liste
        .iter()
        .map(|c| {
            let conds: Vec<String> = c.conditions.iter().map(|k| format!("{},{},{},{},{}", lien_s(k.lien), k.metrique, sens_s(k.sens), cmp_s(k.cmp), k.seuil)).collect();
            format!("{}\t{}\t{}\t{}", c.nom, conds.join(";"), c.alors.join(","), c.sinon.join(","))
        })
        .collect::<Vec<_>>()
        .join("\n")
}
pub fn decoder(s: &str) -> Vec<Conditionnel> {
    s.lines()
        .filter_map(|l| {
            let mut ch = l.split('\t');
            let nom = ch.next()?.to_string();
            if !nom_valide(&nom) {
                return None;
            }
            let conditions = ch
                .next()?
                .split(';')
                .filter(|x| !x.is_empty())
                .filter_map(|x| {
                    let f: Vec<&str> = x.split(',').collect();
                    if f.len() != 5 || !METRIQUES.contains(&f[1]) {
                        return None;
                    }
                    Some(Condition {
                        lien: if f[0] == "ou" { Lien::Ou } else { Lien::Et },
                        metrique: f[1].to_string(),
                        sens: if f[2] == "r" { Sens::Restant } else { Sens::Utilise },
                        cmp: match f[3] { "lt" => Cmp::Inf, "ge" => Cmp::SupEgal, "le" => Cmp::InfEgal, _ => Cmp::Sup },
                        seuil: f[4].parse().ok()?,
                    })
                })
                .collect();
            let jetons = |x: Option<&str>| x.unwrap_or("").split(',').filter(|j| !j.is_empty()).map(String::from).collect::<Vec<_>>();
            Some(Conditionnel { nom, conditions, alors: jetons(ch.next()), sinon: jetons(ch.next()) })
        })
        .collect()
}

/// Valeur d'une métrique pour un fournisseur (`None` = donnée absente : la condition est fausse).
fn mesure(m: &str, p: &Fournisseur, now: i64, rang_auto: Option<usize>, sens: Sens) -> Option<f64> {
    let fen = |i: usize| p.fenetres.get(i);
    let pct = |u: f64| if sens == Sens::Utilise { u } else { (100.0 - u).clamp(0.0, 100.0) };
    match m {
        "session" => Some(pct(fen(0)?.utilise)),
        "hebdo" => Some(pct(fen(1)?.utilise)),
        "auto" => Some(pct(fen(rang_auto.unwrap_or(0)).or(fen(0))?.utilise)),
        "remise_dans" => fen(0)?.remise.map(|t| ((t - now) as f64 / 60.0).max(0.0)),
        "rythme" => fen(rang_auto.unwrap_or(0)).or(fen(0))?.ecart,
        _ => None,
    }
}
/// Évaluation de gauche à droite, chaque condition s'accrochant à la précédente par son lien.
pub fn evalue(c: &Conditionnel, p: &Fournisseur, now: i64, rang_auto: Option<usize>) -> bool {
    let mut res: Option<bool> = None;
    for k in &c.conditions {
        let v = mesure(&k.metrique, p, now, rang_auto, k.sens);
        let ok = v.is_some_and(|v| match k.cmp { Cmp::Sup => v > k.seuil, Cmp::Inf => v < k.seuil, Cmp::SupEgal => v >= k.seuil, Cmp::InfEgal => v <= k.seuil });
        res = Some(match (res, k.lien) {
            (None, _) => ok,
            (Some(a), Lien::Et) => a && ok,
            (Some(a), Lien::Ou) => a || ok,
        });
    }
    res.unwrap_or(false)
}
/// Jetons à afficher pour ce fournisseur : « alors » si la condition tient, sinon « sinon ».
pub fn branche<'a>(c: &'a Conditionnel, p: &Fournisseur, now: i64, rang_auto: Option<usize>) -> &'a [String] {
    if evalue(c, p, now, rang_auto) { &c.alors } else { &c.sinon }
}

/// Copie d'un conditionnel : « <nom> (copy) », « <nom> (copy 2) »… (nom libre dans la bibliothèque).
pub fn dupliquer(liste: &[Conditionnel], nom: &str) -> Option<Conditionnel> {
    let src = liste.iter().find(|c| c.nom == nom)?;
    let mut n = 1;
    let mut cand = format!("{nom} (copy)");
    while liste.iter().any(|c| c.nom == cand) {
        n += 1;
        cand = format!("{nom} (copy {n})");
    }
    Some(Conditionnel { nom: cand, ..src.clone() })
}

/// État de l'éditeur : conditionnel en cours d'édition (copie de travail) et sa place dans la bibliothèque.
#[derive(Clone, Debug, PartialEq)]
pub struct Edition {
    /// `Some(i)` = modifie l'entrée i de la bibliothèque, `None` = nouveau.
    pub index: Option<usize>,
    pub brouillon: Conditionnel,
    /// Le nom a été refusé à l'enregistrement (vide, séparateur ou déjà pris).
    pub nom_refuse: bool,
}
impl Edition {
    pub fn nouveau() -> Edition {
        Edition { index: None, nom_refuse: false, brouillon: Conditionnel { nom: String::new(), conditions: vec![Condition { lien: Lien::Et, metrique: "session".into(), sens: Sens::Utilise, cmp: Cmp::SupEgal, seuil: 80.0 }], alors: vec![], sinon: vec![] } }
    }
    pub fn modifier(liste: &[Conditionnel], i: usize) -> Option<Edition> {
        Some(Edition { index: Some(i), nom_refuse: false, brouillon: liste.get(i)?.clone() })
    }
}
impl Edition {
    /// Texte d'état (réglage libre `cond_edition`) : « index|refus », le nom, puis le conditionnel encodé.
    pub fn vers_texte(&self) -> String {
        let idx = self.index.map(|i| i.to_string()).unwrap_or_else(|| "n".into());
        let corps = Conditionnel { nom: "x".into(), ..self.brouillon.clone() };
        format!("{idx}|{}\n{}\n{}", u8::from(self.nom_refuse), self.brouillon.nom.replace(['\n', '\t'], " "), encoder(&[corps]))
    }
    pub fn depuis_texte(s: &str) -> Option<Edition> {
        let mut l = s.splitn(3, '\n');
        let (idx, refus) = l.next()?.split_once('|')?;
        let nom = l.next()?.to_string();
        let mut b = decoder(l.next()?).into_iter().next()?;
        b.nom = nom;
        Some(Edition { index: if idx == "n" { None } else { Some(idx.parse().ok()?) }, nom_refuse: refus == "1", brouillon: b })
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Nom(String),
    AjouterCondition,
    SupprimerCondition(usize),
    /// Bascule ET / OU, métrique suivante, utilisé / restant, comparateur suivant.
    Lien(usize),
    Metrique(usize),
    Sens(usize),
    Cmp(usize),
    Seuil(usize, f64),
    SeuilDelta(usize, f64),
    AjouterAlors(String),
    RetirerAlors(usize),
    AjouterSinon(String),
    RetirerSinon(usize),
}
const MAX_CONDITIONS: usize = 6;
const MAX_JETONS: usize = 6;
pub fn appliquer(e: &mut Edition, a: Action) {
    let b = &mut e.brouillon;
    match a {
        Action::Nom(n) => {
            b.nom = n;
            e.nom_refuse = false;
        }
        Action::AjouterCondition => {
            if b.conditions.len() < MAX_CONDITIONS {
                b.conditions.push(Condition { lien: Lien::Et, metrique: "session".into(), sens: Sens::Utilise, cmp: Cmp::SupEgal, seuil: 80.0 });
            }
        }
        Action::SupprimerCondition(i) => {
            if i < b.conditions.len() {
                b.conditions.remove(i);
            }
        }
        Action::Lien(i) => {
            if let Some(k) = b.conditions.get_mut(i) {
                k.lien = if k.lien == Lien::Et { Lien::Ou } else { Lien::Et };
            }
        }
        Action::Metrique(i) => {
            if let Some(k) = b.conditions.get_mut(i) {
                let n = METRIQUES.iter().position(|m| *m == k.metrique).unwrap_or(0);
                k.metrique = METRIQUES[(n + 1) % METRIQUES.len()].to_string();
            }
        }
        Action::Sens(i) => {
            if let Some(k) = b.conditions.get_mut(i) {
                k.sens = if k.sens == Sens::Utilise { Sens::Restant } else { Sens::Utilise };
            }
        }
        Action::Cmp(i) => {
            if let Some(k) = b.conditions.get_mut(i) {
                k.cmp = match k.cmp { Cmp::SupEgal => Cmp::Sup, Cmp::Sup => Cmp::InfEgal, Cmp::InfEgal => Cmp::Inf, Cmp::Inf => Cmp::SupEgal };
            }
        }
        Action::Seuil(i, v) => {
            if let Some(k) = b.conditions.get_mut(i) {
                k.seuil = v.clamp(0.0, 1000.0);
            }
        }
        Action::SeuilDelta(i, d) => {
            if let Some(k) = b.conditions.get_mut(i) {
                k.seuil = (k.seuil + d).clamp(0.0, 1000.0);
            }
        }
        Action::AjouterAlors(j) => {
            if b.alors.len() < MAX_JETONS && !j.starts_with("cond:") {
                b.alors.push(j);
            }
        }
        Action::RetirerAlors(i) => {
            if i < b.alors.len() {
                b.alors.remove(i);
            }
        }
        Action::AjouterSinon(j) => {
            if b.sinon.len() < MAX_JETONS && !j.starts_with("cond:") {
                b.sinon.push(j);
            }
        }
        Action::RetirerSinon(i) => {
            if i < b.sinon.len() {
                b.sinon.remove(i);
            }
        }
    }
}
/// Enregistre l'édition dans la bibliothèque. Refus (nom vide, avec séparateur ou déjà pris par une
/// autre entrée) : `false` et `nom_refuse` levé. Un renommage répercute le nouveau nom dans la bande.
pub fn enregistrer(e: &mut Edition, liste: &mut Vec<Conditionnel>, bande: &mut [String]) -> bool {
    let nom = e.brouillon.nom.trim().to_string();
    let pris = liste.iter().enumerate().any(|(i, c)| c.nom == nom && Some(i) != e.index);
    if !nom_valide(&nom) || pris {
        e.nom_refuse = true;
        return false;
    }
    e.brouillon.nom = nom.clone();
    match e.index {
        Some(i) if i < liste.len() => {
            let ancien = liste[i].nom.clone();
            liste[i] = e.brouillon.clone();
            for j in bande.iter_mut() {
                if *j == jeton(&ancien) {
                    *j = jeton(&nom);
                }
            }
        }
        _ => liste.push(e.brouillon.clone()),
    }
    true
}
/// Retire une entrée de la bibliothèque et ses jetons de la bande.
pub fn supprimer(liste: &mut Vec<Conditionnel>, bande: &mut Vec<String>, nom: &str) {
    liste.retain(|c| c.nom != nom);
    bande.retain(|j| *j != jeton(nom));
}

// ───────────────────────────── clics de l'éditeur (zones `Zone::Cond(action, indice)`) ─────────────────────────────

pub const C_NOUVEAU: u8 = 0;
pub const C_EDITER: u8 = 1;
pub const C_DUPLIQUER: u8 = 2;
pub const C_RETIRER: u8 = 3;
pub const C_BANDE: u8 = 4;
pub const C_NOM: u8 = 10;
pub const C_AJOUT_COND: u8 = 11;
pub const C_ENREGISTRER: u8 = 12;
pub const C_ANNULER: u8 = 13;
pub const C_SUPP_COND: u8 = 20;
pub const C_LIEN: u8 = 21;
pub const C_METRIQUE: u8 = 22;
pub const C_SENS: u8 = 23;
pub const C_CMP: u8 = 24;
pub const C_SEUIL_MOINS: u8 = 25;
pub const C_SEUIL_PLUS: u8 = 26;
pub const C_SEUIL_SAISIE: u8 = 27;
pub const C_ALORS_RETIRER: u8 = 41;
pub const C_SINON_RETIRER: u8 = 42;
pub const C_ALORS_AJOUT: u8 = 43;
pub const C_SINON_AJOUT: u8 = 44;
pub const PAS_SEUIL: f64 = 5.0;

/// Saisie à demander à l'utilisateur (boîte de dialogue).
#[derive(Clone, Debug, PartialEq)]
pub enum Dialogue {
    Nom(String),
    Seuil(usize, f64),
}
/// Effets d'un clic : nouvelles valeurs de réglages (`None` = inchangé) et saisie éventuelle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sortie {
    pub edition: Option<String>,
    pub conditionnels: Option<String>,
    pub bande: Option<Vec<String>>,
    pub dialogue: Option<Dialogue>,
}
/// `jetons` = identifiants de la palette (ajout dans Alors / Sinon), `bande` = bande courante.
pub fn clic(action: u8, i: usize, edition: Option<Edition>, lib: &[Conditionnel], bande: &[String], jetons: &[&str]) -> Sortie {
    let mut sortie = Sortie::default();
    let mut lib_m = lib.to_vec();
    let mut bande_m = bande.to_vec();
    match action {
        C_NOUVEAU => sortie.edition = Some(Edition::nouveau().vers_texte()),
        C_EDITER => sortie.edition = Edition::modifier(lib, i).map(|e| e.vers_texte()),
        C_DUPLIQUER => {
            if let Some(c) = lib.get(i).and_then(|c| dupliquer(lib, &c.nom)) {
                lib_m.push(c);
                sortie.conditionnels = Some(encoder(&lib_m));
            }
        }
        C_RETIRER => {
            if let Some(nom) = lib.get(i).map(|c| c.nom.clone()) {
                supprimer(&mut lib_m, &mut bande_m, &nom);
                sortie.conditionnels = Some(encoder(&lib_m));
                sortie.bande = Some(bande_m);
                if edition.as_ref().is_some_and(|e| e.index == Some(i)) {
                    sortie.edition = Some(String::new());
                }
            }
        }
        C_BANDE => {
            if let Some(c) = lib.get(i) {
                let j = jeton(&c.nom);
                if !bande.contains(&j) && bande.len() < 12 {
                    bande_m.push(j);
                    sortie.bande = Some(bande_m);
                }
            }
        }
        _ => {
            let Some(mut e) = edition else { return sortie };
            match action {
                C_NOM => sortie.dialogue = Some(Dialogue::Nom(e.brouillon.nom.clone())),
                C_SEUIL_SAISIE => sortie.dialogue = e.brouillon.conditions.get(i).map(|k| Dialogue::Seuil(i, k.seuil)),
                C_AJOUT_COND => appliquer(&mut e, Action::AjouterCondition),
                C_SUPP_COND => appliquer(&mut e, Action::SupprimerCondition(i)),
                C_LIEN => appliquer(&mut e, Action::Lien(i)),
                C_METRIQUE => appliquer(&mut e, Action::Metrique(i)),
                C_SENS => appliquer(&mut e, Action::Sens(i)),
                C_CMP => appliquer(&mut e, Action::Cmp(i)),
                C_SEUIL_MOINS => appliquer(&mut e, Action::SeuilDelta(i, -PAS_SEUIL)),
                C_SEUIL_PLUS => appliquer(&mut e, Action::SeuilDelta(i, PAS_SEUIL)),
                C_ALORS_RETIRER => appliquer(&mut e, Action::RetirerAlors(i)),
                C_SINON_RETIRER => appliquer(&mut e, Action::RetirerSinon(i)),
                C_ALORS_AJOUT => {
                    if let Some(j) = jetons.get(i) {
                        appliquer(&mut e, Action::AjouterAlors((*j).to_string()));
                    }
                }
                C_SINON_AJOUT => {
                    if let Some(j) = jetons.get(i) {
                        appliquer(&mut e, Action::AjouterSinon((*j).to_string()));
                    }
                }
                C_ANNULER => {
                    sortie.edition = Some(String::new());
                    return sortie;
                }
                C_ENREGISTRER => {
                    if enregistrer(&mut e, &mut lib_m, &mut bande_m) {
                        sortie.conditionnels = Some(encoder(&lib_m));
                        sortie.bande = Some(bande_m);
                        sortie.edition = Some(String::new());
                    } else {
                        sortie.edition = Some(e.vers_texte());
                    }
                    return sortie;
                }
                _ => return sortie,
            }
            sortie.edition = Some(e.vers_texte());
        }
    }
    sortie
}
/// Applique la saisie d'une boîte de dialogue à l'édition.
pub fn saisie(d: &Dialogue, texte: &str, e: &mut Edition) {
    match d {
        Dialogue::Nom(_) => appliquer(e, Action::Nom(texte.trim().to_string())),
        Dialogue::Seuil(i, _) => {
            if let Ok(v) = texte.trim().replace(',', ".").parse::<f64>() {
                appliquer(e, Action::Seuil(*i, v));
            }
        }
    }
}
/// Script AppleScript de la boîte de saisie (`osascript -e`), réponse sur la sortie standard.
pub fn script_dialogue(invite: &str, defaut: &str) -> String {
    let echap = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    format!("text returned of (display dialog \"{}\" default answer \"{}\")", echap(invite), echap(defaut))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::carte::Fenetre;

    fn four(session: f64, hebdo: f64) -> Fournisseur {
        let f = |l: &str, u: f64, remise: i64, ecart: f64| Fenetre { libelle: l.into(), utilise: u, remise: Some(remise), duree_s: None, attendu: None, ecart: Some(ecart), tient: None, epuise_s: None };
        Fournisseur { id: "claude".into(), nom: "Claude".into(), fenetres: vec![f("Session", session, 1600, 5.0), f("Weekly", hebdo, 9000, -3.0)], ..Default::default() }
    }
    fn cond(lien: Lien, m: &str, sens: Sens, cmp: Cmp, seuil: f64) -> Condition {
        Condition { lien, metrique: m.into(), sens, cmp, seuil }
    }
    fn modele() -> Conditionnel {
        Conditionnel { nom: "Alerte session".into(), conditions: vec![cond(Lien::Et, "session", Sens::Utilise, Cmp::SupEgal, 80.0)], alors: vec!["session_pct".into(), "remise_dans".into()], sinon: vec!["auto_pct".into()] }
    }

    #[test]
    fn la_condition_choisit_la_branche() {
        let c = modele();
        assert_eq!(branche(&c, &four(85.0, 10.0), 1000, None), ["session_pct", "remise_dans"]);
        assert_eq!(branche(&c, &four(79.0, 10.0), 1000, None), ["auto_pct"]);
        assert_eq!(branche(&c, &four(80.0, 10.0), 1000, None), ["session_pct", "remise_dans"], "≥ inclut le seuil");
        let strict = Conditionnel { conditions: vec![cond(Lien::Et, "session", Sens::Utilise, Cmp::Sup, 80.0)], ..c };
        assert_eq!(branche(&strict, &four(80.0, 10.0), 1000, None), ["auto_pct"], "> exclut le seuil");
    }
    #[test]
    fn sens_restant_et_liens_et_ou() {
        let restant = Conditionnel { conditions: vec![cond(Lien::Et, "session", Sens::Restant, Cmp::InfEgal, 20.0)], ..modele() };
        assert!(evalue(&restant, &four(85.0, 0.0), 0, None), "15 % restant ≤ 20");
        assert!(!evalue(&restant, &four(70.0, 0.0), 0, None));
        let et = Conditionnel { conditions: vec![cond(Lien::Et, "session", Sens::Utilise, Cmp::Sup, 50.0), cond(Lien::Et, "hebdo", Sens::Utilise, Cmp::Sup, 50.0)], ..modele() };
        assert!(evalue(&et, &four(60.0, 60.0), 0, None) && !evalue(&et, &four(60.0, 40.0), 0, None));
        let ou = Conditionnel { conditions: vec![cond(Lien::Et, "session", Sens::Utilise, Cmp::Sup, 50.0), cond(Lien::Ou, "hebdo", Sens::Utilise, Cmp::Sup, 50.0)], ..modele() };
        assert!(evalue(&ou, &four(60.0, 40.0), 0, None) && evalue(&ou, &four(10.0, 60.0), 0, None) && !evalue(&ou, &four(10.0, 10.0), 0, None));
    }
    #[test]
    fn remise_rythme_et_donnee_absente() {
        let r = Conditionnel { conditions: vec![cond(Lien::Et, "remise_dans", Sens::Utilise, Cmp::Inf, 15.0)], ..modele() };
        assert!(evalue(&r, &four(0.0, 0.0), 1000, None), "remise dans 10 min < 15");
        assert!(!evalue(&r, &four(0.0, 0.0), 0, None), "remise dans 26 min");
        let ry = Conditionnel { conditions: vec![cond(Lien::Et, "rythme", Sens::Utilise, Cmp::Sup, 0.0)], ..modele() };
        assert!(evalue(&ry, &four(0.0, 0.0), 0, None), "écart +5");
        assert!(!evalue(&ry, &four(0.0, 0.0), 0, Some(1)), "fenêtre auto = hebdo, écart -3");
        let sans = Fournisseur { fenetres: vec![], ..four(0.0, 0.0) };
        assert!(!evalue(&modele(), &sans, 0, None), "pas de fenêtre : condition fausse");
        assert!(!evalue(&Conditionnel { conditions: vec![], ..modele() }, &four(99.0, 99.0), 0, None), "aucune condition : sinon");
    }
    #[test]
    fn stockage_aller_retour_et_noms() {
        let a = modele();
        let b = Conditionnel { nom: "B".into(), conditions: vec![cond(Lien::Et, "auto", Sens::Restant, Cmp::Inf, 12.5), cond(Lien::Ou, "hebdo", Sens::Utilise, Cmp::SupEgal, 90.0)], alors: vec![], sinon: vec!["nom".into()] };
        let liste = vec![a, b];
        assert_eq!(decoder(&encoder(&liste)), liste);
        assert!(decoder("x\tsession,hebdo\t\t")[0].conditions.is_empty() && decoder("bidon").is_empty() && decoder("a:b\t\t\t").is_empty(), "conditions et noms mal formés ignorés");
        assert!(decoder("A\tet,inconnue,u,gt,1\t\t")[0].conditions.is_empty(), "métrique inconnue ignorée");
        assert!(nom_valide("Session check") && !nom_valide("  ") && !nom_valide("a;b") && !nom_valide("a:b") && !nom_valide("a\tb"));
        assert_eq!(jeton("Session check"), "cond:Session check");
    }
    #[test]
    fn duplication_numerote_les_copies() {
        let mut liste = vec![modele()];
        let c1 = dupliquer(&liste, "Alerte session").unwrap();
        assert_eq!(c1.nom, "Alerte session (copy)");
        assert_eq!(c1.conditions, liste[0].conditions);
        liste.push(c1);
        assert_eq!(dupliquer(&liste, "Alerte session").unwrap().nom, "Alerte session (copy 2)");
        assert!(dupliquer(&liste, "absent").is_none());
    }
    #[test]
    fn editeur_conditions_et_jetons() {
        let mut e = Edition::nouveau();
        assert_eq!(e.brouillon.conditions.len(), 1);
        appliquer(&mut e, Action::AjouterCondition);
        appliquer(&mut e, Action::Lien(1));
        appliquer(&mut e, Action::Metrique(1));
        appliquer(&mut e, Action::Sens(1));
        appliquer(&mut e, Action::Cmp(1));
        appliquer(&mut e, Action::SeuilDelta(1, 5.0));
        let k = &e.brouillon.conditions[1];
        assert_eq!((k.lien, k.metrique.as_str(), k.sens, k.cmp, k.seuil), (Lien::Ou, "hebdo", Sens::Restant, Cmp::Sup, 85.0));
        appliquer(&mut e, Action::Seuil(1, 5000.0));
        assert_eq!(e.brouillon.conditions[1].seuil, 1000.0, "seuil borné");
        appliquer(&mut e, Action::SupprimerCondition(0));
        assert_eq!(e.brouillon.conditions.len(), 1);
        for _ in 0..10 {
            appliquer(&mut e, Action::AjouterCondition);
            appliquer(&mut e, Action::AjouterAlors("nom".into()));
            appliquer(&mut e, Action::AjouterSinon("auto_pct".into()));
        }
        assert_eq!((e.brouillon.conditions.len(), e.brouillon.alors.len(), e.brouillon.sinon.len()), (6, 6, 6), "plafonds");
        appliquer(&mut e, Action::AjouterAlors("cond:X".into()));
        assert_eq!(e.brouillon.alors.len(), 6);
        appliquer(&mut e, Action::RetirerAlors(0));
        appliquer(&mut e, Action::AjouterAlors("cond:X".into()));
        assert!(!e.brouillon.alors.iter().any(|j| j.starts_with("cond:")), "pas de conditionnel imbriqué");
        let mut e2 = Edition::nouveau();
        for m in 1..=METRIQUES.len() {
            appliquer(&mut e2, Action::Metrique(0));
            assert_eq!(e2.brouillon.conditions[0].metrique, METRIQUES[m % METRIQUES.len()], "la métrique boucle");
        }
    }
    #[test]
    fn enregistrer_renommer_dupliquer_supprimer() {
        let mut lib: Vec<Conditionnel> = vec![];
        let mut bande: Vec<String> = vec!["icone".into()];
        let mut e = Edition::nouveau();
        assert!(!enregistrer(&mut e, &mut lib, &mut bande) && e.nom_refuse && lib.is_empty(), "nom vide refusé");
        appliquer(&mut e, Action::Nom("a;b".into()));
        assert!(!enregistrer(&mut e, &mut lib, &mut bande), "séparateur refusé");
        appliquer(&mut e, Action::Nom("  Alerte  ".into()));
        assert!(!e.nom_refuse, "saisie : le refus est levé");
        assert!(enregistrer(&mut e, &mut lib, &mut bande));
        assert_eq!(lib[0].nom, "Alerte", "nom rogné");
        let mut doublon = Edition::nouveau();
        appliquer(&mut doublon, Action::Nom("Alerte".into()));
        assert!(!enregistrer(&mut doublon, &mut lib, &mut bande) && lib.len() == 1, "nom déjà pris");
        bande.push(jeton("Alerte"));
        let mut ed = Edition::modifier(&lib, 0).unwrap();
        appliquer(&mut ed, Action::Nom("Alerte 2".into()));
        assert!(enregistrer(&mut ed, &mut lib, &mut bande));
        assert_eq!((lib[0].nom.as_str(), bande[1].as_str()), ("Alerte 2", "cond:Alerte 2"), "renommage répercuté dans la bande");
        let mut ed = Edition::modifier(&lib, 0).unwrap();
        assert!(enregistrer(&mut ed, &mut lib, &mut bande), "se réenregistrer sous son propre nom");
        let copie = dupliquer(&lib, "Alerte 2").unwrap();
        lib.push(copie);
        assert_eq!(lib.len(), 2);
        supprimer(&mut lib, &mut bande, "Alerte 2");
        assert_eq!((lib.len(), bande.clone()), (1, vec!["icone".to_string()]), "retrait de la bibliothèque ET de la bande");
        assert!(Edition::modifier(&lib, 9).is_none());
    }
    #[test]
    fn etat_de_l_editeur_aller_retour() {
        let mut e = Edition::nouveau();
        appliquer(&mut e, Action::Nom("Mon test".into()));
        appliquer(&mut e, Action::AjouterAlors("nom".into()));
        appliquer(&mut e, Action::AjouterSinon("auto_pct".into()));
        assert_eq!(Edition::depuis_texte(&e.vers_texte()), Some(e.clone()));
        let mut vide = Edition::nouveau();
        vide.nom_refuse = true;
        assert_eq!(Edition::depuis_texte(&vide.vers_texte()), Some(vide), "nom vide et refus conservés");
        let mut m = Edition::modifier(&[modele()], 0).unwrap();
        m.brouillon.nom = "Autre".into();
        assert_eq!(Edition::depuis_texte(&m.vers_texte()).unwrap().index, Some(0));
        assert!(Edition::depuis_texte("").is_none() && Edition::depuis_texte("zz").is_none());
    }
    #[test]
    fn clics_de_l_editeur() {
        let lib = vec![modele()];
        let bande = vec!["icone".to_string()];
        let jetons = ["nom", "session_pct", "auto_pct"];
        let s = clic(C_NOUVEAU, 0, None, &lib, &bande, &jetons);
        let e = Edition::depuis_texte(&s.edition.unwrap()).unwrap();
        assert_eq!((e.index, e.brouillon.conditions.len()), (None, 1));
        // Édition d'une entrée, puis changement de condition et d'ALORS.
        let e = Edition::depuis_texte(&clic(C_EDITER, 0, None, &lib, &bande, &jetons).edition.unwrap()).unwrap();
        assert_eq!(e.brouillon.nom, "Alerte session");
        let e = Edition::depuis_texte(&clic(C_SEUIL_PLUS, 0, Some(e), &lib, &bande, &jetons).edition.unwrap()).unwrap();
        assert_eq!(e.brouillon.conditions[0].seuil, 85.0);
        let e = Edition::depuis_texte(&clic(C_ALORS_AJOUT, 2, Some(e), &lib, &bande, &jetons).edition.unwrap()).unwrap();
        assert_eq!(e.brouillon.alors.last().map(String::as_str), Some("auto_pct"));
        let s = clic(C_ENREGISTRER, 0, Some(e), &lib, &bande, &jetons);
        assert_eq!(s.edition.as_deref(), Some(""), "édition refermée");
        assert_eq!(decoder(&s.conditionnels.unwrap())[0].conditions[0].seuil, 85.0);
        // Enregistrement refusé : l'édition reste ouverte avec le refus.
        let mut vide = Edition::nouveau();
        vide.brouillon.nom = String::new();
        let s = clic(C_ENREGISTRER, 0, Some(vide), &lib, &bande, &jetons);
        assert!(s.conditionnels.is_none() && Edition::depuis_texte(&s.edition.unwrap()).unwrap().nom_refuse);
        // Bibliothèque : dupliquer, mettre dans la bande (une fois), retirer (bande aussi).
        let s = clic(C_DUPLIQUER, 0, None, &lib, &bande, &jetons);
        assert_eq!(decoder(&s.conditionnels.unwrap()).len(), 2);
        let s = clic(C_BANDE, 0, None, &lib, &bande, &jetons);
        assert_eq!(s.bande, Some(vec!["icone".to_string(), "cond:Alerte session".to_string()]));
        let deja = vec!["cond:Alerte session".to_string()];
        assert!(clic(C_BANDE, 0, None, &lib, &deja, &jetons).bande.is_none(), "pas de doublon dans la bande");
        let s = clic(C_RETIRER, 0, Edition::modifier(&lib, 0), &lib, &deja, &jetons);
        assert_eq!((s.conditionnels.as_deref(), s.bande, s.edition.as_deref()), (Some(""), Some(vec![]), Some("")));
        // Annuler, saisie par dialogue, clic sans édition ouverte.
        assert_eq!(clic(C_ANNULER, 0, Some(Edition::nouveau()), &lib, &bande, &jetons).edition.as_deref(), Some(""));
        assert_eq!(clic(C_NOM, 0, Some(Edition::nouveau()), &lib, &bande, &jetons).dialogue, Some(Dialogue::Nom(String::new())));
        assert_eq!(clic(C_SEUIL_SAISIE, 0, Edition::modifier(&lib, 0), &lib, &bande, &jetons).dialogue, Some(Dialogue::Seuil(0, 80.0)));
        assert_eq!(clic(C_LIEN, 0, None, &lib, &bande, &jetons), Sortie::default());
        let mut e = Edition::nouveau();
        saisie(&Dialogue::Nom(String::new()), "  Mon nom ", &mut e);
        saisie(&Dialogue::Seuil(0, 0.0), "42,5", &mut e);
        saisie(&Dialogue::Seuil(0, 0.0), "pas un nombre", &mut e);
        assert_eq!((e.brouillon.nom.as_str(), e.brouillon.conditions[0].seuil), ("Mon nom", 42.5));
        assert_eq!(script_dialogue("Nom \"x\"", "a\\b"), "text returned of (display dialog \"Nom \\\"x\\\"\" default answer \"a\\\\b\")");
    }
}
