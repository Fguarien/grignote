//! Notifications de quota (volet « Notifications » des Réglages), en logique pure : à partir de
//! l'état précédent (par fenêtre) et des données du tour, la liste des notifications à émettre.
//! Premier relevé d'une fenêtre : on enregistre, on ne notifie pas (pas de rafale au démarrage).
//! Émission : `osascript` (`display notification`), dans `mac.rs`.
use crate::carte::{duree, Donnees};
use crate::reglages::{Lang, Surcharge, Valeurs};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Notif {
    pub titre: String,
    pub texte: String,
}
/// État mémorisé : clé → valeur texte. Persisté tel quel (une ligne `clé=valeur` par entrée).
pub type Etat = HashMap<String, String>;

pub fn serialiser(e: &Etat) -> String {
    let mut v: Vec<String> = e.iter().map(|(k, x)| format!("{k}={x}")).collect();
    v.sort();
    v.join("\n")
}
pub fn deserialiser(s: &str) -> Etat {
    s.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn m(fr: &str, en: &str, l: Lang) -> String {
    if l == Lang::Fr { fr.to_string() } else { en.to_string() }
}
fn nom_fenetre(i: usize, l: Lang) -> String {
    match (i, l) {
        (0, Lang::Fr) => "session".into(),
        (0, Lang::En) => "session".into(),
        (1, Lang::Fr) => "hebdomadaire".into(),
        (1, Lang::En) => "weekly".into(),
        (n, _) => format!("#{n}"),
    }
}
/// Niveau d'une part restante : 0 = rien, 1 = avertissement, 2 = critique, 3 = épuisé.
pub fn niveau(restant: f64, avert: f64, crit: f64) -> u8 {
    if restant <= 0.0 {
        3
    } else if restant <= crit {
        2
    } else if restant <= avert {
        1
    } else {
        0
    }
}
const MOTS_IDENTIFIANTS: &[&str] = &["login", "log in", "sign in", "signin", "auth", "session", "expir", "identif", "connexion", "cookie", "401", "403", "token", "jeton"];
pub fn erreur_d_identifiants(e: &str) -> bool {
    let b = e.to_lowercase();
    MOTS_IDENTIFIANTS.iter().any(|m| b.contains(m))
}

pub fn evenements(d: &Donnees, v: &Valeurs, surcharges: &[Surcharge], now: i64, etat: &mut Etat, l: Lang) -> Vec<Notif> {
    let mut out = vec![];
    let glob = crate::reglages::seuils(v);
    for p in &d.fournisseurs {
        // Identifiants : une seule fois par apparition de l'erreur.
        let cle = format!("{}:err", p.id);
        let en_erreur = p.erreur.as_deref().map(erreur_d_identifiants).unwrap_or(false);
        let avant = etat.insert(cle, if en_erreur { "1" } else { "0" }.into());
        if v.bool("notif_identifiants") && en_erreur && avant.as_deref() == Some("0") {
            out.push(Notif { titre: p.nom.clone(), texte: m("Reconnexion nécessaire.", "Sign-in needed again.", l) });
        }
        for (i, w) in p.fenetres.iter().enumerate() {
            let restant = (100.0 - w.utilise).clamp(0.0, 100.0);
            let cle = format!("{}:{i}", p.id);
            let prec = etat.get(&cle).cloned();
            let (niv_prec, remise_prec, rythme_prec, avant_prec) = match &prec {
                Some(s) => {
                    let mut it = s.split('|');
                    (
                        it.next().and_then(|x| x.parse::<u8>().ok()),
                        it.next().and_then(|x| x.parse::<i64>().ok()),
                        it.next().map(|x| x == "1"),
                        it.next().and_then(|x| x.parse::<i64>().ok()),
                    )
                }
                None => (None, None, None, None),
            };
            let seuil = crate::reglages::seuil_fenetre(glob, surcharges, &p.id, &w.libelle, i);
            let (avert, crit) = seuil.unwrap_or((0.0, 0.0));
            let niv = niveau(restant, avert, crit);
            let niv_effectif = if seuil.is_none() && niv < 3 { 0 } else { niv };
            let fen = nom_fenetre(i, l);
            if let Some(np) = niv_prec {
                // Épuisé (session) et rétabli.
                if v.bool("notif_epuise") && i == 0 {
                    if niv == 3 && np != 3 {
                        out.push(Notif { titre: p.nom.clone(), texte: m("Quota de session épuisé.", "Session quota depleted.", l) });
                    } else if np == 3 && niv != 3 {
                        out.push(Notif { titre: p.nom.clone(), texte: m("Quota de session rétabli.", "Session quota restored.", l) });
                    }
                }
                if v.bool("notif_seuils") && niv_effectif > np && niv_effectif < 3 {
                    let t = if niv_effectif == 2 { m("critique", "critical", l) } else { m("avertissement", "warning", l) };
                    out.push(Notif { titre: p.nom.clone(), texte: format!("{} {} : {} % {} ({t})", m("Fenêtre", "Window", l), fen, restant.round() as i64, m("restant", "left", l)) });
                }
            }
            // Rythme : passage à « ne tient pas jusqu'à la remise ».
            let tient = w.tient.unwrap_or(true);
            if v.bool("notif_rythme") && rythme_prec == Some(true) && !tient {
                let fin = w.epuise_s.map(|s| format!(" ({} {})", m("épuisé dans", "runs out in", l), duree(s))).unwrap_or_default();
                out.push(Notif { titre: p.nom.clone(), texte: format!("{} {}{fin}", m("Rythme trop rapide, fenêtre", "Pace too fast, window", l), fen) });
            }
            // Remise à zéro : l'échéance a avancé.
            // Confettis (variante Grignote : 🎉 dans le titre) selon « session / hebdomadaire / les deux ».
            let fete = match v.texte("confettis").as_str() {
                "session" => i == 0,
                "weekly" => crate::carte::est_hebdo(&w.libelle),
                "both" => true,
                _ => false,
            };
            if v.bool("notif_remise") || fete {
                if let (Some(avant), Some(apres)) = (remise_prec, w.remise) {
                    if apres > avant && avant <= now {
                        let titre = if fete { format!("🎉 {}", p.nom) } else { p.nom.clone() };
                        out.push(Notif { titre, texte: format!("{} {} {}", m("Limite", "Limit", l), fen, m("réinitialisée.", "reset.", l)) });
                    }
                }
            }
            // Avant la remise hebdomadaire, quota presque intact : une fois par échéance.
            let mut marque_avant = avant_prec;
            if v.bool("notif_avant_remise") && i == 1 {
                if let Some(rem) = w.remise {
                    if rem - now > 0 && rem - now <= 86400 && w.utilise < 10.0 && marque_avant != Some(rem) {
                        out.push(Notif { titre: p.nom.clone(), texte: format!("{} {} ({} % {})", m("Remise hebdomadaire dans", "Weekly reset in", l), duree((rem - now) as f64), restant.round() as i64, m("encore disponible", "still unused", l)) });
                        marque_avant = Some(rem);
                    }
                }
            }
            etat.insert(cle, format!("{niv}|{}|{}|{}", w.remise.unwrap_or(0), if tient { 1 } else { 0 }, marque_avant.unwrap_or(0)));
        }
        // Crédits de remise : rappels à 1 jour et 1 heure de l'échéance.
        if let Some((_, echeances)) = p.credits.as_ref().filter(|_| v.bool("notif_credits")) {
            for t in echeances {
                let reste = t - now;
                for (palier, nom) in [(3600, "1h"), (86400, "1j")] {
                    let cle = format!("{}:cr:{t}:{nom}", p.id);
                    if reste > 0 && reste <= palier && !etat.contains_key(&cle) {
                        etat.insert(cle, "1".into());
                        out.push(Notif { titre: p.nom.clone(), texte: format!("{} {}", m("Crédit de remise : expiration dans", "Reset credit expires in", l), duree(reste as f64)) });
                        break;
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::carte::{Fenetre, Fournisseur};
    use crate::reglages::{ecrire, Valeurs};

    fn donnees(utilise: f64, remise: i64) -> Donnees {
        Donnees {
            fournisseurs: vec![Fournisseur {
                id: "claude".into(),
                nom: "Claude".into(),
                fenetres: vec![Fenetre { libelle: "Session".into(), utilise, remise: Some(remise), duree_s: None, attendu: None, ecart: None, tient: Some(true), epuise_s: None }],
                ..Default::default()
            }],
            ..Default::default()
        }
    }
    fn vals(actifs: &[&str]) -> Valeurs {
        let mut m: HashMap<String, String> = HashMap::new();
        for a in actifs {
            assert!(ecrire(&mut m, a, "1"));
        }
        Valeurs::charge(&m)
    }

    #[test]
    fn niveaux() {
        assert_eq!(niveau(80.0, 50.0, 20.0), 0);
        assert_eq!(niveau(50.0, 50.0, 20.0), 1);
        assert_eq!(niveau(20.0, 50.0, 20.0), 2);
        assert_eq!(niveau(0.0, 50.0, 20.0), 3);
    }
    #[test]
    fn premier_releve_ne_notifie_pas_puis_seuil_franchi() {
        let v = vals(&["notif_seuils"]);
        let mut e = Etat::new();
        assert!(evenements(&donnees(10.0, 5000), &v, &[], 1000, &mut e, Lang::Fr).is_empty(), "premier relevé : silence");
        assert!(evenements(&donnees(20.0, 5000), &v, &[], 1060, &mut e, Lang::Fr).is_empty());
        let n = evenements(&donnees(55.0, 5000), &v, &[], 1120, &mut e, Lang::Fr);
        assert_eq!(n.len(), 1, "{n:?}");
        assert!(n[0].texte.contains("45 % restant") && n[0].texte.contains("avertissement"), "{n:?}");
        assert!(evenements(&donnees(56.0, 5000), &v, &[], 1180, &mut e, Lang::Fr).is_empty(), "pas de répétition au même niveau");
        let n = evenements(&donnees(85.0, 5000), &v, &[], 1240, &mut e, Lang::En);
        assert!(n[0].texte.contains("critical"), "{n:?}");
    }
    #[test]
    fn seuils_propres_a_une_fenetre_et_heritage() {
        use crate::reglages::{Alerte, Surcharge};
        let v = vals(&["notif_seuils"]); // global : avertissement 50 %, critique 20 %
        let perso = |m: Alerte| vec![Surcharge { id: "claude".into(), fenetre: "Session".into(), mode: m }];
        let joue = |s: &[Surcharge], apres: f64| {
            let mut e = Etat::new();
            evenements(&donnees(10.0, 5000), &v, s, 1000, &mut e, Lang::Fr);
            evenements(&donnees(apres, 5000), &v, s, 1060, &mut e, Lang::Fr)
        };
        // 65 % utilisé = 35 % restant : franchit 50 (global) mais pas un seuil propre à 30.
        assert_eq!(joue(&[], 65.0).len(), 1, "hérite du global");
        assert!(joue(&perso(Alerte::Perso(30.0, 10.0)), 65.0).is_empty(), "seuil propre plus bas : pas d'alerte");
        assert_eq!(joue(&perso(Alerte::Perso(40.0, 10.0)), 65.0).len(), 1, "seuil propre à 40 : franchi");
        assert!(joue(&perso(Alerte::Off), 65.0).is_empty(), "éteint pour cette fenêtre");
        assert_eq!(joue(&perso(Alerte::Global), 65.0).len(), 1);
    }
    #[test]
    fn rien_si_reglage_eteint() {
        let v = vals(&[]);
        let mut e = Etat::new();
        evenements(&donnees(10.0, 5000), &v, &[], 1000, &mut e, Lang::Fr);
        assert!(evenements(&donnees(99.0, 5000), &v, &[], 1060, &mut e, Lang::Fr).is_empty());
    }
    #[test]
    fn epuise_retabli_et_remise() {
        let v = vals(&["notif_epuise", "notif_remise"]);
        let mut e = Etat::new();
        evenements(&donnees(50.0, 1100), &v, &[], 1000, &mut e, Lang::Fr);
        let n = evenements(&donnees(100.0, 1100), &v, &[], 1060, &mut e, Lang::Fr);
        assert_eq!(n.len(), 1);
        assert!(n[0].texte.contains("épuisé"));
        let n = evenements(&donnees(2.0, 20000), &v, &[], 1200, &mut e, Lang::Fr);
        let textes: Vec<&str> = n.iter().map(|x| x.texte.as_str()).collect();
        assert!(textes.iter().any(|t| t.contains("rétabli")) && textes.iter().any(|t| t.contains("réinitialisée")), "{textes:?}");
    }
    #[test]
    fn identifiants_une_fois() {
        let v = vals(&["notif_identifiants"]);
        let mut e = Etat::new();
        let mut d = donnees(10.0, 5000);
        evenements(&d, &v, &[], 1000, &mut e, Lang::Fr);
        d.fournisseurs[0].erreur = Some("Session expired, please sign in".into());
        assert_eq!(evenements(&d, &v, &[], 1060, &mut e, Lang::Fr).len(), 1);
        assert!(evenements(&d, &v, &[], 1120, &mut e, Lang::Fr).is_empty());
        assert!(erreur_d_identifiants("HTTP 401") && !erreur_d_identifiants("timeout"));
    }
    #[test]
    fn credits_un_jour_puis_une_heure() {
        let v = vals(&["notif_credits"]);
        let mut e = Etat::new();
        let mut d = donnees(10.0, 5000);
        d.fournisseurs[0].credits = Some((1, vec![100_000]));
        assert!(evenements(&d, &v, &[], 0, &mut e, Lang::Fr).is_empty(), "plus d'un jour : rien");
        assert_eq!(evenements(&d, &v, &[], 100_000 - 80_000, &mut e, Lang::Fr).len(), 1, "à moins d'un jour");
        assert!(evenements(&d, &v, &[], 100_000 - 79_000, &mut e, Lang::Fr).is_empty(), "une fois");
        assert_eq!(evenements(&d, &v, &[], 100_000 - 3_000, &mut e, Lang::Fr).len(), 1, "à moins d'une heure");
    }
    #[test]
    fn confettis_selon_la_fenetre() {
        let mut d = donnees(10.0, 1100);
        d.fournisseurs[0].fenetres.push(Fenetre { libelle: "Weekly".into(), utilise: 10.0, remise: Some(1100), duree_s: None, attendu: None, ecart: None, tient: Some(true), epuise_s: None });
        let mut apres = d.clone();
        for f in &mut apres.fournisseurs[0].fenetres {
            f.remise = Some(20_000);
        }
        let essai = |reglages: &[(&str, &str)]| {
            let m: HashMap<String, String> = reglages.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            let v = Valeurs::charge(&m);
            let mut e = Etat::new();
            evenements(&d, &v, &[], 1000, &mut e, Lang::Fr);
            evenements(&apres, &v, &[], 1200, &mut e, Lang::Fr).iter().map(|n| n.titre.clone()).collect::<Vec<_>>()
        };
        assert!(essai(&[("notif_remise", "0")]).is_empty(), "rien sans notif de remise ni confettis");
        assert_eq!(essai(&[("notif_remise", "1")]), vec!["Claude", "Claude"], "sans confettis : titres simples");
        assert_eq!(essai(&[("notif_remise", "0"), ("confettis", "session")]), vec!["🎉 Claude"], "session seule, même sans notif de remise");
        assert_eq!(essai(&[("notif_remise", "0"), ("confettis", "weekly")]), vec!["🎉 Claude"]);
        assert_eq!(essai(&[("notif_remise", "0"), ("confettis", "both")]).len(), 2);
        assert_eq!(essai(&[("notif_remise", "1"), ("confettis", "session")]), vec!["🎉 Claude", "Claude"]);
    }
    #[test]
    fn rythme_notifie_au_passage_a_ne_tient_pas() {
        let mut d = donnees(10.0, 5000);
        for actif in [false, true] {
            let v = vals(if actif { &["notif_rythme"] } else { &[] });
            let mut e = Etat::new();
            evenements(&d, &v, &[], 1000, &mut e, Lang::Fr);
            d.fournisseurs[0].fenetres[0].tient = Some(false);
            let n = evenements(&d, &v, &[], 1060, &mut e, Lang::Fr);
            assert_eq!(n.iter().filter(|x| x.texte.contains("Rythme")).count(), usize::from(actif), "notif_rythme={actif}");
            d.fournisseurs[0].fenetres[0].tient = Some(true);
        }
    }
    #[test]
    fn avant_remise_hebdo_une_fois_par_echeance() {
        let mut d = donnees(5.0, 100_000);
        d.fournisseurs[0].fenetres.push(Fenetre { libelle: "Weekly".into(), utilise: 5.0, remise: Some(100_000), duree_s: None, attendu: None, ecart: None, tient: Some(true), epuise_s: None });
        let now = 100_000 - 3_600;
        let mut e = Etat::new();
        assert!(evenements(&d, &vals(&[]), &[], now, &mut e, Lang::Fr).is_empty(), "réglage éteint");
        let v = vals(&["notif_avant_remise"]);
        let mut e = Etat::new();
        assert_eq!(evenements(&d, &v, &[], now, &mut e, Lang::Fr).iter().filter(|x| x.texte.contains("hebdomadaire")).count(), 1);
        assert!(evenements(&d, &v, &[], now + 60, &mut e, Lang::Fr).iter().all(|x| !x.texte.contains("hebdomadaire")), "une seule fois");
    }
    #[test]
    fn etat_aller_retour() {
        let mut e = Etat::new();
        e.insert("claude:0".into(), "1|5000|1|0".into());
        assert_eq!(deserialiser(&serialiser(&e)), e);
    }
}
