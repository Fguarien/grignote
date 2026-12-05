//! Effets des réglages côté Mac, séparés de leur application AppKit pour être prouvés par des tests :
//! `mac.rs` ne fait qu'appliquer ces plans (titre de la barre, scripts de notification, ouverture du
//! menu, visibilité du coût, liens, survol, jour choisi du graphique).
use crate::alertes::Notif;
use crate::reglages::Valeurs;

/// Ce que fait l'ouverture du menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanOuverture {
    /// Revenir sur l'Aperçu (réglage « rouvrir_apercu »).
    pub apercu: bool,
    /// Relancer un relevé (« rafraichir_ouverture »).
    pub rafraichir: bool,
}
pub fn plan_ouverture(v: &Valeurs) -> PlanOuverture {
    PlanOuverture { apercu: v.bool("rouvrir_apercu"), rafraichir: v.bool("rafraichir_ouverture") }
}

/// Scripts `osascript` d'une notification : la bannière (avec son si demandé), puis la boîte de dialogue
/// à l'écran si demandée.
pub fn scripts_notification(n: &Notif, son: bool, alerte: bool) -> Vec<String> {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut bandeau = format!("display notification \"{}\" with title \"{}\"", esc(&n.texte), esc(&n.titre));
    if son {
        bandeau.push_str(" sound name \"Glass\"");
    }
    let mut v = vec![bandeau];
    if alerte {
        v.push(format!("display dialog \"{}\" with title \"{}\" buttons {{\"OK\"}} default button 1 giving up after 12", esc(&n.texte), esc(&n.titre)));
    }
    v
}

/// Position de l'image du bouton de barre (valeurs NSCellImagePosition) et titre.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanBarre {
    pub position: isize,
    pub titre: String,
    /// `Some(true)` = rouge (déficit), `Some(false)` = vert ; `None` = couleur normale.
    pub couleur_rythme: Option<bool>,
    /// Icône teintée aux couleurs du fournisseur.
    pub colore: bool,
    pub contraste: bool,
    /// Corps du titre (petite 11, normale 13, grande 15) et chiffres à chasse fixe.
    pub taille: f64,
    pub chiffres_mono: bool,
}
/// `bande` = (icône dans la bande ?, texte, déficit ?) ; `teinte` = le fournisseur de l'icône a une couleur.
pub fn plan_barre(v: &Valeurs, bande: Option<&(bool, String, Option<bool>)>, teinte: bool) -> PlanBarre {
    let mut p = PlanBarre { position: 1, titre: String::new(), couleur_rythme: None, colore: v.bool("barre_couleur_fournisseur") && teinte, contraste: v.bool("barre_contraste"), taille: match v.texte("barre_taille").as_str() { "petite" => 11.0, "grande" => 15.0, _ => 13.0 }, chiffres_mono: v.bool("barre_chiffres_mono") };
    if v.texte("barre_style") == "icone_pct" {
        if let Some((avec_icone, texte, deficit)) = bande {
            p.titre = texte.clone();
            p.position = match (avec_icone, texte.is_empty()) {
                (true, false) => 2, // image à gauche du titre
                (false, false) => 0, // titre seul
                _ => 1,
            };
            if v.bool("barre_rythme_couleur") {
                p.couleur_rythme = *deficit;
            }
        }
    }
    p
}

/// Icônes de la barre des menus (CodexBar `updateVisibility` / `shouldMergeIcons`) : une icône unique
/// (`None`, avec sélecteur) si « Fusionner les icônes » est actif ET qu'au moins deux fournisseurs sont
/// activés ; sinon un NSStatusItem par fournisseur activé (`Some(id)`), ou une icône unique sans
/// fournisseur activé.
pub fn plan_items(fusion: bool, actifs: &[String]) -> Vec<Option<String>> {
    if actifs.is_empty() || (fusion && actifs.len() > 1) {
        return vec![None];
    }
    actifs.iter().map(|id| Some(id.clone())).collect()
}

/// Ligne « Coût » du menu : visible si le suivi est actif et qu'un fournisseur est choisi ; avec ou sans sous-menu.
pub fn plan_cout(suivi: bool, sous_menu: bool, fiche: bool) -> (bool, bool) {
    let visible = suivi && fiche;
    (visible, visible && sous_menu)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ActionLien {
    Quitter,
    Actualiser,
}
pub fn action_lien(id: u16) -> Option<ActionLien> {
    match id {
        crate::reglages::L_QUITTER => Some(ActionLien::Quitter),
        crate::reglages::L_ACTUALISER => Some(ActionLien::Actualiser),
        _ => None,
    }
}

/// Fuseau par défaut des statistiques et fuseaux admis par `/api/barre?fuseau=` (réponse 400 `pris_en_charge`).
pub const FUSEAU_DEFAUT: &str = "Europe/Brussels";
pub const FUSEAUX: &[&str] = &["UTC", "Etc/UTC", "GMT", "Europe/Brussels", "Europe/Paris", "Europe/Berlin", "Europe/Amsterdam", "Europe/Madrid", "Europe/Rome", "Europe/Zurich", "Europe/Vienna", "Europe/Luxembourg", "Europe/Stockholm", "Europe/Oslo", "Europe/Copenhagen", "Europe/Warsaw", "Europe/Prague", "Europe/London", "Europe/Dublin", "Europe/Lisbon", "Europe/Athens", "Europe/Helsinki", "Europe/Kyiv", "Europe/Moscow", "Europe/Istanbul", "America/New_York", "America/Toronto", "America/Chicago", "America/Denver", "America/Los_Angeles", "America/Vancouver", "America/Phoenix", "America/Sao_Paulo", "America/Argentina/Buenos_Aires", "America/Mexico_City", "Asia/Tokyo", "Asia/Seoul", "Asia/Shanghai", "Asia/Hong_Kong", "Asia/Singapore", "Asia/Kolkata", "Asia/Dubai", "Asia/Bangkok", "Australia/Sydney", "Australia/Melbourne", "Australia/Brisbane", "Pacific/Auckland", "Africa/Johannesburg", "Africa/Cairo"];
/// Fuseau du Mac d'après la cible de `/etc/localtime` (« …/zoneinfo/Europe/Paris ») ; `None` s'il n'est pas admis par l'API.
pub fn fuseau_systeme(cible: &str) -> Option<String> {
    let z = cible.trim().rsplit_once("zoneinfo/")?.1;
    FUSEAUX.contains(&z).then(|| z.to_string())
}
/// Fuseau demandé : celui du réglage s'il est admis, sinon le défaut.
pub fn fuseau_choisi(reglage: &str) -> String {
    if FUSEAUX.contains(&reglage) { reglage.to_string() } else { FUSEAU_DEFAUT.to_string() }
}
/// URL de `/api/barre` : `?fuseau=` seulement pour un fuseau admis différent du défaut.
pub fn url_barre(base: &str, reglage: &str) -> String {
    let f = fuseau_choisi(reglage);
    if f == FUSEAU_DEFAUT { format!("{base}/api/barre") } else { format!("{base}/api/barre?fuseau={f}") }
}

/// Une zone réagit-elle au survol ? (réglage « survol_cartes » et zones qui s'allument.)
pub fn survolable(survol: bool, z: &crate::carte::Zone) -> bool {
    use crate::carte::Zone;
    survol && matches!(z, Zone::Fournisseur(_) | Zone::Apercu | Zone::Partager | Zone::Tableau)
}

/// « Surprise me » : l'icône de barre cligne parfois. Rend `Some(n)` = nombre de clignements à jouer
/// au battement de la minute `minute` (aucun si désactivé, ~1 minute sur 4 sinon).
pub fn surprise(actif: bool, minute: i64) -> Option<u8> {
    if !actif {
        return None;
    }
    let h = (minute as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 60; // 0..16
    (h < 4).then_some(1 + (h % 2) as u8)
}

/// Jour choisi dans le graphique des dépenses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EvJour {
    Choisir(usize),
    Voisin(i64),
    Effacer,
}
pub fn reduire_jour(cur: Option<usize>, n: usize, e: EvJour) -> Option<usize> {
    match e {
        EvJour::Choisir(i) => if n > 0 { Some(i.min(n - 1)) } else { None },
        EvJour::Voisin(d) => Some(crate::tableau::jour_voisin(cur, n, d)),
        EvJour::Effacer => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::carte::Zone;
    use std::collections::HashMap;

    fn vals(paires: &[(&str, &str)]) -> Valeurs {
        let m: HashMap<String, String> = paires.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Valeurs::charge(&m)
    }
    fn notif() -> Notif {
        Notif { titre: "Claude".into(), texte: "Quota \"bas\"".into() }
    }

    #[test]
    fn icones_fusionnees_ou_une_par_fournisseur() {
        let ids = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let trois = ids(&["claude", "codex", "ovh"]);
        // Fusion (défaut) et au moins deux fournisseurs : un seul item, avec sélecteur.
        let fusion = vals(&[]).bool("fusionner_icones");
        assert!(fusion, "fusion par défaut");
        assert_eq!(plan_items(fusion, &trois), vec![None]);
        // Non fusionné : un item par fournisseur activé, dans l'ordre, chacun lié à son fournisseur.
        let non = vals(&[("fusionner_icones", "0")]).bool("fusionner_icones");
        assert!(!non);
        let p = plan_items(non, &trois);
        assert_eq!(p.len(), 3);
        assert_eq!(p, vec![Some("claude".to_string()), Some("codex".to_string()), Some("ovh".to_string())]);
        // Un seul fournisseur activé : item propre à ce fournisseur, quel que soit le réglage.
        assert_eq!(plan_items(true, &ids(&["claude"])), vec![Some("claude".to_string())]);
        // Aucun fournisseur activé : une icône de repli, dans les deux modes.
        assert_eq!(plan_items(true, &[]), vec![None]);
        assert_eq!(plan_items(false, &[]), vec![None]);
        // Le nombre d'items créés suit le réglage.
        assert_eq!(plan_items(true, &trois).len(), 1);
        assert_eq!(plan_items(false, &trois).len(), 3);
    }

    #[test]
    fn ouverture_suit_les_deux_reglages() {
        let defaut = plan_ouverture(&vals(&[]));
        let a = plan_ouverture(&vals(&[("rafraichir_ouverture", if defaut.rafraichir { "0" } else { "1" })]));
        assert_ne!(a.rafraichir, defaut.rafraichir, "rafraichir_ouverture change le plan");
        assert_eq!(a.apercu, defaut.apercu);
        let b = plan_ouverture(&vals(&[("rouvrir_apercu", if defaut.apercu { "0" } else { "1" })]));
        assert_ne!(b.apercu, defaut.apercu, "rouvrir_apercu change le plan");
        assert_eq!(b.rafraichir, defaut.rafraichir);
    }
    #[test]
    fn son_et_alerte_changent_les_scripts() {
        let rien = scripts_notification(&notif(), false, false);
        assert_eq!(rien.len(), 1);
        assert!(!rien[0].contains("sound name"));
        let son = scripts_notification(&notif(), true, false);
        assert!(son[0].contains("sound name \"Glass\""), "le son s'ajoute à la bannière");
        let alerte = scripts_notification(&notif(), false, true);
        assert_eq!(alerte.len(), 2, "l'alerte ajoute une boîte de dialogue");
        assert!(alerte[1].contains("display dialog") && alerte[1].contains("giving up after 12"));
        assert!(rien[0].contains("Quota \\\"bas\\\""), "guillemets échappés");
        // Ces drapeaux sont ceux des réglages du catalogue.
        assert!(crate::reglages::DEFS.iter().any(|d| d.cle == "notif_son") && crate::reglages::DEFS.iter().any(|d| d.cle == "notif_texte"));
    }
    #[test]
    fn style_de_barre_et_couleurs() {
        let bande = (true, "76%".to_string(), Some(true));
        let icone = plan_barre(&vals(&[("barre_style", "barres")]), Some(&bande), true);
        assert_eq!((icone.position, icone.titre.as_str()), (1, ""), "icône seule : pas de titre");
        let pct = plan_barre(&vals(&[("barre_style", "icone_pct")]), Some(&bande), true);
        assert_eq!((pct.position, pct.titre.as_str()), (2, "76%"), "icône + pourcentage");
        let seul = plan_barre(&vals(&[("barre_style", "icone_pct")]), Some(&(false, "76%".into(), None)), true);
        assert_eq!(seul.position, 0, "texte seul");
        assert_eq!(plan_barre(&vals(&[("barre_style", "icone_pct")]), Some(&(true, String::new(), None)), true).position, 1);
        let sans_couleur = plan_barre(&vals(&[("barre_style", "icone_pct"), ("barre_rythme_couleur", "0")]), Some(&bande), true);
        assert_eq!(sans_couleur.couleur_rythme, None, "couleur de rythme éteinte");
        let rythme = plan_barre(&vals(&[("barre_style", "icone_pct"), ("barre_rythme_couleur", "1")]), Some(&bande), true);
        assert_eq!(rythme.couleur_rythme, Some(true), "titre rouge en déficit");
        let colore = plan_barre(&vals(&[("barre_couleur_fournisseur", "1")]), None, true);
        assert!(colore.colore);
        assert!(!plan_barre(&vals(&[("barre_couleur_fournisseur", "1")]), None, false).colore, "sans teinte : pas de couleur");
        assert!(plan_barre(&vals(&[("barre_contraste", "1")]), None, false).contraste);
        assert!(!plan_barre(&vals(&[("barre_contraste", "0")]), None, false).contraste);
    }
    #[test]
    fn taille_et_chiffres_du_titre() {
        let t = |p: &[(&str, &str)]| plan_barre(&vals(p), None, false);
        assert_eq!((t(&[]).taille, t(&[("barre_taille", "petite")]).taille, t(&[("barre_taille", "grande")]).taille), (13.0, 11.0, 15.0));
        assert!(!t(&[]).chiffres_mono && t(&[("barre_chiffres_mono", "1")]).chiffres_mono);
    }
    #[test]
    fn ligne_cout_selon_suivi_et_style() {
        assert_eq!(plan_cout(true, true, true), (true, true));
        assert_eq!(plan_cout(true, false, true), (true, false), "style en ligne : pas de sous-menu");
        assert_eq!(plan_cout(false, true, true), (false, false), "suivi éteint : ligne cachée");
        assert_eq!(plan_cout(true, true, false), (false, false), "sans fournisseur choisi : rien");
        // Les valeurs du catalogue donnent bien ces plans (cout_style « les_deux » = sous-menu).
        let cfg = |p: &[(&str, &str)]| crate::carte::config_depuis(&vals(p), 1.0, 0);
        assert!(cfg(&[("cout_style", "les_deux")]).cout_sous_menu && !cfg(&[("cout_style", "ligne")]).cout_sous_menu);
        assert!(!cfg(&[("cout_suivi", "0")]).cout);
    }
    #[test]
    fn quitter_et_actualiser_ont_leur_action() {
        assert_eq!(action_lien(crate::reglages::L_QUITTER), Some(ActionLien::Quitter));
        assert_eq!(action_lien(crate::reglages::L_ACTUALISER), Some(ActionLien::Actualiser));
        assert_eq!(action_lien(crate::reglages::L_SERVEUR), None);
    }
    #[test]
    fn fuseau_des_statistiques() {
        assert_eq!(fuseau_systeme("/var/db/timezone/zoneinfo/Europe/Paris").as_deref(), Some("Europe/Paris"));
        assert_eq!(fuseau_systeme("/usr/share/zoneinfo/America/Argentina/Buenos_Aires\n").as_deref(), Some("America/Argentina/Buenos_Aires"));
        assert_eq!(fuseau_systeme("/var/db/timezone/zoneinfo/Antarctica/Troll"), None, "fuseau hors liste de l'API : pas de bouton qui provoquerait un 400");
        assert_eq!(fuseau_systeme("n'importe quoi"), None);
        assert_eq!(fuseau_choisi("Asia/Tokyo"), "Asia/Tokyo");
        assert_eq!(fuseau_choisi("Nope/Zone"), FUSEAU_DEFAUT);
        assert_eq!(fuseau_choisi(""), FUSEAU_DEFAUT);
        assert_eq!(url_barre("https://g", ""), "https://g/api/barre", "défaut : pas de paramètre");
        assert_eq!(url_barre("https://g", "Europe/Brussels"), "https://g/api/barre");
        assert_eq!(url_barre("https://g", "America/New_York"), "https://g/api/barre?fuseau=America/New_York");
        assert_eq!(url_barre("https://g", "x; rm -rf"), "https://g/api/barre", "valeur inconnue : repli, jamais injectée dans l'URL");
        assert!(FUSEAUX.contains(&FUSEAU_DEFAUT) && FUSEAUX.len() == 49);
    }
    #[test]
    fn survol_coupe_ou_allume() {
        let z = Zone::Apercu;
        assert!(survolable(true, &z) && !survolable(false, &z));
        assert!(!survolable(true, &Zone::Option(0, 0)), "seules les cartes s'allument");
    }
    #[test]
    fn surprise_cligne_parfois() {
        assert!((0..500).all(|m| surprise(false, m).is_none()), "désactivé : jamais");
        let n = (0..400).filter(|m| surprise(true, *m).is_some()).count();
        assert!((60..140).contains(&n), "environ une minute sur quatre : {n}");
        assert!((0..400).filter_map(|m| surprise(true, m)).all(|c| (1..=2).contains(&c)));
        assert_eq!(surprise(true, 123), surprise(true, 123), "déterministe");
    }
    #[test]
    fn jour_choisi_navigue_et_s_efface() {
        assert_eq!(reduire_jour(None, 5, EvJour::Choisir(2)), Some(2));
        assert_eq!(reduire_jour(None, 5, EvJour::Choisir(9)), Some(4), "borné");
        assert_eq!(reduire_jour(Some(2), 5, EvJour::Voisin(-1)), Some(1));
        assert_eq!(reduire_jour(Some(2), 5, EvJour::Effacer), None);
        assert_eq!(reduire_jour(None, 0, EvJour::Choisir(0)), None);
    }
}
