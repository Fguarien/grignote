#![cfg_attr(not(target_os = "macos"), allow(dead_code))] // fenêtre AppKit : macOS seulement ; sous Linux seuls les tests lisent ce module
//! Fenêtre Réglages façon CodexBar (volets en barre latérale, formulaire groupé à droite), en
//! mise en page pure : ordres de dessin + zones cliquables, interprétés par `dessin.rs`.
//! Design inspiré de CodexBar (Peter Steinberger, MIT), `Settings/Preferences*.swift`.
//!
//! Partage des réglages (décision) : `GET/PUT /api/parametres` exigent une session
//! OIDC **humaine** ; l'app Mac n'en a pas (et ne doit pas en fabriquer). Les réglages **serveur**
//! (séparations, noms, masques, suppressions) s'ouvrent donc dans le navigateur sur
//! `#/parametres/<volet>` ; la fenêtre native ne porte que les préférences **locales** de l'app.
use crate::carte::{c, ca, r, Align, Base, Coul, Op, Vue, Zone};

pub const LARGEUR: f64 = 860.0;
pub const HAUTEUR: f64 = 560.0;
const BARRE: f64 = 261.0;

/// (titre, symbole SF, couleur de l'icône)
pub const VOLETS: [(&str, &str, (f64, f64, f64)); 5] = [
    ("Général", "gearshape.fill", (0.55, 0.55, 0.57)),
    ("Barre des menus", "menubar.rectangle", (0.04, 0.52, 1.0)),
    ("Menu", "filemenu.and.selection", (0.2, 0.68, 0.78)),
    ("Avancé", "slider.horizontal.3", (0.75, 0.25, 0.9)),
    ("À propos", "info.circle.fill", (0.2, 0.78, 0.35)),
];

/// Préférences locales (NSUserDefaults), identifiants de bascules = indices de `Zone::Bascule`.
pub const B_OUVERTURE: u16 = 0;
pub const B_UTILISE: u16 = 1;
pub const B_INTERVALLE: u16 = 2;
pub const B_APERCU: u16 = 3;
pub const L_QUITTER: u16 = 9;
pub const L_SERVEUR: u16 = 10;
pub const L_AFFICHAGE: u16 = 11;
pub const L_FOURNISSEURS: u16 = 12;
pub const L_DEPOT: u16 = 13;

pub const INTERVALLES: [u32; 3] = [1, 5, 15];

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub ouverture: bool,
    pub utilise: bool,
    pub intervalle_min: u32,
    pub apercu: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Prefs { ouverture: false, utilise: false, intervalle_min: 5, apercu: false }
    }
}

/// Intervalle suivant dans le cycle 1 → 5 → 15 → 1 min.
pub fn intervalle_suivant(m: u32) -> u32 {
    let i = INTERVALLES.iter().position(|x| *x == m).unwrap_or(1);
    INTERVALLES[(i + 1) % INTERVALLES.len()]
}

enum Rang<'a> {
    Bascule { id: u16, titre: &'a str, sous: Option<&'a str>, actif: bool },
    Choix { id: u16, titre: &'a str, valeur: String },
    Lien { id: u16, titre: &'a str, sous: Option<&'a str>, bouton: &'a str },
    Info { titre: &'a str, valeur: String },
}

struct Section<'a> {
    titre: &'a str,
    rangs: Vec<Rang<'a>>,
}

fn sections<'a>(volet: usize, p: &Prefs, relais: &str, version: &str) -> Vec<Section<'a>> {
    match volet {
        0 => vec![
            Section {
                titre: "Actualisation",
                rangs: vec![
                    Rang::Choix { id: B_INTERVALLE, titre: "Intervalle d'actualisation", valeur: format!("{} min", p.intervalle_min) },
                    Rang::Bascule { id: B_OUVERTURE, titre: "Actualiser à l'ouverture du menu", sous: None, actif: p.ouverture },
                ],
            },
            Section {
                titre: "Ouverture",
                rangs: vec![Rang::Bascule { id: B_APERCU, titre: "Rouvrir sur l'Aperçu", sous: Some("Au lieu du dernier fournisseur consulté."), actif: p.apercu }],
            },
            Section { titre: "Application", rangs: vec![Rang::Lien { id: L_QUITTER, titre: "Quitter Grignote Menu", sous: None, bouton: "Quitter" }] },
        ],
        1 => vec![Section {
            titre: "Icône",
            rangs: vec![Rang::Bascule {
                id: B_UTILISE,
                titre: "Afficher la part utilisée",
                sous: Some("Par défaut, les deux jauges montrent la part restante."),
                actif: p.utilise,
            }],
        }],
        2 => vec![Section {
            titre: "Contenu du menu (réglages du serveur)",
            rangs: vec![
                Rang::Lien { id: L_AFFICHAGE, titre: "Séparations et noms des comptes", sous: Some("Ouvre Grignote dans le navigateur (connexion requise)."), bouton: "Ouvrir" },
                Rang::Lien { id: L_FOURNISSEURS, titre: "Comptes masqués", sous: Some("Ouvre Grignote dans le navigateur (connexion requise)."), bouton: "Ouvrir" },
            ],
        }],
        3 => vec![
            Section {
                titre: "Relais Claude",
                rangs: vec![Rang::Info { titre: "État du dernier tour", valeur: relais.to_string() }, Rang::Info { titre: "Fréquence", valeur: "toutes les 5 min".into() }],
            },
            Section {
                titre: "Serveur",
                rangs: vec![Rang::Lien { id: L_SERVEUR, titre: "Réglages de Grignote", sous: Some("Paramètres, fiches détail, séparations."), bouton: "Ouvrir" }],
            },
        ],
        _ => vec![Section {
            titre: "Grignote Menu",
            rangs: vec![
                Rang::Info { titre: "Version", valeur: format!("v{version}") },
                Rang::Info { titre: "Design", valeur: "Inspiré de CodexBar (Peter Steinberger, MIT)".into() },
                Rang::Lien { id: L_DEPOT, titre: "Tableau de bord Grignote", sous: None, bouton: "Ouvrir" },
            ],
        }],
    }
}

fn texte(x: f64, y: f64, t: impl Into<String>, taille: f64, poids: f64, coul: Coul, align: Align) -> Op {
    Op::Texte { x, y, t: t.into(), taille, poids, coul, align }
}

/// Fenêtre complète : barre latérale (volets, liste des fournisseurs avec voyant) et contenu du volet.
/// `fournisseurs` : (id, nom, actif).
pub fn vue(volet: usize, p: &Prefs, fournisseurs: &[(String, String, bool)], relais: &str, version: &str) -> Vue {
    let mut o = Vue { h: HAUTEUR, ..Default::default() };
    // Barre latérale.
    o.ops.push(Op::Rect { r: r(0.0, 0.0, BARRE, HAUTEUR), rayon: 0.0, coul: ca(Base::Label, 0.05) });
    o.ops.push(Op::Rect { r: r(16.0, 48.0, 199.0, 24.0), rayon: 7.0, coul: ca(Base::Label, 0.06) });
    o.ops.push(Op::Icone { r: r(24.0, 53.0, 14.0, 14.0), nom: "sf:magnifyingglass".into(), coul: c(Base::Secondaire) });
    o.ops.push(texte(44.0, 60.0, "Rechercher un fournisseur", 12.0, 0.0, c(Base::Secondaire), Align::G));
    for (i, (titre, sym, (cr, cg, cb))) in VOLETS.iter().enumerate() {
        let y = 90.0 + i as f64 * 32.0;
        if i == volet {
            o.ops.push(Op::Rect { r: r(18.0, y, BARRE - 36.0, 30.0), rayon: 7.0, coul: c(Base::Accent) });
        }
        o.ops.push(Op::Rect { r: r(26.0, y + 4.0, 22.0, 22.0), rayon: 5.0, coul: c(Base::Rgb(*cr, *cg, *cb)) });
        o.ops.push(Op::Icone { r: r(29.0, y + 7.0, 16.0, 16.0), nom: format!("sf:{sym}"), coul: c(Base::Blanc) });
        o.ops.push(texte(58.0, y + 15.0, *titre, 13.0, 0.0, if i == volet { c(Base::Blanc) } else { c(Base::Label) }, Align::G));
        o.zones.push((r(18.0, y, BARRE - 36.0, 30.0), Zone::Volet(i as u8)));
    }
    let y0 = 90.0 + VOLETS.len() as f64 * 32.0 + 22.0;
    let actifs = fournisseurs.iter().filter(|f| f.2).count();
    o.ops.push(texte(22.0, y0, "Fournisseurs", 12.0, 0.23, c(Base::Secondaire), Align::G));
    o.ops.push(texte(BARRE - 22.0, y0, format!("{actifs} actifs"), 12.0, 0.0, c(Base::Secondaire), Align::D));
    for (i, (id, nom, actif)) in fournisseurs.iter().enumerate() {
        let y = y0 + 22.0 + i as f64 * 22.0;
        if y > HAUTEUR - 12.0 {
            break;
        }
        let coul = if *actif { c(Base::Label) } else { c(Base::Tertiaire) };
        o.ops.push(Op::Icone { r: r(24.0, y - 8.0, 16.0, 16.0), nom: crate::carte::nom_icone(id), coul });
        o.ops.push(texte(48.0, y, nom, 13.0, 0.0, coul, Align::G));
        if *actif {
            o.ops.push(Op::Rect { r: r(BARRE - 29.0, y - 3.5, 7.0, 7.0), rayon: 3.5, coul: c(Base::Rgb(0.2, 0.78, 0.35)) });
        }
    }
    // Contenu.
    let x0 = BARRE + 20.0;
    let w = LARGEUR - x0 - 16.0;
    let mut y = 44.0;
    o.ops.push(texte(x0, 22.0, VOLETS[volet.min(4)].0, 13.0, 0.3, c(Base::Label), Align::G));
    y += 20.0;
    for s in sections(volet, p, relais, version) {
        o.ops.push(texte(x0 + 2.0, y + 8.0, s.titre, 13.0, 0.3, c(Base::Label), Align::G));
        y += 28.0;
        let hauteurs: Vec<f64> = s.rangs.iter().map(|g| match g {
            Rang::Bascule { sous: Some(_), .. } | Rang::Lien { sous: Some(_), .. } => 52.0,
            _ => 38.0,
        }).collect();
        let total: f64 = hauteurs.iter().sum();
        o.ops.push(Op::Rect { r: r(x0, y, w, total), rayon: 10.0, coul: ca(Base::Label, 0.045) });
        let mut ry = y;
        for (g, h) in s.rangs.iter().zip(&hauteurs) {
            let milieu = ry + h / 2.0;
            let (titre, sous) = match g {
                Rang::Bascule { titre, sous, .. } | Rang::Lien { titre, sous, .. } => (*titre, *sous),
                Rang::Choix { titre, .. } | Rang::Info { titre, .. } => (*titre, None),
            };
            let ty = if sous.is_some() { milieu - 9.0 } else { milieu };
            o.ops.push(texte(x0 + 12.0, ty, titre, 13.0, 0.0, c(Base::Label), Align::G));
            if let Some(sous) = sous {
                o.ops.push(texte(x0 + 12.0, milieu + 10.0, sous, 11.0, 0.0, c(Base::Secondaire), Align::G));
            }
            match g {
                Rang::Bascule { id, actif, .. } => {
                    let cadre = r(x0 + w - 12.0 - 38.0, milieu - 11.0, 38.0, 22.0);
                    o.ops.push(Op::Rect { r: cadre, rayon: 11.0, coul: if *actif { c(Base::Accent) } else { ca(Base::Label, 0.16) } });
                    let kx = if *actif { cadre.x + 38.0 - 20.0 } else { cadre.x + 2.0 };
                    o.ops.push(Op::Rect { r: r(kx, cadre.y + 2.0, 18.0, 18.0), rayon: 9.0, coul: c(Base::Blanc) });
                    o.zones.push((r(x0, ry, w, *h), Zone::Bascule(*id)));
                }
                Rang::Choix { id, valeur, .. } => {
                    o.ops.push(texte(x0 + w - 28.0, milieu, valeur, 13.0, 0.0, c(Base::Label), Align::D));
                    o.ops.push(Op::Icone { r: r(x0 + w - 24.0, milieu - 5.0, 10.0, 10.0), nom: "sf:chevron.down".into(), coul: c(Base::Label) });
                    o.zones.push((r(x0, ry, w, *h), Zone::Bascule(*id)));
                }
                Rang::Lien { id, bouton, .. } => {
                    let bw = 12.0 + bouton.chars().count() as f64 * 7.5;
                    let cadre = r(x0 + w - 12.0 - bw, milieu - 13.0, bw, 26.0);
                    o.ops.push(Op::Rect { r: cadre, rayon: 7.0, coul: ca(Base::Label, 0.1) });
                    o.ops.push(texte(cadre.x + bw / 2.0, milieu, *bouton, 13.0, 0.0, c(Base::Label), Align::C));
                    o.zones.push((cadre, Zone::Lien(*id)));
                }
                Rang::Info { valeur, .. } => {
                    o.ops.push(texte(x0 + w - 12.0, milieu, valeur, 13.0, 0.0, c(Base::Secondaire), Align::D));
                }
            }
            ry += h;
            if ry < y + total - 1.0 {
                o.ops.push(Op::Ligne { x1: x0 + 12.0, x2: x0 + w - 12.0, y: ry, coul: c(Base::Separateur) });
            }
        }
        y += total + 22.0;
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fs() -> Vec<(String, String, bool)> {
        vec![("claude".into(), "Claude".into(), true), ("grok".into(), "Grok".into(), false)]
    }

    #[test]
    fn volets_et_bascules() {
        let p = Prefs::default();
        let v = vue(0, &p, &fs(), "ok", "1.2.3");
        // 5 volets cliquables + 2 bascules/choix + 1 bouton.
        assert_eq!(v.zones.iter().filter(|z| matches!(z.1, Zone::Volet(_))).count(), 5);
        assert!(v.zones.iter().any(|z| z.1 == Zone::Bascule(B_OUVERTURE)));
        assert!(v.zones.iter().any(|z| z.1 == Zone::Bascule(B_INTERVALLE)));
        assert!(v.zones.iter().any(|z| z.1 == Zone::Lien(L_QUITTER)));
        // Un seul volet sélectionné (fond accent) ; « 1 actifs » = fournisseurs actifs.
        assert_eq!(v.ops.iter().filter(|o| matches!(o, Op::Rect { coul, .. } if coul.base == Base::Accent)).count(), 1);
        assert!(v.ops.iter().any(|o| matches!(o, Op::Texte { t, .. } if t == "1 actifs")));
        assert!(v.ops.iter().any(|o| matches!(o, Op::Texte { t, .. } if t == "5 min")));
    }

    #[test]
    fn etat_de_la_bascule_se_voit() {
        let off = vue(1, &Prefs::default(), &fs(), "", "1");
        let on = vue(1, &Prefs { utilise: true, ..Default::default() }, &fs(), "", "1");
        let accents = |v: &Vue| v.ops.iter().filter(|o| matches!(o, Op::Rect { coul, .. } if coul.base == Base::Accent)).count();
        assert_eq!(accents(&off), 1); // le volet seul
        assert_eq!(accents(&on), 2); // + la bascule allumée
    }

    #[test]
    fn intervalle_cycle() {
        assert_eq!(intervalle_suivant(1), 5);
        assert_eq!(intervalle_suivant(5), 15);
        assert_eq!(intervalle_suivant(15), 1);
        assert_eq!(intervalle_suivant(7), 15);
    }

    #[test]
    fn chaque_volet_se_dessine() {
        for i in 0..5 {
            let v = vue(i, &Prefs::default(), &fs(), "tour sauté", "1.0.0");
            assert_eq!(v.h, HAUTEUR);
            assert!(v.ops.len() > 20, "volet {i}");
            assert!(v.zones.iter().all(|(z, _)| z.x >= 0.0 && z.x + z.w <= LARGEUR + 0.01 && z.y + z.h <= HAUTEUR + 0.01), "volet {i}");
        }
    }
}
