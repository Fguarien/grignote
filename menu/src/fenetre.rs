#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
//! Mise en page de la fenêtre Réglages (copie de CodexBar 0.85.0) : barre latérale (recherche,
//! volets, fournisseurs avec pastille), en-tête (retour/avance, titre) et volets à groupes arrondis.
//! Sortie : ordres de dessin + zones cliquables, interprétés par `dessin.rs`.
//! Design d'après CodexBar (Peter Steinberger, MIT).
use crate::carte::{c, ca, r, Align, Base, Coul, Op, Vue, Zone, R};
use crate::tableau::compact;
use crate::reglages::*;

/// Zone « popup du fournisseur de la bande » (hors catalogue).
pub const CH_FOURNISSEUR: u16 = 3000;
pub const RECH: R = R { x: 16.0, y: 46.0, w: 235.0, h: 26.0 };

fn tx(x: f64, y: f64, s: impl Into<String>, taille: f64, poids: f64, coul: Coul, align: Align) -> Op {
    Op::Texte { x, y, t: s.into(), taille, poids, coul, align }
}

/// Coupe `s` en lignes de `largeur` pt au plus (police `taille`, ≈ 0,5 × taille par caractère).
/// Échelle « ronde » d'un axe de dépenses : (maximum, graduations en fraction de 0 à 1), 0 en premier.
pub fn echelle(max: f64) -> (f64, Vec<f64>) {
    if max <= 0.0 {
        return (1.0, vec![0.0, 0.5, 1.0]);
    }
    let brut = max / 2.0;
    let p = 10f64.powf(brut.log10().floor());
    let pas = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * p).find(|x| *x >= brut).unwrap_or(10.0 * p);
    let n = (max / pas).ceil().max(1.0) as usize;
    let haut = pas * n as f64;
    (haut, (0..=n).map(|i| i as f64 / n as f64).collect())
}

pub fn couper(s: &str, largeur: f64, taille: f64) -> Vec<String> {
    let max = ((largeur / (taille * 0.52)).floor() as usize).max(8);
    let mut lignes: Vec<String> = vec![];
    for para in s.split('\n') {
        let mut cur = String::new();
        for mot in para.split_whitespace() {
            if !cur.is_empty() && cur.chars().count() + 1 + mot.chars().count() > max {
                lignes.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(mot);
        }
        lignes.push(cur);
    }
    lignes
}

enum Rang {
    Reglage(usize),
    /// Case à cocher (seuils, sons).
    Case(usize),
    Info(String, String),
    Bouton { id: u16, titre: String, sous: Option<String>, bouton: String },
    /// Interrupteur hors catalogue : (zone, titre, état).
    Bascule { id: u16, titre: String, actif: bool },
    Case2 { id: u16, titre: String, actif: bool },
}

/// Construit le contenu d'un volet en coordonnées de contenu (origine en haut à gauche de la colonne).
struct Colonne<'a> {
    cx: &'a Ctx<'a>,
    ops: Vec<Op>,
    zones: Vec<(R, Zone)>,
    x0: f64,
    w: f64,
    y: f64,
    /// Cadre du champ hexadécimal (coordonnées de colonne), pour le champ natif.
    hex: Option<R>,
}

impl<'a> Colonne<'a> {
    fn t(&self, cle: &str) -> String {
        t(cle, self.cx.lang)
    }
    fn titre(&mut self, s: &str) {
        self.y += 8.0;
        self.ops.push(tx(self.x0 + 2.0, self.y + 9.0, s, 13.0, 0.3, c(Base::Label), Align::G));
        self.y += 26.0;
    }
    fn note(&mut self, s: &str) {
        for l in couper(s, self.w - 8.0, 11.0) {
            self.ops.push(tx(self.x0 + 4.0, self.y + 7.0, l, 11.0, 0.0, c(Base::Secondaire), Align::G));
            self.y += 14.0;
        }
        self.y += 6.0;
    }
    fn valeur_bool(&self, d: &Def) -> bool {
        if d.cle == "demarrage" { self.cx.demarrage } else { self.cx.v.bool(d.cle) }
    }
    fn libelle_choix(&self, d: &Def) -> String {
        let v = self.cx.v.texte(d.cle);
        match d.genre {
            Genre::Choix(o) => o.iter().find(|(val, _)| *val == v).map(|(_, k)| self.t(k)).unwrap_or(v),
            Genre::Bool => v,
        }
    }
    /// Hauteur d'un rang et nombre de lignes de sous-texte.
    fn mesure(&self, g: &Rang) -> (f64, Vec<String>) {
        let reserve = match g {
            Rang::Reglage(i) => match DEFS[*i].genre {
                Genre::Bool => 70.0,
                Genre::Choix(_) => 150.0,
            },
            Rang::Bouton { bouton, .. } => 40.0 + bouton.chars().count() as f64 * 7.5,
            _ => 70.0,
        };
        let sous = match g {
            Rang::Reglage(i) => DEFS[*i].sous.map(|k| self.t(k)),
            Rang::Bouton { sous, .. } => sous.clone(),
            _ => None,
        };
        let lignes = sous.map(|s| couper(&s, self.w - 24.0 - reserve, 11.0)).unwrap_or_default();
        match g {
            Rang::Case(_) | Rang::Case2 { .. } => (30.0, lignes),
            _ if lignes.is_empty() => (40.0, lignes),
            _ => (36.0 + 14.0 * lignes.len() as f64, lignes),
        }
    }
    fn groupe(&mut self, rangs: Vec<Rang>) {
        let mesures: Vec<(f64, Vec<String>)> = rangs.iter().map(|g| self.mesure(g)).collect();
        let total: f64 = mesures.iter().map(|m| m.0).sum();
        let (x0, w) = (self.x0, self.w);
        self.ops.push(Op::Rect { r: r(x0, self.y, w, total), rayon: 10.0, coul: ca(Base::Label, 0.045) });
        let mut ry = self.y;
        for (g, (h, sous)) in rangs.iter().zip(mesures) {
            let milieu = ry + h / 2.0;
            let titre_y = if sous.is_empty() { milieu } else { ry + 17.0 };
            let ligne_titre = |s: String, ops: &mut Vec<Op>| ops.push(tx(x0 + 12.0, titre_y, s, 13.0, 0.0, c(Base::Label), Align::G));
            match g {
                Rang::Reglage(i) => {
                    let d = &DEFS[*i];
                    ligne_titre(self.t(d.titre), &mut self.ops);
                    match d.genre {
                        Genre::Bool => {
                            let on = self.valeur_bool(d);
                            self.interrupteur(ry, milieu, on);
                            self.zones.push((r(x0, ry, w, h), Zone::Bascule(*i as u16)));
                        }
                        Genre::Choix(_) => {
                            let v = self.libelle_choix(d);
                            self.menu_fleches(milieu, &v, ry, h, Zone::Choix(*i as u16));
                        }
                    }
                }
                Rang::Case(i) => {
                    let d = &DEFS[*i];
                    let on = self.valeur_bool(d);
                    self.case(ry, milieu, &self.t(d.titre), on);
                    self.zones.push((r(x0, ry, w, h), Zone::Bascule(*i as u16)));
                }
                Rang::Case2 { id, titre, actif } => {
                    self.case(ry, milieu, titre, *actif);
                    self.zones.push((r(x0, ry, w, h), Zone::Bascule(*id)));
                }
                Rang::Bascule { id, titre, actif } => {
                    ligne_titre(titre.clone(), &mut self.ops);
                    self.interrupteur(ry, milieu, *actif);
                    self.zones.push((r(x0, ry, w, h), Zone::Bascule(*id)));
                }
                Rang::Info(titre, valeur) => {
                    ligne_titre(titre.clone(), &mut self.ops);
                    let max = ((w - 40.0) * 0.6 / 6.5) as usize;
                    let v: String = if valeur.chars().count() > max { valeur.chars().take(max.saturating_sub(1)).collect::<String>() + "…" } else { valeur.clone() };
                    self.ops.push(tx(x0 + w - 12.0, milieu, v, 13.0, 0.0, c(Base::Secondaire), Align::D));
                }
                Rang::Bouton { id, titre, bouton, .. } => {
                    ligne_titre(titre.clone(), &mut self.ops);
                    let bw = 20.0 + bouton.chars().count() as f64 * 7.3;
                    let cadre = r(x0 + w - 12.0 - bw, milieu - 13.0, bw, 26.0);
                    self.ops.push(Op::Rect { r: cadre, rayon: 7.0, coul: ca(Base::Label, 0.1) });
                    self.ops.push(tx(cadre.x + bw / 2.0, milieu, bouton.clone(), 13.0, 0.0, c(Base::Label), Align::C));
                    self.zones.push((cadre, Zone::Lien(*id)));
                }
            }
            for (k, l) in sous.iter().enumerate() {
                self.ops.push(tx(x0 + 12.0, ry + 17.0 + 17.0 + 14.0 * k as f64 - 3.0, l.clone(), 11.0, 0.0, c(Base::Secondaire), Align::G));
            }
            ry += h;
            if ry < self.y + total - 1.0 {
                self.ops.push(Op::Ligne { x1: x0 + 12.0, x2: x0 + w - 12.0, y: ry, coul: c(Base::Separateur) });
            }
        }
        self.y += total + 18.0;
    }
    fn interrupteur(&mut self, _ry: f64, milieu: f64, on: bool) {
        let cadre = r(self.x0 + self.w - 12.0 - 38.0, milieu - 11.0, 38.0, 22.0);
        self.ops.push(Op::Rect { r: cadre, rayon: 11.0, coul: if on { c(Base::Accent) } else { ca(Base::Label, 0.16) } });
        let kx = if on { cadre.x + 38.0 - 20.0 } else { cadre.x + 2.0 };
        self.ops.push(Op::Rect { r: r(kx, cadre.y + 2.0, 18.0, 18.0), rayon: 9.0, coul: c(Base::Blanc) });
    }
    fn case(&mut self, _ry: f64, milieu: f64, titre: &str, on: bool) {
        let b = r(self.x0 + 12.0, milieu - 8.0, 16.0, 16.0);
        self.ops.push(Op::Rect { r: b, rayon: 4.0, coul: if on { c(Base::Accent) } else { ca(Base::Label, 0.14) } });
        if on {
            self.ops.push(Op::Icone { r: r(b.x + 2.0, b.y + 2.0, 12.0, 12.0), nom: "sf:checkmark".into(), coul: c(Base::Blanc) });
        }
        self.ops.push(tx(self.x0 + 38.0, milieu, titre, 13.0, 0.3, c(Base::Label), Align::G));
    }
    /// Valeur + bouton à doubles flèches (menu local) ; toute la ligne ouvre le menu.
    fn menu_fleches(&mut self, milieu: f64, valeur: &str, ry: f64, h: f64, zone: Zone) {
        let (x0, w) = (self.x0, self.w);
        let bouton = r(x0 + w - 12.0 - 22.0, milieu - 11.0, 22.0, 22.0);
        self.ops.push(Op::Rect { r: bouton, rayon: 11.0, coul: ca(Base::Label, 0.1) });
        self.ops.push(Op::Icone { r: r(bouton.x + 5.0, bouton.y + 5.0, 12.0, 12.0), nom: "sf:chevron.up.chevron.down".into(), coul: c(Base::Label) });
        self.ops.push(tx(bouton.x - 8.0, milieu, valeur, 13.0, 0.0, c(Base::Label), Align::D));
        self.zones.push((r(x0, ry, w, h), zone));
    }

    // ── volets ──

    fn general(&mut self) {
        let t = self.t("section_system");
        self.titre(&t);
        self.groupe(vec![Rang::Reglage(0), Rang::Reglage(1), Rang::Reglage(2)]);
        let t = self.t("section_refreshing");
        self.titre(&t);
        self.groupe(vec![Rang::Reglage(3), Rang::Reglage(4), Rang::Reglage(5), Rang::Reglage(6)]);
        if self.cx.v.texte("intervalle_min") == "manuel" {
            let t = self.t("manual_refresh_hint");
            self.note(&t);
        }
        let t = self.t("section_application");
        self.titre(&t);
        self.groupe(vec![Rang::Bouton { id: L_QUITTER, titre: self.t("quit_app_grignote"), sous: None, bouton: self.t("quit_button") }]);
    }

    /// Fond de carte à hauteur inconnue : posé d'abord, redimensionné à la fin.
    fn carte_debut(&mut self) -> (usize, f64) {
        self.ops.push(Op::Rect { r: r(self.x0, self.y, self.w, 0.0), rayon: 12.0, coul: ca(Base::Label, 0.045) });
        (self.ops.len() - 1, self.y)
    }
    fn carte_fin(&mut self, (i, y0): (usize, f64)) {
        self.ops[i] = Op::Rect { r: r(self.x0, y0, self.w, self.y - y0), rayon: 12.0, coul: ca(Base::Label, 0.045) };
    }
    /// Contrôle segmenté d'un réglage à options (zones `Option`), `largeur` par cellule.
    fn segments(&mut self, cle: &str, x: f64, y: f64, largeur: f64, taille: f64) {
        if let Some((i, d)) = def(cle) {
            if let Genre::Choix(o) = d.genre {
                let actuel = self.cx.v.texte(d.cle);
                self.ops.push(Op::Rect { r: r(x, y, largeur * o.len() as f64, 26.0), rayon: 7.0, coul: ca(Base::Label, 0.08) });
                for (k, (val, cle_t)) in o.iter().enumerate() {
                    let cell = r(x + largeur * k as f64, y, largeur, 26.0);
                    if *val == actuel {
                        self.ops.push(Op::Rect { r: r(cell.x + 2.0, cell.y + 2.0, largeur - 4.0, 22.0), rayon: 6.0, coul: ca(Base::Label, 0.14) });
                    }
                    self.ops.push(tx(cell.x + largeur / 2.0, cell.y + 13.0, self.t(cle_t), taille, 0.0, c(Base::Label), Align::C));
                    self.zones.push((cell, Zone::Option(i as u16, k as u8)));
                }
            }
        }
    }
    fn kpi(&mut self, x: f64, y: f64, libelle: &str, valeur: &str) {
        self.ops.push(tx(x, y, libelle, 11.0, 0.0, c(Base::Secondaire), Align::G));
        self.ops.push(tx(x, y + 22.0, valeur, 18.0, 0.4, c(Base::Label), Align::G));
    }

    fn usage(&mut self) {
        let fr = self.cx.lang == Lang::Fr;
        let (x0, w) = (self.x0, self.w);
        // En-tête : titre, aide, Actualiser.
        self.ops.push(tx(x0 + 2.0, self.y + 16.0, self.t("Usage & Spend"), 20.0, 0.4, c(Base::Label), Align::G));
        let rl = self.t("Refresh");
        let bw = 36.0 + rl.chars().count() as f64 * 7.0;
        let bouton = r(x0 + w - bw, self.y + 2.0, bw, 28.0);
        self.ops.push(Op::Rect { r: bouton, rayon: 7.0, coul: ca(Base::Label, 0.1) });
        self.ops.push(Op::Icone { r: r(bouton.x + 10.0, bouton.y + 7.0, 14.0, 14.0), nom: "sf:arrow.clockwise".into(), coul: c(Base::Label) });
        self.ops.push(tx(bouton.x + 30.0, bouton.y + 14.0, rl, 13.0, 0.0, c(Base::Label), Align::G));
        self.zones.push((bouton, Zone::Lien(L_ACTUALISER)));
        self.y += 36.0;
        self.ops.push(tx(x0 + 2.0, self.y + 4.0, self.t("Local estimated cost history across supported providers."), 11.0, 0.0, c(Base::Secondaire), Align::G));
        self.y += 20.0;
        self.segments("depenses_periode", x0, self.y, w / 5.0, 13.0);
        self.y += 40.0;
        {
            // Fuseau des statistiques : menu (24 h admises par l'API) et bouton « fuseau du Mac ».
            let choisi = crate::effets::fuseau_choisi(&self.cx.v.texte("fuseau_stats"));
            let affiche = self.cx.usage.map(|u| u.fuseau.clone()).filter(|f| !f.is_empty()).unwrap_or_else(|| choisi.clone());
            self.ops.push(tx(x0 + 2.0, self.y + 4.0, self.t("Statistics time zone"), 11.0, 0.0, c(Base::Secondaire), Align::G));
            let menu = r(x0 + 2.0, self.y + 12.0, 210.0, 24.0);
            self.ops.push(Op::Rect { r: menu, rayon: 6.0, coul: ca(Base::Label, 0.1) });
            self.ops.push(tx(menu.x + 10.0, menu.y + 12.0, affiche.clone(), 13.0, 0.3, c(Base::Label), Align::G));
            self.ops.push(Op::Icone { r: r(menu.x + 188.0, menu.y + 6.0, 12.0, 12.0), nom: "sf:chevron.up.chevron.down".into(), coul: c(Base::Secondaire) });
            self.zones.push((menu, Zone::Fuseau));
            let rl = self.t("Use Mac's current time zone");
            let bw = 24.0 + rl.chars().count() as f64 * 6.6;
            let b = r(menu.x + 222.0, menu.y, bw, 24.0);
            self.ops.push(Op::Rect { r: b, rayon: 6.0, coul: ca(Base::Label, 0.1) });
            self.ops.push(tx(b.x + bw / 2.0, b.y + 12.0, rl, 12.0, 0.0, c(Base::Label), Align::C));
            self.zones.push((b, Zone::Lien(L_FUSEAU_MAC)));
            self.y += 44.0;
            for l in couper(&self.t("Daily usage uses a fixed time zone. Changing it may move usage to a different day."), w - 4.0, 11.0) {
                self.ops.push(tx(x0 + 2.0, self.y + 4.0, l, 11.0, 0.0, c(Base::Secondaire), Align::G));
                self.y += 15.0;
            }
            if let Some(fd) = self.cx.usage.map(|u| u.fuseau_donnees.clone()).filter(|f| !f.is_empty() && *f != choisi) {
                let note = self.t("stats_fixed_zone_note").replace("%@", &fd);
                for l in couper(&note, w - 4.0, 11.0) {
                    self.ops.push(tx(x0 + 2.0, self.y + 4.0, l, 11.0, 0.0, c(Base::Rouge), Align::G));
                    self.y += 15.0;
                }
            }
            self.y += 12.0;
        }
        let exclus = self.cx.v.liste("cout_exclus");
        if !self.cx.v.bool("cout_suivi") {
            self.ops.push(Op::Icone { r: r(x0 + 2.0, self.y + 4.0, 16.0, 16.0), nom: "sf:chart.bar.xaxis".into(), coul: c(Base::Secondaire) });
            self.ops.push(tx(x0 + 26.0, self.y + 12.0, self.t("Cost tracking is off"), 14.0, 0.5, c(Base::Label), Align::G));
            self.ops.push(tx(x0 + 2.0, self.y + 36.0, self.t("Turn on Track costs to build local estimates."), 12.0, 0.0, c(Base::Secondaire), Align::G));
            self.y += 60.0;
            self.options_depenses(&exclus);
            return;
        }
        let Some(t) = self.cx.tableau.filter(|t| !t.jours.is_empty() || t.total > 0.0 || !t.fournisseurs.is_empty()) else {
            self.ops.push(tx(x0 + 2.0, self.y + 6.0, self.t("No usage yet"), 13.0, 0.0, c(Base::Secondaire), Align::G));
            self.y += 36.0;
            self.options_depenses(&exclus);
            return;
        };
        // Échecs de relevé.
        if t.echecs > 0 {
            self.ops.push(Op::Rect { r: r(x0, self.y, w, 34.0), rayon: 8.0, coul: ca(Base::Rgb(1.0, 0.62, 0.04), 0.16) });
            self.ops.push(Op::Icone { r: r(x0 + 12.0, self.y + 10.0, 14.0, 14.0), nom: "sf:exclamationmark.triangle.fill".into(), coul: c(Base::Rgb(1.0, 0.62, 0.04)) });
            self.ops.push(tx(x0 + 34.0, self.y + 17.0, format!("{}: {}", self.t("Refresh failures"), t.echecs), 12.0, 0.4, c(Base::Rgb(1.0, 0.62, 0.04)), Align::G));
            self.y += 48.0;
        }
        // Devise et couverture.
        let devise = if self.cx.v.texte("devise") == "usd" { "USD" } else { "EUR" };
        self.ops.push(tx(x0 + 2.0, self.y + 6.0, devise, 11.0, 0.3, c(Base::Secondaire), Align::G));
        let couv = format!("{}: {} / {}", self.t("Coverage"), t.couverture.0, t.couverture.1);
        let ligne = if t.partiel { format!("{} · {couv}", self.t("Partial estimate")) } else { couv };
        self.ops.push(tx(x0 + 2.0, self.y + 24.0, ligne, 11.0, 0.0, c(Base::Secondaire), Align::G));
        let orange = c(Base::Rgb(1.0, 0.62, 0.04));
        if t.perime {
            self.ops.push(tx(x0 + w - 2.0, self.y + 6.0, self.t("stale data"), 11.0, 0.4, orange, Align::D));
        }
        if t.partiel {
            self.ops.push(tx(x0 + w - 2.0, self.y + 24.0, self.t("Incomplete"), 11.0, 0.4, orange, Align::D));
        }
        self.y += 50.0;
        // Chiffres clés.
        let col = w / 3.0;
        self.kpi(x0 + 2.0, self.y, &self.t("Estimated spend"), &crate::carte::eur(t.total));
        let jetons = t.jetons.filter(|j| *j > 0.0).map(|j| format!("{}{}", if t.partiel { "~" } else { "" }, compact(j))).unwrap_or_else(|| "—".into());
        self.kpi(x0 + col, self.y, &self.t("Tracked tokens"), &jetons);
        self.kpi(x0 + 2.0 * col, self.y, &self.t("Subscriptions"), &t.abonnements.to_string());
        self.y += 52.0;
        self.ops.push(Op::Ligne { x1: x0, x2: x0 + w, y: self.y, coul: c(Base::Separateur) });
        self.y += 16.0;
        // Jetons par nature.
        let d = t.detail.unwrap_or([0.0; 5]);
        if t.detail.is_none() {
            self.ops.push(tx(x0 + 2.0, self.y + 4.0, self.t("No usage breakdown data available."), 11.0, 0.0, c(Base::Secondaire), Align::G));
            self.y += 22.0;
        }
        let noms = ["Input", "Output", "Cache read", "Cache write", "Reasoning"];
        for (n, nom) in noms.iter().enumerate() {
            let (cx_, cy_) = (x0 + 2.0 + (n % 4) as f64 * (w / 4.0), self.y + (n / 4) as f64 * 46.0);
            let v = if t.detail.is_some() { compact(d[n]) } else { "—".into() };
            self.ops.push(tx(cx_, cy_, self.t(nom), 11.0, 0.0, c(Base::Secondaire), Align::G));
            self.ops.push(tx(cx_, cy_ + 20.0, v, 13.0, 0.3, c(Base::Label), Align::G));
        }
        self.y += 46.0 * 2.0 - 6.0;
        let statuts = format!("{} {} · {} {} · {} {} · {} {} · {}", self.t("Priced"), t.tarifes, self.t("Unpriced"), t.non_tarifes, self.t("Unmetered"), t.non_mesures, self.t("Estimated"), t.estimes, self.t("Metered and list-price"));
        for l in couper(&statuts, w - 4.0, 11.0) {
            self.ops.push(tx(x0 + 2.0, self.y + 4.0, l, 11.0, 0.0, c(Base::Secondaire), Align::G));
            self.y += 15.0;
        }
        self.y += 16.0;
        self.ventilation(t);
        self.graphique_depenses(t, fr);
        self.tableau_jours(t, fr);
        self.options_depenses(&exclus);
    }

    /// Fournisseurs | Modèles : € et jetons, avec les modèles sous chaque fournisseur.
    fn ventilation(&mut self, t: &crate::tableau::Tableau) {
        let (x0, w) = (self.x0, self.w);
        let carte = self.carte_debut();
        self.y += 12.0;
        self.segments("depenses_ventilation", x0 + 12.0, self.y, 80.0, 12.0);
        self.y += 40.0;
        let vue = self.cx.v.texte("depenses_ventilation");
        let mut n = 0;
        let max = 14;
        if t.part_modeles < 0.99 {
            self.ops.push(Op::Icone { r: r(x0 + 14.0, self.y - 2.0, 12.0, 12.0), nom: "sf:exclamationmark.triangle".into(), coul: c(Base::Rgb(1.0, 0.62, 0.04)) });
            self.ops.push(tx(x0 + 32.0, self.y + 4.0, self.t("Partial model breakdown"), 11.0, 0.3, c(Base::Rgb(1.0, 0.62, 0.04)), Align::G));
            self.y += 22.0;
        }
        if t.fournisseurs.is_empty() && vue != "modeles" {
            self.ops.push(tx(x0 + 14.0, self.y + 6.0, self.t("No data available"), 12.0, 0.0, c(Base::Secondaire), Align::G));
            self.y += 28.0;
        }
        if vue == "modeles" {
            if t.modeles.is_empty() {
                self.ops.push(tx(x0 + 14.0, self.y + 6.0, self.t("No model-level history"), 12.0, 0.0, c(Base::Secondaire), Align::G));
                self.y += 28.0;
            }
            for m in t.modeles.iter().take(max) {
                self.ops.push(tx(x0 + 14.0, self.y + 6.0, m.modele.clone(), 13.0, 0.3, c(Base::Label), Align::G));
                self.ops.push(tx(x0 + 14.0, self.y + 22.0, m.fournisseur.clone(), 11.0, 0.0, c(Base::Secondaire), Align::G));
                let d = format!("{} · {} {}", crate::carte::eur(m.eur), compact(m.jetons), self.t("tokens"));
                self.ops.push(tx(x0 + w - 14.0, self.y + 6.0, d, 12.0, 0.0, c(Base::Label), Align::D));
                if m.requetes > 0.0 {
                    self.ops.push(tx(x0 + w - 14.0, self.y + 22.0, format!("{} {}", compact(m.requetes), self.t("Requests").to_lowercase()), 11.0, 0.0, c(Base::Secondaire), Align::D));
                }
                self.y += 38.0;
                n += 1;
            }
            if t.modeles.len() > n {
                self.ops.push(tx(x0 + 14.0, self.y + 4.0, format!("+ {}", t.modeles.len() - n), 11.0, 0.0, c(Base::Secondaire), Align::G));
                self.y += 22.0;
            }
        } else {
            for p in t.fournisseurs.iter().take(max) {
                let coul = p.couleur.unwrap_or_else(|| crate::carte::couleur_marque(&p.id));
                self.ops.push(Op::Icone { r: r(x0 + 14.0, self.y - 2.0, 16.0, 16.0), nom: crate::carte::nom_icone(&p.id), coul });
                self.ops.push(tx(x0 + 38.0, self.y + 6.0, p.nom.clone(), 13.0, 0.4, c(Base::Label), Align::G));
                let tok = if p.jetons > 0.0 { format!(" · {} {}", compact(p.jetons), self.t("tokens")) } else { String::new() };
                self.ops.push(tx(x0 + w - 14.0, self.y + 6.0, format!("{}{tok}", crate::carte::eur(p.eur)), 12.0, 0.0, c(Base::Label), Align::D));
                self.y += 24.0;
                for m in t.modeles.iter().filter(|m| m.fournisseur_id == p.id).take(4) {
                    self.ops.push(tx(x0 + 38.0, self.y + 4.0, m.modele.clone(), 11.0, 0.0, c(Base::Secondaire), Align::G));
                    self.ops.push(tx(x0 + w - 14.0, self.y + 4.0, format!("{} · {} {}", crate::carte::eur(m.eur), compact(m.jetons), self.t("tokens")), 11.0, 0.0, c(Base::Secondaire), Align::D));
                    self.y += 20.0;
                }
                self.y += 8.0;
                n += 1;
            }
            if t.fournisseurs.len() > n {
                self.ops.push(tx(x0 + 14.0, self.y + 4.0, format!("+ {}", t.fournisseurs.len() - n), 11.0, 0.0, c(Base::Secondaire), Align::G));
                self.y += 22.0;
            }
        }
        self.y += 6.0;
        self.carte_fin(carte);
        self.y += 18.0;
    }

    /// Dépenses estimées : barres par jour (empilées par fournisseur), jour choisi et sa ventilation.
    fn graphique_depenses(&mut self, t: &crate::tableau::Tableau, fr: bool) {
        use crate::tableau::{date_courte, jour_axe};
        let (x0, w) = (self.x0, self.w);
        let carte = self.carte_debut();
        self.y += 16.0;
        self.ops.push(tx(x0 + 14.0, self.y + 4.0, self.t("Estimated spend"), 14.0, 0.5, c(Base::Label), Align::G));
        self.y += 24.0;
        if t.jours.is_empty() {
            self.ops.push(tx(x0 + 14.0, self.y + 6.0, self.t("No usage yet"), 12.0, 0.0, c(Base::Secondaire), Align::G));
            self.y += 34.0;
            self.carte_fin(carte);
            self.y += 18.0;
            return;
        }
        let plage = format!("{} – {} · {}", date_courte(&t.debut, fr), date_courte(&t.fin, fr), self.t("Daily"));
        self.ops.push(tx(x0 + 14.0, self.y + 4.0, plage, 11.0, 0.0, c(Base::Secondaire), Align::G));
        self.y += 22.0;
        self.ops.push(tx(x0 + 14.0, self.y + 4.0, self.t("Click a bar to explore. Use the menu below for exact amounts."), 11.0, 0.0, c(Base::Secondaire), Align::G));
        self.y += 24.0;
        let rec = self.t("Recorded spend");
        let somme: f64 = t.jours.iter().map(|j| j.total).sum();
        let largeur_texte = |s: &str| s.chars().count() as f64 * 5.8;
        let haut = self.t("Highest recorded spend");
        let valeur_haut = t.max_jour().map(|(j, v)| format!("{} · {}", date_courte(j, fr), crate::carte::eur(v)));
        let besoin = largeur_texte(&rec) + 70.0 + valeur_haut.as_ref().map(|v| largeur_texte(&haut) + largeur_texte(v) + 22.0).unwrap_or(0.0);
        self.ops.push(tx(x0 + 14.0, self.y + 4.0, rec.clone(), 11.0, 0.0, c(Base::Secondaire), Align::G));
        self.ops.push(tx(x0 + 14.0 + largeur_texte(&rec) + 10.0, self.y + 4.0, crate::carte::eur(somme), 13.0, 0.5, c(Base::Label), Align::G));
        if let Some(v) = valeur_haut {
            if besoin <= w - 28.0 {
                // Même ligne : libellé à gauche de la valeur, calé à droite.
                self.ops.push(tx(x0 + w - 14.0 - largeur_texte(&v) - 10.0, self.y + 4.0, haut, 11.0, 0.0, c(Base::Secondaire), Align::D));
                self.ops.push(tx(x0 + w - 14.0, self.y + 4.0, v, 12.0, 0.4, c(Base::Label), Align::D));
            } else {
                self.y += 20.0;
                self.ops.push(tx(x0 + 14.0, self.y + 4.0, haut.clone(), 11.0, 0.0, c(Base::Secondaire), Align::G));
                self.ops.push(tx(x0 + 14.0 + largeur_texte(&haut) + 10.0, self.y + 4.0, v, 12.0, 0.4, c(Base::Label), Align::G));
            }
        }
        self.y += 24.0;
        // Graphique.
        let (gx, gh) = (x0 + 64.0, 140.0);
        let gw = w - 64.0 - 16.0;
        let gy = self.y;
        let (max, graduations) = echelle(t.jours.iter().map(|j| j.total).fold(0.0, f64::max));
        for (n, frac) in graduations.iter().enumerate() {
            let ligne_y = gy + gh * (1.0 - frac);
            self.ops.push(Op::Ligne { x1: gx, x2: gx + gw, y: ligne_y, coul: ca(Base::Label, 0.07) });
            let lbl = if n == 0 { crate::carte::eur(0.0) } else { crate::carte::eur(max * frac) };
            self.ops.push(tx(x0 + 14.0, ligne_y, lbl, 11.0, 0.0, c(Base::Secondaire), Align::G));
        }
        let nb = t.jours.len();
        let pas = gw / nb as f64;
        let choisi = self.cx.jour.unwrap_or(nb - 1).min(nb - 1);
        for (i, j) in t.jours.iter().enumerate() {
            let bx = gx + i as f64 * pas;
            if i == choisi {
                self.ops.push(Op::Rect { r: r(bx, gy - 4.0, pas, gh + 8.0), rayon: 4.0, coul: ca(Base::Label, 0.08) });
            }
            let largeur = (pas * 0.62).clamp(2.0, 22.0);
            let mut bas = gy + gh;
            let mut reste = j.total;
            for (id, x) in &j.par {
                let hh = (x / max * gh).max(0.0);
                reste -= x;
                if hh >= 0.5 {
                    self.ops.push(Op::Rect { r: r(bx + (pas - largeur) / 2.0, bas - hh, largeur, hh), rayon: 1.5, coul: crate::carte::couleur_marque(id) });
                    bas -= hh;
                }
            }
            if reste > 0.005 {
                let hh = reste / max * gh;
                self.ops.push(Op::Rect { r: r(bx + (pas - largeur) / 2.0, bas - hh, largeur, hh), rayon: 1.5, coul: c(Base::Secondaire) });
            }
            self.zones.push((r(bx, gy - 4.0, pas, gh + 8.0), Zone::Jour(i as u8)));
        }
        // Étiquettes de l'axe : une tous les ~7 jours.
        for (i, j) in t.jours.iter().enumerate().filter(|(i, _)| (nb - 1 - i) / 7 * 7 == nb - 1 - i) {
            self.ops.push(tx(gx + i as f64 * pas + pas / 2.0, gy + gh + 16.0, jour_axe(&j.jour, fr), 11.0, 0.0, c(Base::Secondaire), Align::C));
        }
        self.y = gy + gh + 34.0;
        // Jour choisi : menu, flèches, total et ventilation.
        let j = &t.jours[choisi];
        let sel = self.cx.jour.is_some();
        let n_mod = if sel { j.modeles.len().clamp(1, 8) } else { 0 };
        let h_sel = 44.0 + j.par.len().max(1) as f64 * 22.0 + if sel { 34.0 + n_mod as f64 * 20.0 } else { 0.0 };
        self.ops.push(Op::Rect { r: r(x0 + 12.0, self.y, w - 24.0, h_sel), rayon: 10.0, coul: ca(Base::Label, 0.05) });
        let bouton = r(x0 + 24.0, self.y + 10.0, 150.0, 24.0);
        self.ops.push(Op::Rect { r: bouton, rayon: 6.0, coul: ca(Base::Label, 0.1) });
        self.ops.push(tx(bouton.x + 10.0, bouton.y + 12.0, date_courte(&j.jour, fr), 12.0, 0.0, c(Base::Label), Align::G));
        self.ops.push(Op::Icone { r: r(bouton.x + 128.0, bouton.y + 6.0, 12.0, 12.0), nom: "sf:chevron.up.chevron.down".into(), coul: c(Base::Secondaire) });
        self.zones.push((bouton, Zone::JourMenu));
        for (k, (sym, d)) in [("sf:chevron.left", -1i8), ("sf:chevron.right", 1)].iter().enumerate() {
            let b = r(bouton.x + 160.0 + k as f64 * 28.0, bouton.y, 24.0, 24.0);
            self.ops.push(Op::Icone { r: r(b.x + 6.0, b.y + 6.0, 12.0, 12.0), nom: sym.to_string(), coul: c(Base::Secondaire) });
            self.zones.push((b, Zone::JourNav(*d)));
        }
        let mut droite = x0 + w - 26.0;
        if self.cx.jour.is_some() {
            let rl = self.t("Clear");
            let bw = 24.0 + rl.chars().count() as f64 * 7.0;
            let b = r(droite - bw, self.y + 10.0, bw, 24.0);
            self.ops.push(Op::Rect { r: b, rayon: 6.0, coul: ca(Base::Label, 0.1) });
            self.ops.push(tx(b.x + bw / 2.0, b.y + 12.0, rl, 12.0, 0.0, c(Base::Label), Align::C));
            self.zones.push((b, Zone::JourRaz));
            droite = b.x - 14.0;
        } else {
            let rl = self.t("Models for this day");
            let bw = 24.0 + rl.chars().count() as f64 * 7.0;
            let b = r(droite - bw, self.y + 10.0, bw, 24.0);
            self.ops.push(Op::Rect { r: b, rayon: 6.0, coul: ca(Base::Label, 0.1) });
            self.ops.push(tx(b.x + bw / 2.0, b.y + 12.0, rl, 12.0, 0.0, c(Base::Label), Align::C));
            self.zones.push((b, Zone::Jour(choisi as u8)));
            droite = b.x - 14.0;
        }
        self.ops.push(tx(droite, self.y + 22.0, crate::carte::eur(j.total), 14.0, 0.5, c(Base::Label), Align::D));
        let mut ly = self.y + 52.0;
        if j.par.is_empty() {
            self.ops.push(tx(x0 + 26.0, ly + 4.0, self.t("No usage yet"), 12.0, 0.0, c(Base::Secondaire), Align::G));
        }
        for (id, x) in &j.par {
            let nom = self.cx.provs.iter().find(|p| p.id == *id).map(|p| p.nom.clone()).unwrap_or_else(|| id.clone());
            self.ops.push(Op::Rect { r: r(x0 + 26.0, ly - 2.0, 8.0, 8.0), rayon: 4.0, coul: crate::carte::couleur_marque(id) });
            self.ops.push(Op::Icone { r: r(x0 + 42.0, ly - 4.0, 14.0, 14.0), nom: crate::carte::nom_icone(id), coul: c(Base::Label) });
            self.ops.push(tx(x0 + 64.0, ly + 3.0, format!("{nom}  {}", crate::carte::eur(*x)), 12.0, 0.0, c(Base::Label), Align::G));
            ly += 22.0;
        }
        if sel {
            self.ops.push(tx(x0 + 26.0, ly + 12.0, self.t("Models for this day"), 12.0, 0.5, c(Base::Label), Align::G));
            ly += 30.0;
            if j.modeles.is_empty() {
                self.ops.push(tx(x0 + 26.0, ly + 4.0, self.t("No model-level history"), 12.0, 0.0, c(Base::Secondaire), Align::G));
            }
            for m in j.modeles.iter().take(8) {
                self.ops.push(tx(x0 + 26.0, ly + 4.0, m.modele.clone(), 12.0, 0.0, c(Base::Label), Align::G));
                self.ops.push(tx(x0 + w - 38.0, ly + 4.0, format!("{} · {}", crate::carte::eur(m.eur), compact(m.jetons)), 12.0, 0.0, c(Base::Secondaire), Align::D));
                ly += 20.0;
            }
        }
        self.y += h_sel + 14.0;
        // Légende : un point + l'icône + le nom de chaque fournisseur du graphique.
        let mut lx = x0 + 26.0;
        let mut presents: Vec<&str> = vec![];
        for jj in &t.jours {
            for (id, _) in &jj.par {
                if !presents.contains(&id.as_str()) {
                    presents.push(id);
                }
            }
        }
        for id in presents {
            let nom = self.cx.provs.iter().find(|p| p.id == id).map(|p| p.nom.clone()).unwrap_or_else(|| id.to_string());
            let largeur = 46.0 + nom.chars().count() as f64 * 6.4;
            if lx + largeur > x0 + w - 14.0 {
                lx = x0 + 26.0;
                self.y += 24.0;
            }
            self.ops.push(Op::Rect { r: r(lx, self.y + 6.0, 8.0, 8.0), rayon: 4.0, coul: crate::carte::couleur_marque(id) });
            self.ops.push(Op::Icone { r: r(lx + 14.0, self.y + 3.0, 14.0, 14.0), nom: crate::carte::nom_icone(id), coul: c(Base::Label) });
            self.ops.push(tx(lx + 34.0, self.y + 11.0, nom, 12.0, 0.0, c(Base::Label), Align::G));
            lx += largeur;
        }
        self.y += 30.0;
        self.carte_fin(carte);
        self.y += 18.0;
    }

    /// Tableau « Dépenses estimées par jour » : jour, fournisseurs, montant.
    fn tableau_jours(&mut self, t: &crate::tableau::Tableau, fr: bool) {
        use crate::tableau::jour_court;
        if t.jours.is_empty() {
            return;
        }
        let (x0, w) = (self.x0, self.w);
        let carte = self.carte_debut();
        self.y += 16.0;
        self.ops.push(tx(x0 + 14.0, self.y + 4.0, self.t("Daily estimated spend"), 14.0, 0.5, c(Base::Label), Align::G));
        self.y += 28.0;
        for (txt, x, al) in [(self.t("Day"), x0 + 14.0, Align::G), (self.t("Providers"), x0 + 130.0, Align::G), (self.t("Tracked tokens"), x0 + w - 150.0, Align::D), (self.t("Requests"), x0 + w - 84.0, Align::D), (self.t("Estimated spend"), x0 + w - 14.0, Align::D)] {
            self.ops.push(tx(x, self.y + 4.0, txt, 11.0, 0.0, c(Base::Secondaire), al));
        }
        self.y += 20.0;
        self.ops.push(Op::Ligne { x1: x0 + 12.0, x2: x0 + w - 12.0, y: self.y, coul: c(Base::Separateur) });
        for j in t.jours.iter().rev().take(14) {
            self.ops.push(tx(x0 + 14.0, self.y + 20.0, jour_court(&j.jour, fr), 13.0, 0.0, c(Base::Label), Align::G));
            for (k, (id, _)) in j.par.iter().take(6).enumerate() {
                self.ops.push(Op::Icone { r: r(x0 + 130.0 + k as f64 * 24.0, self.y + 11.0, 18.0, 18.0), nom: crate::carte::nom_icone(id), coul: crate::carte::couleur_marque(id) });
            }
            let jt = if j.jetons > 0.0 { compact(j.jetons) } else { "—".to_string() };
            let rq = if j.requetes > 0.0 { compact(j.requetes) } else { "—".to_string() };
            self.ops.push(tx(x0 + w - 150.0, self.y + 20.0, jt, 13.0, 0.0, c(Base::Label), Align::D));
            self.ops.push(tx(x0 + w - 84.0, self.y + 20.0, rq, 13.0, 0.0, c(Base::Label), Align::D));
            let montant = if j.total > 0.0 { crate::carte::eur(j.total) } else { "—".to_string() };
            self.ops.push(tx(x0 + w - 14.0, self.y + 20.0, montant, 13.0, 0.0, c(Base::Label), Align::D));
            self.y += 40.0;
            self.ops.push(Op::Ligne { x1: x0 + 12.0, x2: x0 + w - 12.0, y: self.y, coul: c(Base::Separateur) });
        }
        self.y += 8.0;
        self.carte_fin(carte);
        self.y += 18.0;
    }

    /// Activité (30 jours) et réglages du résumé des coûts, sous le tableau de bord.
    fn options_depenses(&mut self, exclus: &[String]) {
        let t = self.t("Token activity");
        let _ = t;
        let titre = self.t("activity_spend_title");
        self.titre(&titre);
        let total: f64 = self.cx.jours.iter().sum();
        let couverts = self.cx.jours.iter().filter(|x| **x > 0.0).count();
        let resume = format!("{} · {} {}/{}", crate::carte::eur(total), self.t("Coverage:"), couverts, self.cx.jours.len().max(1));
        let (x0, w) = (self.x0, self.w);
        let hauteur = 40.0 + 28.0 + 7.0 * 16.0 + 16.0;
        self.ops.push(Op::Rect { r: r(x0, self.y, w, hauteur), rayon: 10.0, coul: ca(Base::Label, 0.045) });
        self.ops.push(tx(x0 + 14.0, self.y + 18.0, resume, 13.0, 0.3, c(Base::Label), Align::G));
        let y_seg = self.y + 34.0;
        self.segments("activite_vue", x0 + 12.0, y_seg, 90.0, 13.0);
        if let Some(u) = self.cx.usage.filter(|u| !u.heatmap.is_empty() && !u.aujourdhui.is_empty()) {
            // Carte d'activité 365 jours (objet `usage`) : 53 semaines, lundi en haut, vue choisie.
            let cols = 53usize;
            let cases = crate::tableau::cellules_activite(&u.heatmap, &u.aujourdhui, cols);
            let mode = self.cx.v.texte("activite_vue");
            let plan = crate::tableau::plan_activite(&cases, &mode);
            let pas = (w - 28.0) / cols as f64;
            let (gx, gy) = (x0 + 14.0, y_seg + 52.0);
            let fr = self.cx.lang == Lang::Fr;
            if plan.vide {
                self.ops.push(tx(gx, gy + 30.0, self.t("No activity in the last 12 months"), 12.0, 0.0, c(Base::Secondaire), Align::G));
            } else if plan.colonnes.is_empty() {
                for (col, nom) in crate::tableau::mois_de_la_carte(&cases, fr) {
                    self.ops.push(tx(gx + col as f64 * pas, y_seg + 44.0, nom, 9.0, 0.0, c(Base::Secondaire), Align::G));
                }
                for cell in &cases {
                    self.ops.push(Op::Rect { r: r(gx + cell.col as f64 * pas, gy + cell.ligne as f64 * 14.0, (pas - 2.0).max(3.0), 12.0), rayon: 2.0, coul: niveau_activite(cell.niveau) });
                }
                // Légende « Less … More » à droite, sous la grille.
                let ly = gy + 7.0 * 14.0 + 9.0;
                let lx = x0 + w - 14.0 - 5.0 * 14.0 - 46.0;
                self.ops.push(tx(lx - 4.0, ly, self.t("Less"), 10.0, 0.0, c(Base::Secondaire), Align::D));
                for n in 0..5u8 {
                    self.ops.push(Op::Rect { r: r(lx + n as f64 * 14.0, ly - 6.0, 12.0, 12.0), rayon: 2.0, coul: niveau_activite(n) });
                }
                self.ops.push(tx(lx + 5.0 * 14.0 + 2.0, ly, self.t("More"), 10.0, 0.0, c(Base::Secondaire), Align::G));
            } else {
                let max = plan.colonnes.iter().cloned().fold(0.0, f64::max).max(1.0);
                let haut = 7.0 * 14.0 - 2.0;
                for (col, v) in plan.colonnes.iter().enumerate() {
                    let h = (v / max * haut).max(if *v > 0.0 { 2.0 } else { 0.0 });
                    self.ops.push(Op::Rect { r: r(gx + col as f64 * pas, gy + haut - h, (pas - 2.0).max(3.0), h), rayon: 2.0, coul: c(Base::Rgb(0.25, 0.77, 0.39)) });
                }
                let legende = self.t(plan.legende);
                self.ops.push(tx(gx, gy + 7.0 * 14.0 + 9.0, legende, 10.0, 0.0, c(Base::Secondaire), Align::G));
            }
            if plan.inconnu && !plan.vide {
                let n = cases.iter().filter(|c| !c.connu).count();
                let t = format!("{} · {}/{}", self.t("Unavailable"), n, cases.len());
                self.ops.push(tx(x0 + w - 14.0, y_seg + 14.0, t, 10.0, 0.0, c(Base::Secondaire), Align::D));
            }
        } else {
            let graphe = graphique(self.cx.jours, &self.cx.v.texte("activite_vue"), x0 + 14.0, y_seg + 38.0, w - 28.0, 7.0 * 16.0);
            self.ops.extend(graphe);
        }
        self.y += hauteur + 18.0;
        self.titre(&self.t("section_cost_summary"));
        let mut rangs = vec![Rang::Info(self.t("List-price equivalent — not a billing receipt."), String::new()), Rang::Reglage(id_de("cout_suivi") as usize)];
        for (i, (id, nom)) in self.cx.sources.iter().enumerate() {
            let on = !exclus.contains(id);
            rangs.push(Rang::Case2 { id: B_SOURCE + i as u16, titre: nom.clone(), actif: on });
        }
        self.groupe(rangs);
        self.groupe(vec![
            Rang::Bouton { id: L_COPIER_JSON, titre: self.t("Copy JSON"), sous: None, bouton: self.t("Copy JSON") },
            Rang::Bouton { id: L_EXPORTER_JSON, titre: self.t("Export JSON"), sous: None, bouton: self.t("Export JSON") },
            Rang::Bouton { id: L_PARTAGER, titre: self.t("Share Stats…"), sous: None, bouton: self.t("Share Stats…") },
        ]);
    }

    fn notifications(&mut self) {
        let t = self.t("section_alerts");
        self.titre(&t);
        let mut rangs: Vec<Rang> = ["notif_identifiants", "notif_epuise", "notif_seuils", "notif_rythme", "notif_remise", "notif_credits", "notif_avant_remise", "confettis"].iter().map(|c| Rang::Reglage(id_de(c) as usize)).collect();
        rangs.push(Rang::Bouton { id: L_ESSAI_NOTIF, titre: self.t("notif_test_title"), sous: Some(self.t("notif_test_subtitle")), bouton: self.t("notif_test_button") });
        self.groupe(rangs);
        let t = self.t("quota_warnings_title");
        self.titre(&t);
        // Seuils : case + deux menus par fenêtre, puis la note, dans un même cadre.
        let (x0, w) = (self.x0, self.w);
        let note = couper(&self.t("quota_warning_global_threshold_subtitle"), w - 28.0, 11.0);
        let hauteur = 2.0 * 34.0 + 10.0 + note.len() as f64 * 14.0 + 8.0;
        self.ops.push(Op::Rect { r: r(x0, self.y, w, hauteur), rayon: 10.0, coul: ca(Base::Label, 0.045) });
        for (n, (actif, avert, crit)) in [("seuil_session_actif", "seuil_session_avert", "seuil_session_crit"), ("seuil_hebdo_actif", "seuil_hebdo_avert", "seuil_hebdo_crit")].iter().enumerate() {
            let milieu = self.y + 22.0 + n as f64 * 34.0;
            let (ia, da) = def(actif).unwrap();
            self.case(0.0, milieu, &self.t(da.titre), self.cx.v.bool(actif));
            self.zones.push((r(x0, milieu - 15.0, 150.0, 30.0), Zone::Bascule(ia as u16)));
            for (cle, label_k, xl) in [(avert, "quota_warning_warning", x0 + 150.0), (crit, "quota_warning_critical", x0 + 340.0)] {
                let (i, d) = def(cle).unwrap();
                self.ops.push(tx(xl, milieu, self.t(label_k), 12.0, 0.0, c(Base::Secondaire), Align::G));
                let bx = xl + 74.0;
                self.ops.push(Op::Rect { r: r(bx, milieu - 12.0, 64.0, 24.0), rayon: 6.0, coul: ca(Base::Label, 0.08) });
                self.ops.push(tx(bx + 10.0, milieu, self.libelle_choix(d), 13.0, 0.0, c(Base::Label), Align::G));
                self.ops.push(Op::Icone { r: r(bx + 46.0, milieu - 6.0, 12.0, 12.0), nom: "sf:chevron.up.chevron.down".into(), coul: c(Base::Secondaire) });
                self.zones.push((r(bx, milieu - 12.0, 64.0, 24.0), Zone::Choix(i as u16)));
            }
        }
        for (k, l) in note.iter().enumerate() {
            self.ops.push(tx(x0 + 14.0, self.y + 2.0 * 34.0 + 12.0 + k as f64 * 14.0, l.clone(), 11.0, 0.0, c(Base::Secondaire), Align::G));
        }
        self.y += hauteur + 18.0;
        self.groupe(vec![Rang::Case(id_de("notif_son") as usize), Rang::Case(id_de("notif_texte") as usize)]);
    }

    fn barre(&mut self) {
        let t = self.t("section_icon");
        self.titre(&t);
        let rangs = ["barre_style", "barre_contraste", "barre_rythme_couleur", "signe_rythme", "barre_couleur_fournisseur", "icone_utilise", "surprise_me", "barre_taille", "barre_espace", "barre_chiffres_mono", "barre_libelles"].iter().map(|c| Rang::Reglage(id_de(c) as usize)).collect();
        self.groupe(rangs);
        let t = self.t("menu_bar_layout_title");
        self.titre(&t);
        self.disposition();
        let t = self.t("section_combined_icon");
        self.titre(&t);
        self.groupe(vec![Rang::Reglage(id_de("fusionner_icones") as usize), Rang::Reglage(id_de("source_icone") as usize)]);
    }

    /// Choix du fournisseur, aperçu, bande éditable et palette de jetons.
    fn disposition(&mut self) {
        let (x0, w) = (self.x0, self.w);
        let actif = self.cx.v.texte("barre_style") == "icone_pct";
        let fournisseur = self.cx.v.texte("barre_fournisseur");
        let nom_f = self.cx.provs.iter().find(|p| p.id == fournisseur).map(|p| p.nom.clone()).unwrap_or_else(|| self.t("All providers"));
        let ink = |a: bool| if a { c(Base::Label) } else { c(Base::Tertiaire) };
        let y_debut = self.y;
        let mut ops: Vec<Op> = vec![];
        let mut zones: Vec<(R, Zone)> = vec![];
        let mut y = y_debut + 18.0;
        // Ligne 1 : fournisseur à gauche, format à droite.
        ops.push(Op::Icone { r: r(x0 + 14.0, y - 8.0, 16.0, 16.0), nom: "sf:scope".into(), coul: ink(actif) });
        ops.push(tx(x0 + 38.0, y, nom_f.clone(), 13.0, 0.0, ink(actif), Align::G));
        ops.push(Op::Icone { r: r(x0 + 38.0 + nom_f.chars().count() as f64 * 7.2 + 8.0, y - 6.0, 12.0, 12.0), nom: "sf:chevron.down.circle".into(), coul: ink(actif) });
        ops.push(Op::Icone { r: r(x0 + w - 190.0, y - 6.0, 12.0, 12.0), nom: "sf:chevron.up.chevron.down".into(), coul: ink(actif) });
        ops.push(tx(x0 + w - 172.0, y, self.t("menu_bar_layout_preset_icon_percent"), 13.0, 0.0, ink(actif), Align::G));
        if actif {
            zones.push((r(x0 + 8.0, y - 14.0, 190.0, 28.0), Zone::Choix(CH_FOURNISSEUR)));
        }
        y += 34.0;
        ops.push(tx(x0 + 14.0, y, self.t("Default layout preview"), 11.0, 0.3, ink(actif), Align::G));
        y += 10.0;
        ops.push(Op::Rect { r: r(x0 + 12.0, y, w - 24.0, 34.0), rayon: 6.0, coul: ca(Base::Label, 0.05) });
        ops.push(tx(x0 + 24.0, y + 17.0, self.cx.jeton_apercu.to_string(), 13.0, 0.0, ink(actif), Align::G));
        y += 46.0;
        ops.push(tx(x0 + 14.0, y, self.t("Menu bar strip"), 11.0, 0.3, ink(actif), Align::G));
        y += 10.0;
        // Bande : jetons posés, en puces.
        let bande = crate::reglages::bande_portee(self.cx.v, &fournisseur);
        let idx_fond = ops.len();
        ops.push(Op::Rect { r: r(0.0, 0.0, 0.0, 0.0), rayon: 0.0, coul: ca(Base::Label, 0.0) });
        let (mut px, mut py) = (x0 + 20.0, y + 8.0);
        let mut rangees = 1;
        for (i, j) in bande.iter().enumerate() {
            let Some(def_j) = JETONS.iter().find(|x| x.0 == j) else { continue };
            let lib = self.t(def_j.2);
            let cw = 34.0 + lib.chars().count() as f64 * 6.4;
            if px + cw > x0 + w - 20.0 {
                px = x0 + 20.0;
                py += 30.0;
                rangees += 1;
            }
            let cap = r(px, py, cw, 24.0);
            ops.push(Op::Rect { r: cap, rayon: 12.0, coul: ca(Base::Label, if actif { 0.1 } else { 0.05 }) });
            ops.push(Op::Icone { r: r(px + 8.0, py + 6.0, 12.0, 12.0), nom: format!("sf:{}", def_j.3), coul: ink(actif) });
            ops.push(tx(px + 26.0, py + 12.0, lib, 12.0, 0.0, ink(actif), Align::G));
            if actif {
                zones.push((cap, Zone::Jeton(J_POSE + i as u16)));
            }
            px += cw + 6.0;
        }
        let h_bande = 16.0 + rangees as f64 * 30.0;
        ops[idx_fond] = Op::Rect { r: r(x0 + 12.0, y, w - 24.0, h_bande), rayon: 8.0, coul: ca(Base::Accent, 0.07) };
        y += h_bande + 10.0;
        // Disposition propre au fournisseur : retour à celle de tous les fournisseurs.
        if actif && crate::reglages::bandes_fournisseur(self.cx.v).iter().any(|(i, _)| *i == fournisseur) {
            let rl = self.t("menu_bar_layout_use_all");
            let bw = 24.0 + rl.chars().count() as f64 * 6.6;
            let b = r(x0 + 14.0, y, bw, 24.0);
            ops.push(Op::Rect { r: b, rayon: 6.0, coul: ca(Base::Label, 0.1) });
            ops.push(tx(b.x + bw / 2.0, b.y + 12.0, rl, 12.0, 0.0, c(Base::Label), Align::C));
            zones.push((b, Zone::BandeToutes));
            y += 34.0;
        }
        // Palette.
        for (g, titre_g) in GROUPES_JETONS {
            ops.push(tx(x0 + 14.0, y + 6.0, self.t(titre_g), 11.0, 0.3, ink(actif), Align::G));
            y += 20.0;
            let (mut px, mut py) = (x0 + 14.0, y);
            for (n, (id, grp, cle, sym)) in JETONS.iter().enumerate() {
                if grp != g {
                    continue;
                }
                let lib = self.t(cle);
                let cw = 34.0 + lib.chars().count() as f64 * 6.4;
                if px + cw > x0 + w - 14.0 {
                    px = x0 + 14.0;
                    py += 30.0;
                }
                let cap = r(px, py, cw, 24.0);
                ops.push(Op::Rect { r: cap, rayon: 12.0, coul: ca(Base::Label, if actif { 0.1 } else { 0.05 }) });
                ops.push(Op::Icone { r: r(px + 8.0, py + 6.0, 12.0, 12.0), nom: format!("sf:{sym}"), coul: ink(actif) });
                ops.push(tx(px + 26.0, py + 12.0, lib, 12.0, 0.0, ink(actif), Align::G));
                if actif {
                    zones.push((cap, Zone::Jeton(n as u16)));
                }
                let _ = id;
                px += cw + 6.0;
            }
            y = py + 34.0;
        }
        let hauteur = y - y_debut + 4.0;
        self.ops.push(Op::Rect { r: r(x0, y_debut, w, hauteur), rayon: 10.0, coul: ca(Base::Label, 0.045) });
        self.ops.extend(ops);
        self.zones.extend(zones);
        self.y = y_debut + hauteur + 8.0;
        if actif {
            self.conditionnels_ui();
        }
        let note = if actif { self.t("menu_bar_layout_footer") } else { self.t("menu_bar_layout_footer_requires_icon_and_percent").replace("%@", &self.t("menu_bar_style_icon_percent")) };
        self.note(&note);
    }

    /// Bibliothèque de conditionnels et éditeur (CodexBar : `MenuBarLayoutEditor` / `ConditionalEditor`).
    fn conditionnels_ui(&mut self) {
        use crate::conditions::*;
        let (x0, w) = (self.x0, self.w);
        let lib = crate::reglages::conditionnels(self.cx.v);
        let edition = Edition::depuis_texte(&self.cx.v.texte("cond_edition"));
        let t = self.t("menu_bar_layout_token_conditional");
        self.titre(&t);
        let mut y = self.y + 6.0;
        let bouton = |ops: &mut Vec<Op>, zones: &mut Vec<(R, Zone)>, x: f64, y: f64, lib_: String, z: Zone| -> f64 {
            let bw = 20.0 + lib_.chars().count() as f64 * 6.6;
            let b = r(x, y, bw, 24.0);
            ops.push(Op::Rect { r: b, rayon: 6.0, coul: ca(Base::Label, 0.1) });
            ops.push(tx(x + bw / 2.0, y + 12.0, lib_, 12.0, 0.0, c(Base::Label), Align::C));
            zones.push((b, z));
            bw + 6.0
        };
        let (mut ops, mut zones): (Vec<Op>, Vec<(R, Zone)>) = (vec![], vec![]);
        if lib.is_empty() {
            ops.push(tx(x0 + 14.0, y + 14.0, self.t("menu_bar_layout_conditional_none"), 12.0, 0.0, c(Base::Secondaire), Align::G));
            y += 34.0;
        }
        for (i, cd) in lib.iter().enumerate() {
            ops.push(tx(x0 + 14.0, y + 12.0, cd.nom.clone(), 13.0, 0.3, c(Base::Label), Align::G));
            let mut x = x0 + 14.0;
            y += 26.0;
            for (texte, act) in [(self.t("menu_bar_layout_conditional_edit"), C_EDITER), (self.t("menu_bar_layout_conditional_duplicate"), C_DUPLIQUER), (self.t("menu_bar_layout_conditional_remove"), C_RETIRER), (format!("+ {}", self.t("Menu bar strip")), C_BANDE)] {
                x += bouton(&mut ops, &mut zones, x, y, texte, Zone::Cond(act, i as u8));
            }
            y += 34.0;
        }
        bouton(&mut ops, &mut zones, x0 + 14.0, y, self.t("menu_bar_layout_conditional_add"), Zone::Cond(C_NOUVEAU, 0));
        y += 34.0;
        if let Some(e) = &edition {
            let b = &e.brouillon;
            ops.push(Op::Ligne { x1: x0 + 14.0, x2: x0 + w - 14.0, y, coul: c(Base::Separateur) });
            y += 20.0;
            ops.push(tx(x0 + 14.0, y, self.t("menu_bar_layout_conditional_name"), 12.0, 0.4, c(Base::Label), Align::G));
            let nom = if b.nom.is_empty() { self.t("menu_bar_layout_conditional_name_placeholder") } else { b.nom.clone() };
            let ch = r(x0 + 90.0, y - 12.0, w - 120.0, 24.0);
            ops.push(Op::Rect { r: ch, rayon: 6.0, coul: ca(Base::Label, 0.08) });
            ops.push(tx(ch.x + 8.0, y, nom, 12.0, 0.0, c(if b.nom.is_empty() { Base::Tertiaire } else { Base::Label }), Align::G));
            zones.push((ch, Zone::Cond(C_NOM, 0)));
            y += 22.0;
            if e.nom_refuse {
                ops.push(tx(x0 + 90.0, y, self.t("menu_bar_layout_conditional_name_error"), 11.0, 0.0, c(Base::Rouge), Align::G));
                y += 18.0;
            }
            ops.push(tx(x0 + 14.0, y + 12.0, self.t("menu_bar_layout_conditional_if"), 12.0, 0.4, c(Base::Label), Align::G));
            y += 26.0;
            for (i, k) in b.conditions.iter().enumerate() {
                let mut x = x0 + 14.0;
                if i > 0 {
                    let l = if k.lien == Lien::Et { self.t("menu_bar_layout_conditional_and") } else { self.t("menu_bar_layout_conditional_or") };
                    x += bouton(&mut ops, &mut zones, x, y, l, Zone::Cond(C_LIEN, i as u8));
                }
                let metrique = match k.metrique.as_str() { "session" => self.t("Session"), "hebdo" => self.t("Weekly"), "auto" => self.t("Auto"), "remise_dans" => self.t("menu_bar_layout_token_resets_in"), _ => self.t("menu_bar_layout_token_auto_pace") };
                x += bouton(&mut ops, &mut zones, x, y, metrique, Zone::Cond(C_METRIQUE, i as u8));
                let sens = if k.sens == Sens::Utilise { self.t("menu_bar_layout_conditional_used") } else { self.t("menu_bar_layout_conditional_remaining") };
                x += bouton(&mut ops, &mut zones, x, y, sens, Zone::Cond(C_SENS, i as u8));
                let cmp = match k.cmp { Cmp::Sup => ">", Cmp::Inf => "<", Cmp::SupEgal => "≥", Cmp::InfEgal => "≤" };
                x += bouton(&mut ops, &mut zones, x, y, cmp.to_string(), Zone::Cond(C_CMP, i as u8));
                x += bouton(&mut ops, &mut zones, x, y, "−".to_string(), Zone::Cond(C_SEUIL_MOINS, i as u8));
                x += bouton(&mut ops, &mut zones, x, y, format!("{}", k.seuil), Zone::Cond(C_SEUIL_SAISIE, i as u8));
                x += bouton(&mut ops, &mut zones, x, y, "+".to_string(), Zone::Cond(C_SEUIL_PLUS, i as u8));
                bouton(&mut ops, &mut zones, x, y, "×".to_string(), Zone::Cond(C_SUPP_COND, i as u8));
                y += 32.0;
            }
            bouton(&mut ops, &mut zones, x0 + 14.0, y, self.t("menu_bar_layout_conditional_add_condition"), Zone::Cond(C_AJOUT_COND, 0));
            y += 40.0;
            for (titre, liste, retirer, ajout) in [(self.t("menu_bar_layout_conditional_then"), &b.alors, C_ALORS_RETIRER, C_ALORS_AJOUT), (self.t("menu_bar_layout_conditional_else"), &b.sinon, C_SINON_RETIRER, C_SINON_AJOUT)] {
                ops.push(tx(x0 + 14.0, y, titre, 12.0, 0.4, c(Base::Label), Align::G));
                y += 14.0;
                let mut x = x0 + 14.0;
                for (i, j) in liste.iter().enumerate() {
                    let lib_ = JETONS.iter().find(|d| d.0 == j).map(|d| self.t(d.2)).unwrap_or_else(|| j.clone());
                    if x + 30.0 + lib_.chars().count() as f64 * 6.6 > x0 + w - 14.0 {
                        x = x0 + 14.0;
                        y += 30.0;
                    }
                    x += bouton(&mut ops, &mut zones, x, y, format!("{lib_} ×"), Zone::Cond(retirer, i as u8));
                }
                y += 34.0;
                let (mut px, mut py) = (x0 + 14.0, y);
                for (n, (_, _, cle, _)) in JETONS.iter().enumerate() {
                    let lib_ = self.t(cle);
                    let cw = 20.0 + lib_.chars().count() as f64 * 6.6 + 6.0;
                    if px + cw > x0 + w - 14.0 {
                        px = x0 + 14.0;
                        py += 30.0;
                    }
                    let cap = r(px, py, cw - 6.0, 24.0);
                    ops.push(Op::Rect { r: cap, rayon: 12.0, coul: ca(Base::Label, 0.05) });
                    ops.push(tx(px + (cw - 6.0) / 2.0, py + 12.0, lib_, 11.0, 0.0, c(Base::Secondaire), Align::C));
                    zones.push((cap, Zone::Cond(ajout, n as u8)));
                    px += cw;
                }
                y = py + 40.0;
            }
            let mut x = x0 + 14.0;
            x += bouton(&mut ops, &mut zones, x, y, self.t("Cancel"), Zone::Cond(C_ANNULER, 0));
            bouton(&mut ops, &mut zones, x, y, self.t("menu_bar_layout_conditional_save"), Zone::Cond(C_ENREGISTRER, 0));
            y += 40.0;
        }
        self.ops.push(Op::Rect { r: r(x0, self.y, w, y - self.y), rayon: 10.0, coul: ca(Base::Label, 0.045) });
        self.ops.extend(ops);
        self.zones.extend(zones);
        self.y = y + 8.0;
    }

    fn menu(&mut self) {
        let t = self.t("section_usage");
        self.titre(&t);
        let rangs = ["remplissage", "marqueurs_alerte", "afficher_rythme", "heures_remise", "survol_cartes", "jours_ouvres", "ticks_jours", "liens_changelog"].iter().map(|c| Rang::Reglage(id_de(c) as usize)).collect();
        self.groupe(rangs);
        let t = self.t("section_content");
        self.titre(&t);
        let rangs = ["vue_apercu", "afficher_credits", "rouvrir_apercu"].iter().map(|c| Rang::Reglage(id_de(c) as usize)).collect();
        self.groupe(rangs);
        let t = self.t("section_cost_summary");
        self.titre(&t);
        let rangs = ["cout_suivi", "cout_style", "cout_jours", "cout_graphe_mode", "cout_comparaison"].iter().map(|c| Rang::Reglage(id_de(c) as usize)).collect();
        self.groupe(rangs);
    }

    fn avance(&mut self) {
        let t = self.t("section_privacy");
        self.titre(&t);
        self.groupe(vec![Rang::Reglage(id_de("masquer_infos") as usize)]);
        let t = self.t("section_relay");
        self.titre(&t);
        self.groupe(vec![
            Rang::Info(self.t("relay_state"), self.cx.relais.to_string()),
            Rang::Info(self.t("relay_frequency"), self.t("relay_every_5")),
            Rang::Bouton { id: L_JOURNAL, titre: self.t("relay_log"), sous: Some("~/Library/Logs/grignote-menu.log".into()), bouton: self.t("relay_open") },
        ]);
        let t = self.t("section_server");
        self.titre(&t);
        self.groupe(vec![
            Rang::Bouton { id: L_SERVEUR, titre: self.t("server_settings"), sous: Some(self.t("server_settings_sub")), bouton: self.t("relay_open") },
            Rang::Bouton { id: L_AFFICHAGE, titre: self.t("server_display"), sous: None, bouton: self.t("relay_open") },
            Rang::Bouton { id: L_FOURNISSEURS, titre: self.t("server_hidden"), sous: None, bouton: self.t("relay_open") },
        ]);
        let t = self.t("section_diagnostics");
        self.titre(&t);
        self.groupe(vec![Rang::Reglage(id_de("debug") as usize)]);
        if self.cx.v.bool("debug") {
            self.groupe(vec![Rang::Info(self.t("debug_log"), "grignote-menu.log".into()), Rang::Info(self.t("debug_version"), format!("{} ({})", self.cx.version, self.cx.build))]);
        }
    }

    fn apropos(&mut self) {
        let (x0, w) = (self.x0, self.w);
        let h = 150.0;
        self.ops.push(Op::Rect { r: r(x0, self.y, w, h), rayon: 12.0, coul: ca(Base::Label, 0.045) });
        let cx = x0 + w / 2.0;
        self.ops.push(Op::Rect { r: r(cx - 30.0, self.y + 14.0, 60.0, 60.0), rayon: 14.0, coul: c(Base::Rgb(0.13, 0.55, 0.38)) });
        self.ops.push(Op::Icone { r: r(cx - 20.0, self.y + 24.0, 40.0, 40.0), nom: "sf:chart.bar.fill".into(), coul: c(Base::Blanc) });
        self.ops.push(tx(cx, self.y + 90.0, "Grignote Menu", 15.0, 0.3, c(Base::Label), Align::C));
        self.ops.push(tx(cx, self.y + 109.0, format!("{} ({})", self.t("version_format").replace("%@", self.cx.version), self.cx.build), 12.0, 0.0, c(Base::Secondaire), Align::C));
        self.ops.push(tx(cx, self.y + 125.0, self.t("built_format").replace("%@", &self.cx.build_date()), 11.0, 0.0, c(Base::Secondaire), Align::C));
        self.ops.push(tx(cx, self.y + 140.0, self.t("about_tagline_grignote"), 10.0, 0.0, c(Base::Secondaire), Align::C));
        self.y += h + 14.0;
        let t = self.t("section_updates");
        self.titre(&t);
        self.groupe(vec![Rang::Info(self.t("updates_by_fleet"), String::new()), Rang::Info(self.t("version_format").replace("%@", self.cx.version), self.cx.build.to_string())]);
        self.titre("Links");
        // Liens de déploiement : présents seulement si l'adresse est configurée (config.rs).
        let ouvrir = self.t("relay_open");
        let a_lien = |cle: &str| crate::config::obtenir(cle).is_some();
        let mut liens = Vec::new();
        if a_lien("serveur_url") {
            liens.push(Rang::Bouton { id: L_DEPOT, titre: self.t("link_grignote"), sous: None, bouton: ouvrir.clone() });
        }
        if a_lien("depot_url") {
            let titre = crate::config::obtenir("depot_libelle").unwrap_or_else(|| self.t("link_source"));
            liens.push(Rang::Bouton { id: L_SOURCE, titre, sous: None, bouton: ouvrir.clone() });
        }
        if a_lien("notes_url") {
            liens.push(Rang::Bouton { id: L_NOTES, titre: self.t("link_release_notes"), sous: Some(self.t("link_release_notes_sub").replace("%@", self.cx.version)), bouton: ouvrir.clone() });
        }
        if a_lien("etat_url") {
            liens.push(Rang::Bouton { id: L_ETAT, titre: self.t("link_status"), sous: None, bouton: ouvrir.clone() });
        }
        liens.push(Rang::Bouton { id: L_CODEXBAR, titre: self.t("link_acknowledgements"), sous: Some(self.t("acknowledgements_codexbar")), bouton: ouvrir });
        self.groupe(liens);
    }

    fn fournisseur(&mut self, i: usize) {
        let Some(p) = self.cx.provs.get(i) else { return };
        let (x0, w) = (self.x0, self.w);
        let h = 64.0;
        self.ops.push(Op::Rect { r: r(x0, self.y, w, h), rayon: 12.0, coul: ca(Base::Label, 0.045) });
        self.ops.push(Op::Icone { r: r(x0 + 16.0, self.y + 16.0, 32.0, 32.0), nom: crate::carte::nom_icone(&p.id), coul: c(Base::Label) });
        self.ops.push(tx(x0 + 60.0, self.y + 24.0, p.nom.clone(), 15.0, 0.3, c(Base::Label), Align::G));
        let sous = [p.plan.clone(), p.compte.clone().map(|c| if self.cx.v.bool("masquer_infos") { masquer_email(&c) } else { c })].into_iter().flatten().collect::<Vec<_>>().join(" · ");
        self.ops.push(tx(x0 + 60.0, self.y + 44.0, if sous.is_empty() { p.maj.clone() } else { sous }, 12.0, 0.0, c(Base::Secondaire), Align::G));
        self.y += h + 18.0;
        let mut ident = vec![Rang::Info(self.t("State"), if !p.present { self.t("provider_not_reported") } else if p.masque { self.t("Disabled") } else { self.t("Enabled") })];
        if let Some(cpt) = &p.compte {
            ident.push(Rang::Info(self.t("Account"), if self.cx.v.bool("masquer_infos") { masquer_email(cpt) } else { cpt.clone() }));
        }
        if let Some(pl) = &p.plan {
            ident.push(Rang::Info(self.t("Plan"), pl.clone()));
        }
        if p.present {
            ident.push(Rang::Bouton { id: L_ACTUALISER, titre: self.t("Refresh"), sous: None, bouton: self.t("Refresh") });
        }
        self.groupe(ident);
        let t = self.t("section_options");
        self.titre(&t);
        let n = self.cx.provs.len();
        let mut rangs = vec![Rang::Bascule { id: B_PROV + i as u16, titre: self.t("provider_show_in_menu"), actif: !p.masque && p.present }];
        if p.present {
            rangs.push(Rang::Bouton { id: L_PROV_HAUT + i as u16, titre: self.t("provider_move_up"), sous: None, bouton: "↑".into() });
            rangs.push(Rang::Bouton { id: L_PROV_BAS + i as u16, titre: self.t("provider_move_down"), sous: None, bouton: "↓".into() });
        }
        let _ = n;
        self.groupe(rangs);
        let t = self.t("section_usage");
        self.titre(&t);
        let mut info = vec![Rang::Info(self.t("provider_updated"), p.maj.clone())];
        if let Some(e) = &p.erreur {
            info.push(Rang::Info(self.t("provider_error"), e.clone()));
        }
        for (l, v) in &p.lignes {
            info.push(Rang::Info(l.clone(), v.clone()));
        }
        if !p.present {
            info = vec![Rang::Info(self.t("provider_not_reported"), String::new())];
        }
        self.groupe(info);
        if p.present && !p.fenetres.is_empty() {
            let t = self.t("Visible usage items");
            self.titre(&t);
            let mut rangs: Vec<Rang> = p.fenetres.iter().enumerate().map(|(j, (nom, _))| Rang::Case2 { id: B_FEN + (i * 16 + j) as u16, titre: nom.clone(), actif: !p.masquees.contains(nom) }).collect();
            rangs.push(Rang::Bouton { id: L_PROV_FEN_RAZ + i as u16, titre: self.t("Restore Defaults"), sous: None, bouton: self.t("Restore Defaults") });
            self.groupe(rangs);
            self.note(&self.t("Choose which usage rows appear in this provider's menu, Settings preview, and Overview."));
        }
        if p.present && p.fenetres.len() >= 2 {
            let t = self.t("menu_bar_metric_title");
            self.titre(&t);
            let (x0, w) = (self.x0, self.w);
            self.ops.push(Op::Rect { r: r(x0, self.y, w, 52.0), rayon: 10.0, coul: ca(Base::Label, 0.045) });
            self.ops.push(tx(x0 + 12.0, self.y + 26.0, self.t("menu_bar_metric_title"), 13.0, 0.3, c(Base::Label), Align::G));
            let mut noms = vec![self.t("metric_pref_automatic")];
            noms.extend(p.fenetres.iter().take(3).map(|f| match f.0.as_str() {
                "Session" => self.t("Session"),
                "Weekly" => self.t("quota_warning_weekly_capitalized"),
                autre => autre.to_string(),
            }));
            let cw = 84.0;
            let sx = x0 + w - 12.0 - cw * noms.len() as f64;
            self.ops.push(Op::Rect { r: r(sx, self.y + 13.0, cw * noms.len() as f64, 26.0), rayon: 7.0, coul: ca(Base::Label, 0.09) });
            for (k, nom) in noms.iter().enumerate() {
                let cell = r(sx + k as f64 * cw, self.y + 13.0, cw, 26.0);
                if k == p.metrique {
                    self.ops.push(Op::Rect { r: r(cell.x + 2.0, cell.y + 2.0, cw - 4.0, 22.0), rayon: 5.0, coul: ca(Base::Label, 0.16) });
                }
                self.ops.push(tx(cell.x + cw / 2.0, cell.y + 13.0, nom.clone(), 12.0, 0.0, c(Base::Label), Align::C));
                self.zones.push((cell, Zone::Metrique(i as u8, k as u8)));
            }
            self.y += 60.0;
            self.note(&self.t("menu_bar_metric_subtitle"));
        }
        self.accent(i);
        self.alertes(i);
        let t = self.t("credentials_help_title");
        self.titre(&t);
        let aide = crate::config::obtenir("aide_secrets").unwrap_or_else(|| self.t("credentials_help"));
        self.groupe(vec![Rang::Info(aide, String::new())]);
        self.groupe(vec![Rang::Bouton { id: L_PROV_OUVRIR + i as u16, titre: self.t("server_hidden"), sous: Some(self.t("server_settings_sub")), bouton: self.t("relay_open") }]);
    }
}

impl Colonne<'_> {
    /// Couleur d'accent : champ hexadécimal (natif en vrai, dessiné en capture), pastille, retour au défaut.
    fn accent(&mut self, i: usize) {
        let p = &self.cx.provs[i];
        let t = self.t("provider_accent_color_title");
        self.titre(&t);
        let (x0, w) = (self.x0, self.w);
        let h = 52.0;
        self.ops.push(Op::Rect { r: r(x0, self.y, w, h), rayon: 10.0, coul: ca(Base::Label, 0.045) });
        let champ = r(x0 + 12.0, self.y + 13.0, 92.0, 26.0);
        self.ops.push(Op::Rect { r: champ, rayon: 6.0, coul: ca(Base::Label, 0.07) });
        if self.cx.dessiner_recherche {
            self.ops.push(tx(champ.x + 8.0, champ.y + 13.0, p.accent.clone(), 13.0, 0.0, c(Base::Label), Align::G));
        }
        self.hex = Some(champ);
        let (rr, gg, bb) = crate::carte::hex_coul(&p.accent).map(|k| match k.base { Base::Rgb(a, b, c) => (a, b, c), _ => (0.5, 0.5, 0.5) }).unwrap_or((0.5, 0.5, 0.5));
        let pastille = r(champ.x + champ.w + 10.0, self.y + 14.0, 44.0, 24.0);
        self.ops.push(Op::Rect { r: pastille, rayon: 12.0, coul: c(Base::Rgb(rr, gg, bb)) });
        self.zones.push((pastille, Zone::Accent(i as u8)));
        if p.accent_perso {
            let l = self.t("provider_accent_color_reset");
            let bw = 20.0 + l.chars().count() as f64 * 7.0;
            let cadre = r(x0 + w - 12.0 - bw, self.y + 13.0, bw, 26.0);
            self.ops.push(Op::Rect { r: cadre, rayon: 7.0, coul: ca(Base::Label, 0.1) });
            self.ops.push(tx(cadre.x + bw / 2.0, cadre.y + 13.0, l, 12.0, 0.0, c(Base::Label), Align::C));
            self.zones.push((cadre, Zone::AccentRaz(i as u8)));
        }
        self.y += h + 4.0;
        self.note(&self.t("provider_accent_color_footer"));
    }

    /// « Avertissement 50 %, Critique 20 % » ou « Désactivé ».
    fn texte_seuil(&self, s: crate::reglages::Seuil) -> String {
        match s {
            Some((a, k)) => format!("{} {} %, {} {} %", self.t("quota_warning_warning"), a.round(), self.t("quota_warning_critical"), k.round()),
            None => self.t("quota_warning_off"),
        }
    }

    /// Alertes de quota par fenêtre : Global / Personnalisé / Désactivé, seuils propres.
    fn alertes(&mut self, i: usize) {
        use crate::reglages::{seuils, Alerte};
        let p = &self.cx.provs[i];
        let t = self.t("quota_warnings_title");
        self.titre(&t);
        let glob = seuils(self.cx.v);
        let (x0, w) = (self.x0, self.w);
        let hauteurs: Vec<f64> = p.fenetres.iter().map(|(_, m)| if matches!(m, Alerte::Perso(..)) { 84.0 } else { 64.0 }).collect();
        let total: f64 = hauteurs.iter().sum();
        self.ops.push(Op::Rect { r: r(x0, self.y, w, total), rayon: 10.0, coul: ca(Base::Label, 0.045) });
        let mut ry = self.y;
        for (j, ((nom, mode), h)) in p.fenetres.iter().zip(&hauteurs).enumerate() {
            let milieu = ry + 24.0;
            let libelle = match nom.as_str() {
                "Session" => self.t("Session"),
                "Weekly" => self.t("quota_warning_weekly_capitalized"),
                autre => autre.to_string(),
            };
            self.ops.push(tx(x0 + 12.0, milieu, libelle, 13.0, 0.3, c(Base::Label), Align::G));
            let sx = x0 + 150.0;
            let seg = r(sx, milieu - 13.0, 252.0, 26.0);
            self.ops.push(Op::Rect { r: seg, rayon: 7.0, coul: ca(Base::Label, 0.09) });
            let actif = match mode { Alerte::Global => 0, Alerte::Perso(..) => 1, Alerte::Off => 2 };
            for (k, cle) in [k("quota_warning_global"), k("Custom"), k("quota_warning_off")].iter().enumerate() {
                let cell = r(sx + k as f64 * 84.0, seg.y, 84.0, 26.0);
                if k == actif {
                    self.ops.push(Op::Rect { r: r(cell.x + 2.0, cell.y + 2.0, cell.w - 4.0, cell.h - 4.0), rayon: 5.0, coul: ca(Base::Label, 0.16) });
                }
                self.ops.push(tx(cell.x + 42.0, cell.y + 13.0, self.t(cle), 12.0, 0.0, c(Base::Label), Align::C));
                self.zones.push((cell, Zone::Alerte(i as u8, j as u8, k as u8)));
            }
            if matches!(mode, Alerte::Global) {
                let s = crate::reglages::seuil_fenetre(glob, &[], &p.id, nom, j);
                let txt = self.t("quota_warning_inherited").replace("%@", &self.texte_seuil(s));
                self.ops.push(tx(sx + 2.0, milieu + 28.0, txt, 11.0, 0.0, c(Base::Secondaire), Align::G));
            }
            if let Alerte::Perso(a, kk) = mode {
                let y2 = ry + 62.0;
                let mut x = x0 + 150.0;
                for (n, (cle, v)) in [(k("quota_warning_warning"), a), (k("quota_warning_critical"), kk)].iter().enumerate() {
                    let l = self.t(cle);
                    self.ops.push(tx(x, y2, l.clone(), 12.0, 0.0, c(Base::Secondaire), Align::G));
                    x += 12.0 + l.chars().count() as f64 * 6.4;
                    let boite = r(x, y2 - 12.0, 64.0, 24.0);
                    self.ops.push(Op::Rect { r: boite, rayon: 6.0, coul: ca(Base::Label, 0.09) });
                    self.ops.push(tx(boite.x + 10.0, y2, format!("{}", v.round()), 13.0, 0.0, c(Base::Label), Align::G));
                    self.ops.push(Op::Icone { r: r(boite.x + 44.0, boite.y + 6.0, 12.0, 12.0), nom: "sf:chevron.up.chevron.down".into(), coul: c(Base::Secondaire) });
                    self.zones.push((boite, Zone::AlerteVal(i as u8, j as u8, n as u8)));
                    self.ops.push(tx(boite.x + 72.0, y2, "%", 12.0, 0.0, c(Base::Secondaire), Align::G));
                    x += 64.0 + 40.0;
                }
            }
            ry += h;
            if j + 1 < p.fenetres.len() {
                self.ops.push(Op::Ligne { x1: x0 + 12.0, x2: x0 + w - 12.0, y: ry, coul: c(Base::Separateur) });
            }
        }
        self.y += total + 4.0;
        self.note(&self.t("quota_warning_provider_inherits"));
    }
}

impl Ctx<'_> {
    fn build_date(&self) -> String {
        self.build.to_string()
    }
}

/// Graphique d'activité : jours (carrés d'intensité, colonnes de 7), semaines ou cumul (barres).
/// Teinte d'une case de la carte d'activité (niveau 0 à 4).
fn niveau_activite(n: u8) -> Coul {
    match n {
        0 => ca(Base::Label, 0.07),
        1 => c(Base::Rgb(0.62, 0.89, 0.61)),
        2 => c(Base::Rgb(0.25, 0.77, 0.39)),
        3 => c(Base::Rgb(0.15, 0.6, 0.27)),
        _ => c(Base::Rgb(0.08, 0.43, 0.2)),
    }
}

pub fn graphique(jours: &[f64], mode: &str, x: f64, y: f64, w: f64, h: f64) -> Vec<Op> {
    let mut ops = vec![];
    let max = jours.iter().cloned().fold(0.0, f64::max);
    let niveau = |v: f64| -> Coul {
        if v <= 0.0 || max <= 0.0 {
            return ca(Base::Label, 0.07);
        }
        let q = v / max;
        let vert = if q < 0.25 { (0.62, 0.89, 0.61) } else if q < 0.5 { (0.25, 0.77, 0.39) } else if q < 0.75 { (0.15, 0.6, 0.27) } else { (0.08, 0.43, 0.2) };
        c(Base::Rgb(vert.0, vert.1, vert.2))
    };
    match mode {
        "semaine" | "cumul" => {
            let valeurs: Vec<f64> = if mode == "semaine" {
                jours.chunks(7).map(|s| s.iter().sum()).collect()
            } else {
                let mut acc = 0.0;
                jours.iter().map(|v| { acc += v; acc }).collect()
            };
            let m = valeurs.iter().cloned().fold(0.0, f64::max).max(0.01);
            let n = valeurs.len().max(1) as f64;
            let bw = (w / n - 3.0).clamp(4.0, 40.0);
            for (i, v) in valeurs.iter().enumerate() {
                let bh = (v / m * h).max(2.0);
                ops.push(Op::Rect { r: r(x + i as f64 * (bw + 3.0), y + h - bh, bw, bh), rayon: 2.0, coul: c(Base::Rgb(0.25, 0.77, 0.39)) });
            }
        }
        _ => {
            for (i, v) in jours.iter().enumerate() {
                let (col, ligne) = (i / 7, i % 7);
                ops.push(Op::Rect { r: r(x + col as f64 * 16.0, y + ligne as f64 * 16.0, 13.0, 13.0), rayon: 3.0, coul: niveau(*v) });
            }
        }
    }
    ops
}

/// Volets visibles pour la recherche (indices dans `VOLETS`) et fournisseurs filtrés, dans l'ordre.
pub fn filtrer(cx: &Ctx) -> (Vec<usize>, Vec<usize>) {
    let mots: Vec<String> = cx.recherche.split_whitespace().map(normaliser).collect();
    let ok = |champ: &str| {
        let n = normaliser(champ);
        mots.iter().all(|m| n.contains(m.as_str()))
    };
    let volets = (0..VOLETS.len()).filter(|i| mots.is_empty() || ok(&t(VOLETS[*i].0, cx.lang))).collect();
    let ids: Vec<String> = cx.provs.iter().map(|p| p.id.clone()).collect();
    let masques: Vec<String> = cx.provs.iter().filter(|p| p.masque || !p.present).map(|p| p.id.clone()).collect();
    let ordre = cx.v.liste("ordre_local");
    let tri = cx.v.bool("tri_alpha");
    let mut rang: Vec<String> = ordonner(&ids, &ordre, &masques, cx.v.bool("seulement_actifs"));
    if tri {
        rang.sort_by_key(|id| {
            let p = cx.provs.iter().find(|p| &p.id == id);
            (!p.map(|p| p.actif()).unwrap_or(false), normaliser(p.map(|p| p.nom.as_str()).unwrap_or("")))
        });
    }
    let provs = rang.iter().filter_map(|id| cx.provs.iter().position(|p| &p.id == id)).filter(|i| mots.is_empty() || ok(&cx.provs[*i].nom)).collect();
    (volets, provs)
}
/// Minuscules sans diacritiques courants (la recherche de CodexBar ignore casse et accents).
pub fn normaliser(s: &str) -> String {
    s.chars()
        .map(|ch| match ch {
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' => 'e',
            'à' | 'â' | 'ä' | 'À' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            x => x.to_ascii_lowercase(),
        })
        .collect()
}

pub struct Rendu {
    pub vue: Vue,
    /// Défilement maximal du contenu et de la barre latérale.
    pub defil_max: f64,
    pub barre_max: f64,
    /// Cadre (fenêtre) du champ hexadécimal de la couleur d'accent, s'il est visible.
    pub champ_hex: Option<R>,
}

pub fn titre_volet(cx: &Ctx) -> String {
    match cx.volet {
        Volet::Reglage(i) => t(VOLETS[(i as usize).min(VOLETS.len() - 1)].0, cx.lang),
        Volet::Fournisseur(i) => cx.provs.get(i as usize).map(|p| p.nom.clone()).unwrap_or_default(),
    }
}

pub fn rendre(cx: &Ctx) -> Rendu {
    let bar = if cx.barre_visible { BARRE } else { 0.0 };
    let x0 = bar + 20.0;
    let w = LARGEUR - x0 - 16.0;
    // Contenu, en coordonnées de colonne.
    let mut col = Colonne { cx, ops: vec![], zones: vec![], x0, w, y: 6.0, hex: None };
    match cx.volet {
        Volet::Reglage(V_GENERAL) => col.general(),
        Volet::Reglage(V_USAGE) => col.usage(),
        Volet::Reglage(V_NOTIFS) => col.notifications(),
        Volet::Reglage(V_BARRE) => col.barre(),
        Volet::Reglage(V_MENU) => col.menu(),
        Volet::Reglage(V_AVANCE) => col.avance(),
        Volet::Reglage(_) => col.apropos(),
        Volet::Fournisseur(i) => col.fournisseur(i as usize),
    }
    let champ_hex = col.hex;
    let hauteur_contenu = col.y + 10.0;
    let defil_max = (hauteur_contenu - (HAUTEUR - ENTETE)).max(0.0);
    let defil = cx.defil.clamp(0.0, defil_max);
    let mut o = Vue { h: HAUTEUR, ..Default::default() };
    let dy = ENTETE - defil;
    for op in col.ops {
        o.ops.push(decale(op, dy));
    }
    for (z, k) in col.zones {
        let z = R { y: z.y + dy, ..z };
        let haut = z.y.max(ENTETE);
        let bas = (z.y + z.h).min(HAUTEUR);
        if bas > haut + 2.0 {
            o.zones.push((R { y: haut, h: bas - haut, ..z }, k));
        }
    }
    // En-tête : recouvre ce qui défile dessous, puis retour/avance et titre.
    o.ops.push(Op::Rect { r: r(bar, 0.0, LARGEUR - bar, ENTETE), rayon: 0.0, coul: c(Base::Fenetre) });
    let nav = r(if cx.barre_visible { BARRE + 14.0 } else { 54.0 }, 12.0, 72.0, 28.0);
    o.ops.push(Op::Rect { r: nav, rayon: 14.0, coul: ca(Base::Label, 0.06) });
    o.ops.push(Op::Icone { r: r(nav.x + 11.0, nav.y + 7.0, 14.0, 14.0), nom: "sf:chevron.left".into(), coul: if cx.peut_reculer { c(Base::Label) } else { c(Base::Tertiaire) } });
    o.ops.push(Op::Icone { r: r(nav.x + 47.0, nav.y + 7.0, 14.0, 14.0), nom: "sf:chevron.right".into(), coul: if cx.peut_avancer { c(Base::Label) } else { c(Base::Tertiaire) } });
    if cx.peut_reculer {
        o.zones.push((r(nav.x, nav.y, 36.0, 28.0), Zone::Nav(-1)));
    }
    if cx.peut_avancer {
        o.zones.push((r(nav.x + 36.0, nav.y, 36.0, 28.0), Zone::Nav(1)));
    }
    o.ops.push(tx(nav.x + 88.0, 26.0, titre_volet(cx), 13.0, 0.3, c(Base::Secondaire), Align::G));
    // Barre latérale (défilante sous la recherche).
    let mut barre_max = 0.0;
    if cx.barre_visible {
    let (volets, provs) = filtrer(cx);
    let mut b = Vue::default();
    let mut y = HAUT_BARRE + 6.0;
    for i in &volets {
        let (cle, sym, (cr, cg, cb)) = VOLETS[*i];
        let choisi = cx.volet == Volet::Reglage(*i as u8);
        let ligne = r(18.0, y, BARRE - 36.0, 30.0);
        if choisi {
            b.ops.push(Op::Rect { r: ligne, rayon: 7.0, coul: ca(Base::Label, 0.12) });
        }
        b.ops.push(Op::Rect { r: r(26.0, y + 4.0, 22.0, 22.0), rayon: 5.0, coul: c(Base::Rgb(cr, cg, cb)) });
        b.ops.push(Op::Icone { r: r(29.0, y + 7.0, 16.0, 16.0), nom: format!("sf:{sym}"), coul: c(Base::Blanc) });
        b.ops.push(tx(58.0, y + 15.0, t(cle, cx.lang), 13.0, 0.0, c(Base::Label), Align::G));
        b.zones.push((ligne, Zone::Volet(*i as u8)));
        y += 32.0;
    }
    if !provs.is_empty() || cx.recherche.is_empty() {
        y += 14.0;
        let actifs = cx.provs.iter().filter(|p| p.actif()).count();
        b.ops.push(tx(22.0, y + 8.0, t("Providers", cx.lang), 12.0, 0.23, c(Base::Secondaire), Align::G));
        b.ops.push(tx(BARRE - 22.0, y + 8.0, t("providers_on_count", cx.lang).replace("%d", &actifs.to_string()), 12.0, 0.0, c(Base::Secondaire), Align::D));
        y += 24.0;
    }
    for i in &provs {
        let p = &cx.provs[*i];
        let choisi = cx.volet == Volet::Fournisseur(*i as u8);
        let ligne = r(18.0, y, BARRE - 36.0, 30.0);
        if choisi {
            b.ops.push(Op::Rect { r: ligne, rayon: 7.0, coul: ca(Base::Label, 0.12) });
        }
        let coul = if p.actif() { c(Base::Label) } else { c(Base::Tertiaire) };
        b.ops.push(Op::Icone { r: r(26.0, y + 7.0, 16.0, 16.0), nom: crate::carte::nom_icone(&p.id), coul });
        b.ops.push(tx(52.0, y + 15.0, p.nom.clone(), 13.0, 0.0, coul, Align::G));
        if p.actif() {
            let pastille = if p.erreur.is_some() { Base::Rgb(1.0, 0.62, 0.04) } else { Base::Rgb(0.2, 0.78, 0.35) };
            b.ops.push(Op::Rect { r: r(BARRE - 31.0, y + 11.5, 7.0, 7.0), rayon: 3.5, coul: c(pastille) });
        }
        b.zones.push((ligne, Zone::Prov(*i as u8)));
        y += 32.0;
    }
    if volets.is_empty() && provs.is_empty() {
        b.ops.push(tx(BARRE / 2.0, y + 20.0, t("No matching settings or providers", cx.lang), 12.0, 0.0, c(Base::Secondaire), Align::C));
    }
    barre_max = (y + 12.0 - HAUTEUR).max(0.0);
    let db = cx.defil_barre.clamp(0.0, barre_max);
    // Fond de la barre latérale, puis liste décalée, puis zone de recherche par-dessus.
    o.ops.insert(0, Op::Rect { r: r(0.0, 0.0, BARRE, HAUTEUR), rayon: 0.0, coul: ca(Base::Label, 0.05) });
    for op in b.ops {
        o.ops.push(decale(op, -db));
    }
    for (z, k) in b.zones {
        let z = R { y: z.y - db, ..z };
        let haut = z.y.max(HAUT_BARRE);
        let bas = (z.y + z.h).min(HAUTEUR);
        if bas > haut + 2.0 {
            o.zones.push((R { y: haut, h: bas - haut, ..z }, k));
        }
    }
    o.ops.push(Op::Rect { r: r(0.0, 0.0, BARRE, HAUT_BARRE), rayon: 0.0, coul: c(Base::Fenetre) });
    o.ops.push(Op::Rect { r: r(0.0, 0.0, BARRE, HAUT_BARRE), rayon: 0.0, coul: ca(Base::Label, 0.05) });
    // Icônes du haut (tri alphabétique, filtre) ; la recherche (champ natif) vient dessous.
    let tri = cx.v.bool("tri_alpha");
    o.ops.push(Op::Icone { r: r(BARRE - 132.0, 14.0, 18.0, 18.0), nom: "sf:arrow.up.arrow.down".into(), coul: if tri { c(Base::Accent) } else { c(Base::Secondaire) } });
    o.zones.push((r(BARRE - 138.0, 8.0, 30.0, 30.0), Zone::Tri));
    o.ops.push(Op::Icone { r: r(BARRE - 96.0, 14.0, 18.0, 18.0), nom: "sf:chevron.down".into(), coul: c(Base::Secondaire) });
    o.zones.push((r(BARRE - 102.0, 8.0, 30.0, 30.0), Zone::Filtre));
    o.ops.push(Op::Rect { r: RECH, rayon: 8.0, coul: ca(Base::Label, 0.07) });
    o.ops.push(Op::Icone { r: r(RECH.x + 9.0, RECH.y + 6.0, 14.0, 14.0), nom: "sf:magnifyingglass".into(), coul: c(Base::Secondaire) });
    if cx.recherche.is_empty() {
        o.ops.push(tx(RECH.x + 30.0, RECH.y + 13.0, t("Search settings", cx.lang), 13.0, 0.0, c(Base::Secondaire), Align::G));
    } else if cx.dessiner_recherche {
        o.ops.push(tx(RECH.x + 30.0, RECH.y + 13.0, cx.recherche.to_string(), 13.0, 0.0, c(Base::Label), Align::G));
    }
    }
    // Bouton de barre latérale : à droite de l'en-tête de la barre, ou en tête du contenu si elle est masquée.
    let bt = if cx.barre_visible { r(BARRE - 34.0, 8.0, 30.0, 30.0) } else { r(12.0, 10.0, 30.0, 30.0) };
    o.ops.push(Op::Icone { r: r(bt.x + 5.0, bt.y + 6.0, 20.0, 18.0), nom: "sf:sidebar.left".into(), coul: c(Base::Secondaire) });
    o.zones.push((bt, Zone::BarreLaterale));
    let champ_hex = champ_hex.map(|q| R { y: q.y + dy, ..q }).filter(|q| q.y >= ENTETE && q.y + q.h <= HAUTEUR);
    Rendu { vue: o, defil_max, barre_max, champ_hex }
}

fn decale(op: Op, dy: f64) -> Op {
    match op {
        Op::Texte { x, y, t, taille, poids, coul, align } => Op::Texte { x, y: y + dy, t, taille, poids, coul, align },
        Op::Jauge { r, piste, plein, frac, contour, marques } => Op::Jauge { r: R { y: r.y + dy, ..r }, piste, plein, frac, contour, marques },
        Op::Rect { r, rayon, coul } => Op::Rect { r: R { y: r.y + dy, ..r }, rayon, coul },
        Op::Icone { r, nom, coul } => Op::Icone { r: R { y: r.y + dy, ..r }, nom, coul },
        Op::Ligne { x1, x2, y, coul } => Op::Ligne { x1, x2, y: y + dy, coul },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reglages::{Prov, Valeurs};
    use std::collections::HashMap;

    fn provs() -> Vec<Prov> {
        vec![
            Prov { id: "claude".into(), nom: "Claude".into(), present: true, maj: "il y a 1 min".into(), lignes: vec![("Session".into(), "24 % utilisé".into())], ..Default::default() },
            Prov { id: "grok".into(), nom: "Grok".into(), present: true, masque: true, erreur: Some("expiré".into()), ..Default::default() },
            Prov { id: "gemini".into(), nom: "Gemini".into(), ..Default::default() },
        ]
    }
    fn rendre_avec(v: &Valeurs, volet: Volet, recherche: &str, defil: f64) -> Rendu {
        let ps = provs();
        let jours = vec![1.0, 0.0, 3.0, 2.0, 5.0, 0.5, 1.0, 2.0];
        let sources = vec![("claude".to_string(), "Claude".to_string())];
        let cx = Ctx { lang: Lang::Fr, v, provs: &ps, volet, recherche, defil, defil_barre: 0.0, demarrage: true, relais: "ok", version: "0.3.0", build: "0.3.0", peut_reculer: true, peut_avancer: false, barre_visible: true, tableau: None, usage: None, jour: None, jours: &jours, jeton_apercu: "◼ 24%", sources: &sources, dessiner_recherche: true };
        rendre(&cx)
    }
    fn textes(r: &Rendu) -> Vec<String> {
        r.vue.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.clone()) } else { None }).collect()
    }
    fn tous_les_volets() -> Vec<Volet> {
        let mut v: Vec<Volet> = (0..VOLETS.len() as u8).map(Volet::Reglage).collect();
        v.extend((0..3).map(Volet::Fournisseur));
        v
    }

    #[test]
    fn chaque_volet_se_dessine_dans_la_fenetre() {
        let v = Valeurs::default();
        for volet in tous_les_volets() {
            let r = rendre_avec(&v, volet, "", 0.0);
            assert_eq!(r.vue.h, HAUTEUR);
            assert!(r.vue.ops.len() > 30, "{volet:?}");
            for (z, k) in &r.vue.zones {
                assert!(z.x >= 0.0 && z.x + z.w <= LARGEUR + 0.01 && z.y >= 0.0 && z.y + z.h <= HAUTEUR + 0.01, "{volet:?} {k:?} {z:?}");
            }
        }
    }
    #[test]
    fn tout_reglage_du_catalogue_est_atteignable_par_un_clic() {
        // Chaque réglage du catalogue figure dans au moins un volet, avec une zone qui le pilote.
        let v = Valeurs::default();
        let mut atteints = std::collections::HashSet::new();
        for volet in tous_les_volets() {
            let r = rendre_avec(&v, volet, "", 0.0);
            // On déroule tout le volet pour voir les zones hors fenêtre.
            let mut defil = 0.0;
            loop {
                let rr = rendre_avec(&v, volet, "", defil);
                for (_, k) in &rr.vue.zones {
                    match k {
                        Zone::Bascule(i) | Zone::Choix(i) | Zone::Option(i, _) if (*i as usize) < DEFS.len() => {
                            atteints.insert(*i as usize);
                        }
                        _ => {}
                    }
                }
                if defil >= r.defil_max {
                    break;
                }
                defil += 200.0;
            }
        }
        // Sans objet dans l'interface : réglages d'état (liste) — aucun ici ; tout le catalogue doit sortir.
        for (i, d) in DEFS.iter().enumerate() {
            if d.cle == "depenses_ventilation" {
                continue; // visible avec des données : testé par `tableau_de_bord_des_depenses`
            }
            assert!(atteints.contains(&i), "réglage sans commande dans la fenêtre : {}", d.cle);
        }
    }
    #[test]
    fn liens_et_aide_de_deploiement_viennent_de_la_config() {
        let v = Valeurs::charge(&std::collections::HashMap::<String, String>::new());
        let zones_de = |p: &[(&str, &str)]| {
            crate::config::poser_pour_test(p);
            let mut z: Vec<Zone> = vec![];
            let mut defil = 0.0;
            let max = rendre_avec(&v, Volet::Reglage(V_APROPOS_I), "", 0.0).defil_max;
            loop {
                z.extend(rendre_avec(&v, Volet::Reglage(V_APROPOS_I), "", defil).vue.zones.into_iter().map(|(_, z)| z));
                if defil >= max {
                    break;
                }
                defil += 200.0;
            }
            z
        };
        let nu = zones_de(&[]);
        for l in [L_DEPOT, L_SOURCE, L_NOTES, L_ETAT] {
            assert!(!nu.contains(&Zone::Lien(l)), "lien {l} absent sans config");
        }
        assert!(nu.contains(&Zone::Lien(L_CODEXBAR)), "remerciements toujours là");
        let tout = zones_de(&[("serveur_url", "https://s.example"), ("depot_url", "https://d.example"), ("notes_url", "https://n.example"), ("etat_url", "https://e.example")]);
        for l in [L_DEPOT, L_SOURCE, L_NOTES, L_ETAT] {
            assert!(tout.contains(&Zone::Lien(l)), "lien {l} présent avec config");
        }
    }

    #[test]
    fn la_case_fusionner_les_icones_est_dans_la_barre_et_son_clic_agit() {
        let id = id_de("fusionner_icones");
        let mut m: std::collections::HashMap<String, String> = Default::default();
        let v = Valeurs::charge(&m);
        assert!(v.bool("fusionner_icones"), "fusionnées par défaut");
        // La case porte le libellé CodexBar et se trouve dans le volet « Barre des menus », zone Bascule.
        let mut trouve = false;
        let mut libelle = false;
        let mut defil = 0.0;
        let max = rendre_avec(&v, Volet::Reglage(V_BARRE), "", 0.0).defil_max;
        loop {
            let r = rendre_avec(&v, Volet::Reglage(V_BARRE), "", defil);
            trouve |= r.vue.zones.iter().any(|(_, z)| *z == Zone::Bascule(id));
            libelle |= textes(&r).iter().any(|t| t == "Fusionner les icônes");
            if defil >= max {
                break;
            }
            defil += 200.0;
        }
        assert!(trouve && libelle, "case « Fusionner les icônes » dans la Barre des menus : zone {trouve}, libellé {libelle}");
        // Le clic (même chemin que mac.rs : `basculer`) écrit la préférence, et le plan d'items suit à chaud.
        let actifs: Vec<String> = ["claude", "grok", "ovh"].iter().map(|s| s.to_string()).collect();
        assert_eq!(crate::effets::plan_items(Valeurs::charge(&m).bool("fusionner_icones"), &actifs), vec![None]);
        let apres = crate::reglages::basculer(&mut m, "fusionner_icones");
        assert!(!apres);
        assert_eq!(m.get("fusionner_icones").map(String::as_str), Some("0"), "préférence écrite");
        assert_eq!(crate::effets::plan_items(Valeurs::charge(&m).bool("fusionner_icones"), &actifs).len(), 3, "un item par fournisseur");
        crate::reglages::basculer(&mut m, "fusionner_icones");
        assert_eq!(crate::effets::plan_items(Valeurs::charge(&m).bool("fusionner_icones"), &actifs), vec![None], "recoché : icône unique");
    }
    #[test]
    fn defilement_borne_et_zones_rognees() {
        let v = Valeurs::default();
        let haut = rendre_avec(&v, Volet::Reglage(V_BARRE), "", 0.0);
        assert!(haut.defil_max > 300.0, "le volet Barre des menus dépasse la fenêtre");
        let trop = rendre_avec(&v, Volet::Reglage(V_BARRE), "", 1e9);
        let bas = rendre_avec(&v, Volet::Reglage(V_BARRE), "", haut.defil_max);
        assert_eq!(trop.vue.zones, bas.vue.zones, "défilement au-delà du bas ramené au bas");
        // Aucune zone du contenu sous l'en-tête fixe.
        for (z, k) in &bas.vue.zones {
            if z.x > BARRE && !matches!(k, Zone::Nav(_)) {
                assert!(z.y >= ENTETE - 0.01, "{k:?} {z:?}");
            }
        }
        // Le contenu déroulé ne montre plus le premier titre.
        let visible = |r: &Rendu, titre: &str| r.vue.ops.iter().any(|o| matches!(o, Op::Texte { t, y, x, .. } if t == titre && *x > BARRE && *y > ENTETE));
        assert!(visible(&haut, "Style de la barre de menus"));
        assert!(!visible(&bas, "Style de la barre de menus"), "la première ligne a défilé sous l'en-tête");
    }
    #[test]
    fn interrupteurs_et_menus_reflettent_les_valeurs() {
        let mut m: HashMap<String, String> = HashMap::new();
        let accents = |r: &Rendu| r.vue.ops.iter().filter(|o| matches!(o, Op::Rect { coul, .. } if coul.base == Base::Accent && coul.a == 1.0)).count();
        let off = rendre_avec(&Valeurs::charge(&m), Volet::Reglage(V_AVANCE), "", 0.0);
        crate::reglages::ecrire(&mut m, "masquer_infos", "1");
        let on = rendre_avec(&Valeurs::charge(&m), Volet::Reglage(V_AVANCE), "", 0.0);
        assert_eq!(accents(&on), accents(&off) + 1);
        crate::reglages::ecrire(&mut m, "debug", "1");
        let debug = rendre_avec(&Valeurs::charge(&m), Volet::Reglage(V_AVANCE), "", 0.0);
        assert!(textes(&debug).iter().any(|t| t == "grignote-menu.log"), "le réglage de débogage ouvre son groupe");
        assert!(!textes(&on).iter().any(|t| t == "grignote-menu.log"));
        // Menu : la valeur affichée suit le choix.
        crate::reglages::ecrire(&mut m, "devise", "usd");
        let g = rendre_avec(&Valeurs::charge(&m), Volet::Reglage(V_GENERAL), "", 0.0);
        assert!(textes(&g).iter().any(|t| t == "USD ($)"));
        crate::reglages::ecrire(&mut m, "intervalle_min", "manuel");
        let g = rendre_avec(&Valeurs::charge(&m), Volet::Reglage(V_GENERAL), "", 0.0);
        assert!(textes(&g).iter().any(|t| t == "Manuel"));
        assert!(textes(&g).iter().any(|t| t.contains("actualisation automatique")), "aide du mode manuel");
    }
    #[test]
    fn la_recherche_filtre_vraiment() {
        let v = Valeurs::default();
        let ps = provs();
        let cx = |q: &'static str| Ctx { lang: Lang::Fr, v: &v, provs: &ps, volet: Volet::Reglage(0), recherche: q, defil: 0.0, defil_barre: 0.0, demarrage: false, relais: "", version: "1", build: "1", peut_reculer: false, peut_avancer: false, barre_visible: true, tableau: None, usage: None, jour: None, jours: &[], jeton_apercu: "", sources: &[], dessiner_recherche: true };
        let (vo, pr) = filtrer(&cx(""));
        assert_eq!(vo.len(), VOLETS.len());
        assert_eq!(pr.len(), 3);
        let (vo, pr) = filtrer(&cx("notif"));
        assert_eq!(vo, vec![V_NOTIFS as usize]);
        assert!(pr.is_empty());
        let (vo, pr) = filtrer(&cx("CLAU"));
        assert!(vo.is_empty());
        assert_eq!(pr.len(), 1, "casse ignorée, fournisseur retrouvé");
        let (vo, _) = filtrer(&cx("depenses"));
        assert_eq!(vo, vec![V_USAGE as usize], "accents ignorés : « utilisation et dépenses »");
        let (vo, pr) = filtrer(&cx("zzz"));
        assert!(vo.is_empty() && pr.is_empty());
        let r = rendre(&cx("zzz"));
        assert!(r.vue.ops.iter().any(|o| matches!(o, Op::Texte { t, .. } if t.contains("Aucun") || t.contains("No matching"))));
        // Tous les mots doivent correspondre.
        let (vo, _) = filtrer(&cx("barre menus"));
        assert_eq!(vo, vec![V_BARRE as usize]);
        // Options de la barre latérale : tri alphabétique, seulement les actifs.
        let mut m: HashMap<String, String> = HashMap::new();
        m.insert("seulement_actifs".into(), "1".into());
        let v2 = Valeurs::charge(&m);
        let ps2 = provs();
        let c2 = Ctx { v: &v2, provs: &ps2, ..cx("") };
        let (_, pr) = filtrer(&c2);
        assert_eq!(pr.len(), 1, "Grok masqué et Gemini absent écartés");
        m.insert("seulement_actifs".into(), "0".into());
        m.insert("tri_alpha".into(), "1".into());
        let v3 = Valeurs::charge(&m);
        let c3 = Ctx { v: &v3, provs: &ps2, ..cx("") };
        let (_, pr) = filtrer(&c3);
        let noms: Vec<&str> = pr.iter().map(|i| ps2[*i].nom.as_str()).collect();
        assert_eq!(noms, vec!["Claude", "Gemini", "Grok"]);
    }
    #[test]
    fn titres_et_navigation() {
        let v = Valeurs::default();
        let r = rendre_avec(&v, Volet::Fournisseur(0), "", 0.0);
        assert!(textes(&r).iter().filter(|t| *t == "Claude").count() >= 2, "titre de la fenêtre + en-tête du volet");
        assert!(r.vue.zones.iter().any(|(_, z)| *z == Zone::Nav(-1)));
        assert!(!r.vue.zones.iter().any(|(_, z)| *z == Zone::Nav(1)), "pas d'avance sans historique devant");
        let g = rendre_avec(&v, Volet::Reglage(V_APROPOS_I), "", 0.0);
        assert!(textes(&g).iter().any(|t| t.contains("0.3.0")));
    }
    const V_APROPOS_I: u8 = 6;

    #[test]
    fn detail_fournisseur_couleur_et_alertes() {
        let v = Valeurs::default();
        let mut ps = provs();
        ps[0].accent = "#AB87EA".into();
        ps[0].fenetres = vec![("Session".into(), crate::reglages::Alerte::Global), ("Weekly".into(), crate::reglages::Alerte::Perso(60.0, 25.0))];
        let cx = Ctx { lang: Lang::En, v: &v, provs: &ps, volet: Volet::Fournisseur(0), recherche: "", defil: 0.0, defil_barre: 0.0, demarrage: false, relais: "", version: "1", build: "1", peut_reculer: false, peut_avancer: false, barre_visible: true, tableau: None, usage: None, jour: None, jours: &[], jeton_apercu: "", sources: &[], dessiner_recherche: true };
        let mut zones = vec![];
        let mut textes_vus = vec![];
        let max = rendre(&cx).defil_max;
        for haut in [0.0, max / 2.0, max] {
            let r = rendre(&Ctx { defil: haut, ..cx });
            zones.extend(r.vue.zones.iter().map(|z| z.1));
            textes_vus.extend(textes(&r));
        }
        for t in ["Accent color", "Quota warnings", "Inherited: Warning 50 %, Critical 20 %", "#AB87EA"] {
            assert!(textes_vus.iter().any(|x| x == t), "{t} absent : {textes_vus:?}");
        }
        assert!(textes_vus.iter().any(|t| t.contains("Uses the global quota warning settings")));
        assert!(textes_vus.iter().any(|t| t.contains("Secrets are configured on the server: see the documentation.")), "identifiants : texte générique");
        assert!(!textes_vus.iter().any(|t| t.contains("set-secret")), "aucune commande propre au parc par défaut");
        // Le texte d'aide de la config remplace le générique (la commande propre à un parc y vit, pas dans le source).
        crate::config::poser_pour_test(&[("aide_secrets", "Voir le gestionnaire interne")]);
        let mut avec = vec![];
        for haut in [0.0, max / 2.0, max] {
            avec.extend(textes(&rendre(&Ctx { defil: haut, ..cx })));
        }
        assert!(avec.iter().any(|t| t == "Voir le gestionnaire interne") && !avec.iter().any(|t| t.contains("Secrets are configured on the server")));
        crate::config::poser_pour_test(&[]);
        assert!(textes_vus.iter().any(|t| t == "Menu bar metric") && zones.contains(&Zone::Metrique(0, 1)), "métrique de barre");
        for k in 0..3 {
            assert!(zones.contains(&Zone::Alerte(0, 0, k)) && zones.contains(&Zone::Alerte(0, 1, k)));
        }
        assert!(zones.contains(&Zone::AlerteVal(0, 1, 0)) && zones.contains(&Zone::AlerteVal(0, 1, 1)), "fenêtre personnalisée : deux valeurs {zones:?} max {max}");
        assert!(!zones.contains(&Zone::AlerteVal(0, 0, 0)), "global : pas de champs");
        assert!(zones.contains(&Zone::Accent(0)));
        assert!(!zones.contains(&Zone::AccentRaz(0)), "pas de retour au défaut sans surcharge");
    }

    #[test]
    fn etats_vides_et_badges_du_tableau_de_bord() {
        let d = crate::carte::analyser(&serde_json::json!({"depenses": {"30j": {"total_eur": 10.0, "jetons": 5, "abonnements": {"total": 1, "avec_depense": 1}, "couverture": {"jours": 1, "sur": 1},
            "par_fournisseur": [{"id": "mistral", "nom": "Mistral", "eur": 10.0, "jetons": 5, "tarification": "tarife"}],
            "par_modele": [{"modele": "m", "fournisseur_id": "mistral", "fournisseur": "Mistral", "eur": 4.0, "jetons": 5, "requetes": 1}],
            "par_jour": [{"jour": "2026-12-01", "total_eur": 10.0, "par_fournisseur": {"mistral": 10.0}}]}}, "fournisseurs": []}));
        let base = crate::tableau::tableau(&d, "30j", &[]).unwrap();
        let ps = provs();
        let tous = |t: &crate::tableau::Tableau, reglages: &[(&str, &str)]| {
            let m: std::collections::HashMap<String, String> = reglages.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            let v = Valeurs::charge(&m);
            let rendu = |defil: f64| rendre(&Ctx { lang: Lang::En, v: &v, provs: &ps, volet: Volet::Reglage(V_USAGE), usage: None, recherche: "", defil, defil_barre: 0.0, demarrage: false, relais: "", version: "1", build: "1", peut_reculer: false, peut_avancer: false, barre_visible: true, tableau: Some(t), jour: None, jours: &[3.0, 4.0], jeton_apercu: "", sources: &[], dessiner_recherche: true });
            let max = rendu(0.0).defil_max;
            (0..=4).flat_map(|k| textes(&rendu(max * k as f64 / 4.0))).collect::<Vec<String>>()
        };
        let a = |t: &[String], x: &str| t.iter().any(|s| s.contains(x));
        let sain = crate::tableau::Tableau { partiel: false, perime: false, part_modeles: 1.0, detail: Some([1.0; 5]), ..base.clone() };
        let t0 = tous(&sain, &[]);
        for absent in ["stale data", "Incomplete", "Partial model breakdown", "No usage breakdown data available.", "Cost tracking is off"] {
            assert!(!a(&t0, absent), "{absent} ne doit pas apparaître sur des données saines");
        }
        assert!(a(&tous(&crate::tableau::Tableau { perime: true, ..sain.clone() }, &[]), "stale data"));
        assert!(a(&tous(&crate::tableau::Tableau { partiel: true, ..sain.clone() }, &[]), "Incomplete"));
        assert!(a(&tous(&crate::tableau::Tableau { detail: None, ..sain.clone() }, &[]), "No usage breakdown data available."));
        assert!(a(&tous(&crate::tableau::Tableau { part_modeles: 0.4, ..sain.clone() }, &[]), "Partial model breakdown"));
        assert!(base.part_modeles < 0.5, "4 € de modèles sur 10 € : {}", base.part_modeles);
        assert!(a(&tous(&crate::tableau::Tableau { fournisseurs: vec![], ..sain.clone() }, &[]), "No data available"));
        let off = tous(&sain, &[("cout_suivi", "0")]);
        assert!(a(&off, "Cost tracking is off") && a(&off, "Turn on Track costs to build local estimates."));
        assert!(!a(&off, "Tracked tokens"), "plus de chiffres quand le suivi est coupé");
    }
    #[test]
    fn modeles_du_jour_choisi() {
        use serde_json::json;
        let per = |debut: &str| json!({"debut": debut, "fin": "2026-12-04", "eur": 5.0, "total_eur": 5.0, "jetons": 300, "requetes": 12, "couverture": {"jours": 2, "sur": 2},
            "abonnements": {"avec_depense": 1, "total": 2}, "tarification": {"tarifes": 1, "estimes": 0, "non_tarifes": 0, "non_mesures": 0},
            "jetons_detail": {"entree": 200, "sortie": 100, "cache_lu": 0, "cache_ecrit": 0, "raisonnement": 0}, "par_fournisseur": [], "par_modele": []});
        let d = crate::carte::analyser(&json!({"usage": {"aujourdhui": "2026-12-04", "fuseau": "Europe/Brussels",
            "periodes": {"7j": per("2026-11-28"), "30j": per("2026-11-04"), "90j": per("2026-09-06"), "mois": per("2026-12-01"), "tout": per("2026-01-01")},
            "jours": [{"jour": "2026-12-03", "jetons": 100, "par_fournisseur": {"claude": {"eur": 2.0, "jetons": 100, "requetes": 7}},
                       "par_modele": [{"modele": "claude-opus-zz", "fournisseur_id": "claude", "fournisseur": "Claude", "eur": 2.0, "jetons": 100, "requetes": 7}]},
                      {"jour": "2026-12-04", "jetons": 200, "par_fournisseur": {"claude": {"eur": 3.0, "jetons": 200, "requetes": 5}}, "par_modele": []}],
            "heatmap": {"jours": [], "jours_releves": 0, "sur": 365, "total_jetons": 0}, "echecs_releve": {"liste": [], "nombre": 0, "par_fournisseur": []}}}));
        let t = crate::tableau::tableau(&d, "7j", &[]).unwrap();
        assert_eq!(t.jours[0].modeles.len(), 1, "modèles du 3 décembre");
        let v = Valeurs::default();
        let ps = provs();
        let tout = |jour: Option<usize>| {
            let rendu = |defil: f64| rendre(&Ctx { lang: Lang::En, v: &v, provs: &ps, volet: Volet::Reglage(V_USAGE), usage: None, recherche: "", defil, defil_barre: 0.0, demarrage: false, relais: "", version: "1", build: "1", peut_reculer: false, peut_avancer: false, barre_visible: true, tableau: Some(&t), jour, jours: &[3.0, 4.0], jeton_apercu: "", sources: &[], dessiner_recherche: true });
            let max = rendu(0.0).defil_max;
            let mut tx = vec![];
            let mut zs = vec![];
            for k in 0..=6 {
                let r = rendu(max * k as f64 / 6.0);
                tx.extend(textes(&r));
                zs.extend(r.vue.zones.iter().map(|z| z.1));
            }
            (tx, zs)
        };
        let (sans, zs) = tout(None);
        assert!(sans.iter().any(|x| x == "Models for this day") && zs.contains(&Zone::Jour(1)), "bouton : choisit le jour affiché (le dernier)");
        assert!(!sans.iter().any(|x| x == "claude-opus-zz"));
        let (avec, zs) = tout(Some(0));
        assert!(avec.iter().any(|x| x == "claude-opus-zz"), "modèle du jour choisi");
        assert!(zs.contains(&Zone::JourRaz));
        let (vide, _) = tout(Some(1));
        assert!(vide.iter().any(|x| x == "No model-level history"), "jour sans ventilation");
    }
    #[test]
    fn editeur_de_conditionnels_dans_le_volet_barre() {
        use crate::conditions::*;
        let c = Conditionnel { nom: "Alerte".into(), conditions: vec![Condition { lien: Lien::Et, metrique: "session".into(), sens: Sens::Utilise, cmp: Cmp::SupEgal, seuil: 80.0 }, Condition { lien: Lien::Ou, metrique: "hebdo".into(), sens: Sens::Restant, cmp: Cmp::Inf, seuil: 10.0 }], alors: vec!["nom".into()], sinon: vec!["auto_pct".into()] };
        let lib = vec![c.clone()];
        let mut ed = Edition::modifier(&lib, 0).unwrap();
        ed.nom_refuse = true;
        let ps = provs();
        let voir = |reglages: &[(&str, String)]| {
            let m: std::collections::HashMap<String, String> = reglages.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
            let v = Valeurs::charge(&m);
            let rendu = |defil: f64| rendre(&Ctx { lang: Lang::En, v: &v, provs: &ps, volet: Volet::Reglage(V_BARRE), usage: None, recherche: "", defil, defil_barre: 0.0, demarrage: false, relais: "", version: "1", build: "1", peut_reculer: false, peut_avancer: false, barre_visible: true, tableau: None, jour: None, jours: &[], jeton_apercu: "", sources: &[], dessiner_recherche: true });
            let max = rendu(0.0).defil_max;
            let (mut tx, mut zs) = (vec![], vec![]);
            for k in 0..=12 {
                let r = rendu(max * k as f64 / 12.0);
                tx.extend(textes(&r));
                zs.extend(r.vue.zones.iter().map(|z| z.1));
            }
            (tx, zs)
        };
        let style = ("barre_style", "icone_pct".to_string());
        let (tx0, zs0) = voir(std::slice::from_ref(&style));
        assert!(tx0.iter().any(|t| t == "No conditionals yet"), "{:?}", tx0.iter().filter(|t| t.contains("onditional") || t.contains("Menu bar")).collect::<Vec<_>>());
        assert!(zs0.contains(&Zone::Cond(C_NOUVEAU, 0)));
        assert!(!zs0.iter().any(|z| matches!(z, Zone::Cond(a, _) if *a >= C_NOM)), "pas d'éditeur sans édition ouverte");
        let (tx1, zs1) = voir(&[style.clone(), ("conditionnels", encoder(&lib)), ("cond_edition", ed.vers_texte())]);
        for attendu in ["Alerte", "Edit Conditional", "Duplicate", "Remove from Library", "Name", "Enter a unique name", "Add Condition", "Save", "Cancel", "Then show", "Else show", "≥", "<"] {
            assert!(tx1.iter().any(|t| t.contains(attendu)), "{attendu} absent");
        }
        for z in [Zone::Cond(C_EDITER, 0), Zone::Cond(C_DUPLIQUER, 0), Zone::Cond(C_RETIRER, 0), Zone::Cond(C_BANDE, 0), Zone::Cond(C_NOM, 0), Zone::Cond(C_AJOUT_COND, 0), Zone::Cond(C_ENREGISTRER, 0), Zone::Cond(C_ANNULER, 0),
            Zone::Cond(C_LIEN, 1), Zone::Cond(C_METRIQUE, 0), Zone::Cond(C_SENS, 1), Zone::Cond(C_CMP, 0), Zone::Cond(C_SEUIL_MOINS, 0), Zone::Cond(C_SEUIL_PLUS, 1), Zone::Cond(C_SEUIL_SAISIE, 0), Zone::Cond(C_SUPP_COND, 1),
            Zone::Cond(C_ALORS_RETIRER, 0), Zone::Cond(C_SINON_RETIRER, 0), Zone::Cond(C_ALORS_AJOUT, 1), Zone::Cond(C_SINON_AJOUT, 1)] {
            assert!(zs1.contains(&z), "zone {z:?} absente");
        }
        // Chaque zone émise pilote l'éditeur : un clic produit un effet (sauf lien sur la 1re condition, absent).
        let jetons: Vec<&str> = crate::reglages::JETONS.iter().map(|j| j.0).collect();
        for z in zs1.iter().filter(|z| matches!(z, Zone::Cond(..))) {
            let Zone::Cond(a, i) = z else { continue };
            let s = clic(*a, *i as usize, Some(ed.clone()), &lib, &["icone".to_string()], &jetons);
            assert!(s != Sortie::default(), "clic sans effet : {z:?}");
        }
    }
    #[test]
    fn portee_fournisseur_de_la_bande() {
        let ps = provs();
        let id = ps[0].id.clone();
        let voir = |reglages: &[(&str, String)]| {
            let m: std::collections::HashMap<String, String> = reglages.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
            let v = Valeurs::charge(&m);
            let rendu = |defil: f64| rendre(&Ctx { lang: Lang::En, v: &v, provs: &ps, volet: Volet::Reglage(V_BARRE), usage: None, recherche: "", defil, defil_barre: 0.0, demarrage: false, relais: "", version: "1", build: "1", peut_reculer: false, peut_avancer: false, barre_visible: true, tableau: None, jour: None, jours: &[], jeton_apercu: "", sources: &[], dessiner_recherche: true });
            let max = rendu(0.0).defil_max;
            let (mut tx, mut zs) = (vec![], vec![]);
            for k in 0..=12 {
                let r = rendu(max * k as f64 / 12.0);
                tx.extend(textes(&r));
                zs.extend(r.vue.zones.iter().map(|z| z.1));
            }
            (tx, zs)
        };
        let base = [("barre_style", "icone_pct".to_string()), ("barre_fournisseur", id.clone())];
        let (tx, zs) = voir(&base);
        assert!(!zs.contains(&Zone::BandeToutes) && !tx.iter().any(|t| t == "Use all-providers layout"), "pas de disposition propre : pas de bouton");
        assert!(tx.iter().any(|t| t == "Line break"), "jeton Saut de ligne dans la palette");
        let (tx, zs) = voir(&[base[0].clone(), base[1].clone(), ("bandes_fournisseur", format!("{id}\tnom,saut,session_pct"))]);
        assert!(zs.contains(&Zone::BandeToutes) && tx.iter().any(|t| t == "Use all-providers layout"), "disposition propre : bouton de retour");
        assert!(zs.contains(&Zone::Jeton(crate::reglages::J_POSE + 2)), "la bande affichée est celle du fournisseur (3 jetons)");
        let (_, zs) = voir(&[base[0].clone(), ("bandes_fournisseur", format!("{id}\tnom,saut,session_pct"))]);
        assert!(!zs.contains(&Zone::BandeToutes), "portée « tous » : pas de bouton");
    }
    #[test]
    fn note_du_fuseau_des_donnees_quotidiennes() {
        use serde_json::json;
        let per = |debut: &str| json!({"debut": debut, "fin": "2026-12-04", "eur": 5.0, "total_eur": 5.0, "jetons": 300, "requetes": 12, "couverture": {"jours": 2, "sur": 2},
            "abonnements": {"avec_depense": 1, "total": 2}, "tarification": {"tarifes": 1, "estimes": 0, "non_tarifes": 0, "non_mesures": 0},
            "jetons_detail": {"entree": 200, "sortie": 100, "cache_lu": 0, "cache_ecrit": 0, "raisonnement": 0}, "par_fournisseur": [], "par_modele": []});
        let d = crate::carte::analyser(&json!({"usage": {"aujourdhui": "2026-12-04", "fuseau": "America/New_York", "fuseau_donnees": "Europe/Brussels",
            "periodes": {"7j": per("2026-11-28"), "30j": per("2026-11-04"), "90j": per("2026-09-06"), "mois": per("2026-12-01"), "tout": per("2026-01-01")},
            "jours": [], "heatmap": {"jours": [], "jours_releves": 0, "sur": 365, "total_jetons": 0}, "echecs_releve": {"liste": [], "nombre": 0, "par_fournisseur": []}}}));
        assert_eq!(d.usage.as_ref().unwrap().fuseau_donnees, "Europe/Brussels");
        let t = crate::tableau::tableau(&d, "30j", &[]).unwrap();
        let ps = provs();
        let m: std::collections::HashMap<String, String> = [("fuseau_stats".to_string(), "America/New_York".to_string())].into();
        let v = Valeurs::charge(&m);
        let r = rendre(&Ctx { lang: Lang::En, v: &v, provs: &ps, volet: Volet::Reglage(V_USAGE), usage: d.usage.as_ref(), recherche: "", defil: 0.0, defil_barre: 0.0, demarrage: false, relais: "", version: "1", build: "1", peut_reculer: false, peut_avancer: false, barre_visible: true, tableau: Some(&t), jour: None, jours: &[], jeton_apercu: "", sources: &[], dessiner_recherche: true });
        let tx = textes(&r);
        assert!(tx.iter().any(|x| x == "America/New_York"), "fuseau choisi affiché");
        assert!(tx.iter().any(|x| x.contains("stay in Europe/Brussels") || x.contains("Daily bars")), "note : les barres restent à l'heure de Bruxelles : {tx:?}");
    }
    #[test]
    fn tableau_de_bord_avec_l_objet_usage() {
        use serde_json::json;
        let p = |debut: &str| json!({"debut": debut, "fin": "2026-12-04", "eur": 5.0, "total_eur": 5.0, "jetons": 300, "requetes": 12, "couverture": {"jours": 2, "sur": 2},
            "abonnements": {"avec_depense": 1, "total": 2}, "tarification": {"tarifes": 1, "estimes": 0, "non_tarifes": 0, "non_mesures": 0},
            "jetons_detail": {"entree": 200, "sortie": 100, "cache_lu": 0, "cache_ecrit": 0, "raisonnement": 0}, "par_fournisseur": [], "par_modele": []});
        let d = crate::carte::analyser(&json!({"usage": {"aujourdhui": "2026-12-04", "fuseau": "Europe/Brussels",
            "periodes": {"7j": p("2026-11-28"), "30j": p("2026-11-04"), "90j": p("2026-09-06"), "mois": p("2026-12-01"), "tout": p("2026-01-01")},
            "jours": [{"jour": "2026-12-03", "jetons": 100, "par_fournisseur": {"claude": {"eur": 2.0, "jetons": 100, "requetes": 7}}},
                      {"jour": "2026-12-04", "jetons": 200, "par_fournisseur": {"claude": {"eur": 3.0, "jetons": 200, "requetes": 5}}}],
            "heatmap": {"jours": [{"jour": "2026-12-04", "jetons": 200}, {"jour": "2026-12-03", "jetons": 100}], "jours_releves": 2, "sur": 365, "total_jetons": 300},
            "echecs_releve": {"liste": [], "nombre": 0, "par_fournisseur": []}}}));
        let t = crate::tableau::tableau(&d, "90j", &[]).unwrap();
        let v = Valeurs::default();
        let ps = provs();
        let rendu = |u: Option<&crate::carte::Usage>, defil: f64| {
            rendre(&Ctx { lang: Lang::En, v: &v, provs: &ps, volet: Volet::Reglage(V_USAGE), usage: u, recherche: "", defil, defil_barre: 0.0, demarrage: false, relais: "", version: "1", build: "1", peut_reculer: false, peut_avancer: false, barre_visible: true, tableau: Some(&t), jour: None, jours: &[3.0, 4.0], jeton_apercu: "", sources: &[], dessiner_recherche: true })
        };
        let max = rendu(d.usage.as_ref(), 0.0).defil_max;
        let (mut avec, mut sans) = (vec![], vec![]);
        let (mut rects_avec, mut rects_sans) = (0, 0);
        let mut zones = vec![];
        for k in 0..=4 {
            let defil = max * k as f64 / 4.0;
            let r = rendu(d.usage.as_ref(), defil);
            avec.extend(textes(&r));
            zones.extend(r.vue.zones.iter().map(|z| z.1));
            rects_avec += r.vue.ops.iter().filter(|o| matches!(o, Op::Rect { rayon, .. } if *rayon == 2.0)).count();
            let r = rendu(None, defil.min(rendu(None, 0.0).defil_max));
            sans.extend(textes(&r));
            rects_sans += r.vue.ops.iter().filter(|o| matches!(o, Op::Rect { rayon, .. } if *rayon == 2.0)).count();
        }
        assert!(avec.iter().any(|x| x == "Europe/Brussels"), "fuseau de l'API affiché");
        assert!(zones.contains(&Zone::Fuseau) && zones.contains(&Zone::Lien(L_FUSEAU_MAC)), "menu des fuseaux et bouton « fuseau du Mac »");
        assert!(!avec.iter().any(|x| x.contains("stay in")), "pas de note quand le fuseau des données est celui choisi");
        let _ = &sans;
        assert!(avec.iter().any(|x| x.contains("Statistics time zone")));
        assert!(avec.iter().any(|x| x == "Requests"), "colonne Requêtes");
        assert!(avec.iter().any(|x| x == "200" || x.contains("200")), "jetons du jour");
        assert!(rects_avec > rects_sans + 300, "carte 53 semaines dessinée : {rects_avec} vs {rects_sans}");
        for k in 0..5 {
            assert!(zones.contains(&Zone::Option(id_de("depenses_periode"), k)), "période {k}");
        }
    }
    #[test]
    fn carte_d_activite_selon_la_vue() {
        use serde_json::json;
        let p = |debut: &str| json!({"debut": debut, "fin": "2026-12-04", "eur": 5.0, "total_eur": 5.0, "jetons": 300, "requetes": 12, "couverture": {"jours": 2, "sur": 2},
            "abonnements": {"avec_depense": 1, "total": 2}, "tarification": {"tarifes": 1, "estimes": 0, "non_tarifes": 0, "non_mesures": 0},
            "jetons_detail": {"entree": 200, "sortie": 100, "cache_lu": 0, "cache_ecrit": 0, "raisonnement": 0}, "par_fournisseur": [], "par_modele": []});
        let usage = |jours: serde_json::Value| crate::carte::analyser(&json!({"usage": {"aujourdhui": "2026-12-04", "fuseau": "Europe/Brussels",
            "periodes": {"7j": p("2026-11-28"), "30j": p("2026-11-04"), "90j": p("2026-09-06"), "mois": p("2026-12-01"), "tout": p("2026-01-01")},
            "jours": [], "heatmap": {"jours": jours, "jours_releves": 2, "sur": 365, "total_jetons": 300}, "echecs_releve": {"liste": [], "nombre": 0, "par_fournisseur": []}}}));
        let ps = provs();
        let tout_le_texte = |d: &crate::carte::Donnees, mode: &str| {
            let m: std::collections::HashMap<String, String> = [("activite_vue".to_string(), mode.to_string())].into_iter().collect();
            let v = Valeurs::charge(&m);
            let rendu = |defil: f64| rendre(&Ctx { lang: Lang::En, v: &v, provs: &ps, volet: Volet::Reglage(V_USAGE), usage: d.usage.as_ref(), recherche: "", defil, defil_barre: 0.0, demarrage: false, relais: "", version: "1", build: "1", peut_reculer: false, peut_avancer: false, barre_visible: true, tableau: None, jour: None, jours: &[], jeton_apercu: "", sources: &[], dessiner_recherche: false });
            let max = rendu(0.0).defil_max;
            let mut out = vec![];
            for k in 0..=6 {
                out.extend(textes(&rendu(max * k as f64 / 6.0)));
            }
            out
        };
        let d = usage(json!([{"jour": "2026-12-04", "jetons": 200}, {"jour": "2026-12-03", "jetons": 100}]));
        let jour = tout_le_texte(&d, "jour");
        assert!(jour.iter().any(|x| x == "Less") && jour.iter().any(|x| x == "More"), "légende de la grille quotidienne");
        assert!(jour.iter().any(|x| x.starts_with("Unavailable")), "jours sans relevé signalés");
        assert!(!jour.iter().any(|x| x == "Each column = 1 week" || x == "Running total"));
        let sem = tout_le_texte(&d, "semaine");
        assert!(sem.iter().any(|x| x == "Each column = 1 week") && !sem.iter().any(|x| x == "Less"));
        let cum = tout_le_texte(&d, "cumul");
        assert!(cum.iter().any(|x| x == "Running total") && !cum.iter().any(|x| x == "Each column = 1 week"));
        let vide = tout_le_texte(&usage(json!([{"jour": "2026-12-04", "jetons": 0}])), "jour");
        assert!(vide.iter().any(|x| x == "No activity in the last 12 months"));
        assert!(!vide.iter().any(|x| x == "Less"));
    }
    #[test]
    fn tableau_de_bord_des_depenses() {
        use crate::carte::analyser;
        use serde_json::json;
        let dep = json!({"total_eur": 7.0, "jetons": 506000.0, "abonnements": {"total": 3, "avec_depense": 2}, "couverture": {"jours": 5, "sur": 30}, "tarifes": 4, "non_tarifes": 0, "non_mesures": 0, "estimes": 0,
          "jetons_detail": {"entree": 171000.0, "sortie": 313000.0, "cache_lu": 22000.0, "cache_ecrit": 0.0, "raisonnement": 0.0},
          "par_fournisseur": [{"id":"mistral","nom":"Mistral","eur":7.0,"jetons":506000.0,"tarification":"tarife"}],
          "par_modele": [{"modele":"mistral-large-latest","fournisseur_id":"mistral","fournisseur":"Mistral","eur":7.0,"jetons":506000.0,"requetes":9}],
          "par_jour": [{"jour":"2026-12-01","total_eur":3.0,"par_fournisseur":{"mistral":3.0}},{"jour":"2026-12-02","total_eur":4.0,"par_fournisseur":{"mistral":4.0}}]});
        let d = analyser(&json!({"depenses":{"30j":dep.clone(),"7j":dep},"fournisseurs":[{"id":"mistral","nom":"Mistral","categorie":"tokens","conso":{},"fenetres":[],"erreur":"x"},{"id":"claude","nom":"Claude","categorie":"abonnement","conso":{},"fenetres":[],"erreur":"y"}]}));
        let t = crate::tableau::tableau(&d, "30j", &[]).unwrap();
        let v = Valeurs::default();
        let ps = provs();
        fn base<'a>(v: &'a Valeurs, ps: &'a [Prov], jour: Option<usize>, tab: Option<&'a crate::tableau::Tableau>, defil: f64) -> Ctx<'a> {
            Ctx { lang: Lang::En, v, provs: ps, volet: Volet::Reglage(V_USAGE), usage: None, recherche: "", defil, defil_barre: 0.0, demarrage: false, relais: "", version: "1", build: "1", peut_reculer: false, peut_avancer: false, barre_visible: true, tableau: tab, jour, jours: &[3.0, 4.0], jeton_apercu: "", sources: &[], dessiner_recherche: true }
        }
        let max = rendre(&base(&v, &ps, None, Some(&t), 0.0)).defil_max;
        let mut textes_vus = vec![];
        let mut zones = vec![];
        for defil in [0.0, 400.0, 800.0, 1200.0, max] {
            let r = rendre(&base(&v, &ps, None, Some(&t), defil.min(max)));
            textes_vus.extend(textes(&r));
            zones.extend(r.vue.zones.iter().map(|z| z.1));
        }
        for attendu in ["Usage & Spend", "Refresh failures: 2", "Estimated spend", "Tracked tokens", "Subscriptions", "Input", "Cache write", "Reasoning", "Providers", "Models", "Daily estimated spend", "Day", "Recorded spend", "Highest recorded spend", "Dec 2, 2026", "€7.00", "Local estimated cost history across supported providers.", "Cache read", "Priced", "Unpriced", "Unmetered", "Refresh", "Click a bar to explore. Use the menu below for exact amounts.", "Copy JSON", "Export JSON", "Share Stats…", "List-price equivalent", "Month to date"] {
            let ok = textes_vus.iter().any(|x| x.replace('\u{a0}', " ").contains(attendu) || (attendu.starts_with('€') && x.contains("7,00")));
            assert!(ok, "{attendu} absent : {:?}", &textes_vus[..textes_vus.len().min(40)]);
        }
        assert!(textes_vus.iter().any(|x| x.starts_with("Partial estimate") || x.starts_with("Coverage")));
        assert!(textes_vus.iter().any(|x| x.contains("171K")) && textes_vus.iter().any(|x| x.contains("313K")));
        // Contrôles : périodes, ventilation, une zone par jour, menu et flèches, Actualiser.
        for k in 0..3 {
            assert!(zones.contains(&Zone::Option(id_de("depenses_periode"), k)));
        }
        assert!(zones.contains(&Zone::Option(id_de("depenses_ventilation"), 1)));
        assert!(zones.contains(&Zone::Jour(0)) && zones.contains(&Zone::Jour(1)));
        assert!(zones.contains(&Zone::JourMenu) && zones.contains(&Zone::JourNav(-1)) && zones.contains(&Zone::JourNav(1)));
        assert!(zones.contains(&Zone::Lien(L_ACTUALISER)));
        assert!(!zones.contains(&Zone::JourRaz), "Clear seulement quand un jour est choisi");
        let choisi = rendre(&base(&v, &ps, Some(0), Some(&t), max));
        let zs: Vec<Zone> = (0..=4).flat_map(|k| rendre(&base(&v, &ps, Some(0), Some(&t), max * k as f64 / 4.0)).vue.zones.iter().map(|z| z.1).collect::<Vec<_>>()).collect();
        let _ = choisi;
        assert!(zs.contains(&Zone::JourRaz), "jour choisi : bouton Clear");
        // Le jour choisi change le détail affiché.
        let tout = |j| (0..=4).any(|k| { let r = rendre(&base(&v, &ps, Some(j), Some(&t), max * k as f64 / 4.0)); textes(&r).iter().any(|x| x == "Dec 1, 2026") });
        assert!(tout(0));
        // Sans données : message, pas de tableau, mais les réglages restent.
        let vide = rendre(&base(&v, &ps, None, None, 0.0));
        assert!(textes(&vide).iter().any(|x| x == "No usage yet"));
        assert!(!vide.vue.zones.iter().any(|z| matches!(z.1, Zone::Jour(_))));
    }

    #[test]
    fn bouton_de_barre_masque_et_affiche() {
        let v = Valeurs::default();
        let ps = provs();
        let cx = |vis: bool| Ctx { lang: Lang::Fr, v: &v, provs: &ps, volet: Volet::Reglage(0), recherche: "", defil: 0.0, defil_barre: 0.0, demarrage: false, relais: "", version: "1", build: "1", peut_reculer: false, peut_avancer: false, barre_visible: vis, tableau: None, usage: None, jour: None, jours: &[], jeton_apercu: "", sources: &[], dessiner_recherche: true };
        let ouverte = rendre(&cx(true));
        let fermee = rendre(&cx(false));
        for r in [&ouverte, &fermee] {
            assert_eq!(r.vue.zones.iter().filter(|(_, k)| *k == Zone::BarreLaterale).count(), 1);
        }
        assert!(ouverte.vue.zones.iter().any(|(_, k)| matches!(k, Zone::Volet(_))));
        assert!(!fermee.vue.zones.iter().any(|(_, k)| matches!(k, Zone::Volet(_) | Zone::Prov(_) | Zone::Tri)), "barre masquée : plus de liste");
        let (z, _) = fermee.vue.zones.iter().find(|(_, k)| *k == Zone::BarreLaterale).unwrap();
        assert!(z.x < BARRE, "le bouton reste accessible à gauche");
        assert!(!ouverte.vue.ops.iter().any(|o| matches!(o, Op::Rect { r, coul, .. } if r.x == 18.0 && coul.base == Base::Accent)), "sélection grise, pas d'accent plein");
    }


    #[test]
    fn echelle_ronde() {
        assert_eq!(echelle(0.23), (0.4, vec![0.0, 0.5, 1.0]), "0, 0,20, 0,40 : comme CodexBar");
        assert_eq!(echelle(30.78), (40.0, vec![0.0, 0.5, 1.0]));
        let (h, g) = echelle(0.0);
        assert!(h > 0.0 && g[0] == 0.0);
        let (h, g) = echelle(7.0);
        assert!(h >= 7.0 && g.len() >= 3);
    }
    #[test]
    fn couper_en_lignes() {
        assert_eq!(couper("un deux trois", 1000.0, 11.0), vec!["un deux trois"]);
        let l = couper("un deux trois quatre cinq six sept huit neuf dix onze douze", 80.0, 11.0);
        assert!(l.len() > 2 && l.iter().all(|x| !x.is_empty()));
        assert_eq!(l.join(" "), "un deux trois quatre cinq six sept huit neuf dix onze douze");
    }
    #[test]
    fn graphique_trois_modes() {
        let j = vec![1.0, 2.0, 3.0, 0.0, 5.0, 1.0, 1.0, 4.0];
        assert_eq!(graphique(&j, "jour", 0.0, 0.0, 300.0, 100.0).len(), 8);
        assert_eq!(graphique(&j, "semaine", 0.0, 0.0, 300.0, 100.0).len(), 2);
        assert_eq!(graphique(&j, "cumul", 0.0, 0.0, 300.0, 100.0).len(), 8);
        assert!(graphique(&[], "jour", 0.0, 0.0, 300.0, 100.0).is_empty());
    }
}
