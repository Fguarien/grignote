#![cfg_attr(not(target_os = "macos"), allow(dead_code))] // consommé par mac.rs/dessin.rs (macOS) ; sous Linux seuls les tests le lisent
//! Cartes de fournisseurs façon CodexBar, calculées en pur : `/api/barre` → données → listes
//! d'ordres de dessin (`Op`) avec leurs hauteurs et leurs zones cliquables. Le rendu AppKit
//! (`dessin.rs`) n'est qu'un interprète de ces ordres : toute la mise en page se teste sous Linux.
//!
//! Design inspiré de CodexBar (Peter Steinberger, licence MIT) : cotes relevées sur sa capture de
//! référence (`docs/codexbar.png`) et sur `UsageMenuCardLayout` / `UsageProgressBar`. Les données,
//! elles, sont celles de Grignote.
use serde_json::Value;

/// Largeur du menu et marge de contenu (278 pt de contenu, comme CodexBar).
pub const LARGEUR: f64 = 310.0;
pub const PAD: f64 = 16.0;
const CONTENU: f64 = LARGEUR - 2.0 * PAD;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct R {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
pub fn r(x: f64, y: f64, w: f64, h: f64) -> R {
    R { x, y, w, h }
}
impl R {
    pub fn contient(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Base {
    Label,
    Secondaire,
    Tertiaire,
    Accent,
    Blanc,
    Noir,
    Separateur,
    Rouge,
    Rgb(f64, f64, f64),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coul {
    pub base: Base,
    pub a: f64,
}
pub const fn c(base: Base) -> Coul {
    Coul { base, a: 1.0 }
}
pub const fn ca(base: Base, a: f64) -> Coul {
    Coul { base, a }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    G,
    C,
    D,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// `y` = milieu vertical de la ligne.
    Texte { x: f64, y: f64, t: String, taille: f64, poids: f64, coul: Coul, align: Align },
    /// Capsule (piste) et remplissage de gauche à droite sur `frac` ∈ [0,1], contour facultatif.
    Jauge { r: R, piste: Coul, plein: Coul, frac: f64, contour: Option<Coul>, marques: Vec<f64> },
    Rect { r: R, rayon: f64, coul: Coul },
    /// `nom` : id de fournisseur (SVG embarqué) ou `sf:<symbole>`.
    Icone { r: R, nom: String, coul: Coul },
    Ligne { x1: f64, x2: f64, y: f64, coul: Coul },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zone {
    Fournisseur(usize),
    Apercu,
    Tableau,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vue {
    pub h: f64,
    pub ops: Vec<Op>,
    pub zones: Vec<(R, Zone)>,
}

// ───────────────────────────── données ─────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Fenetre {
    pub libelle: String,
    pub utilise: f64,
    /// Remise à zéro (epoch s), si l'API la porte.
    pub remise: Option<i64>,
    pub duree_s: Option<f64>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Budget {
    pub libelle: String,
    pub limite: f64,
    pub utilise: f64,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Fournisseur {
    pub id: String,
    pub nom: String,
    pub categorie: String,
    pub plan: Option<String>,
    pub compte: Option<String>,
    pub maj: Option<i64>,
    pub fenetres: Vec<Fenetre>,
    pub budget: Option<Budget>,
    pub aujourdhui: f64,
    pub j30: f64,
    pub facture_30j: Option<f64>,
    pub jetons_jour: Option<f64>,
    pub jetons_30j: Option<f64>,
    pub erreur: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Donnees {
    pub maj: Option<i64>,
    pub fraiche: bool,
    pub alertes: Vec<String>,
    pub fournisseurs: Vec<Fournisseur>,
}

/// « 2026-12-04T09:42:44Z » → epoch s (UTC ; l'API ne rend que du Z).
pub fn epoch_iso(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b' ') {
        return None;
    }
    let n = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let (y, m, d, hh, mm, ss) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let jours = era * 146097 + doe - 719468;
    Some(jours * 86400 + hh * 3600 + mm * 60 + ss)
}

fn f(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}
fn texte(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}
fn positif(x: f64) -> f64 {
    if x > 0.0 { x } else { 0.0 }
}

pub fn analyser(v: &Value) -> Donnees {
    let mut d = Donnees {
        maj: v["maj"].as_str().and_then(epoch_iso),
        fraiche: v["vue_fraiche"].as_bool().unwrap_or(true),
        ..Default::default()
    };
    for a in v["alertes"].as_array().into_iter().flatten() {
        if let Some(t) = a.as_str().map(String::from).or_else(|| texte(&a["message"])).or_else(|| texte(&a["texte"])) {
            d.alertes.push(t);
        }
    }
    for p in v["fournisseurs"].as_array().into_iter().flatten() {
        let fen = p["fenetres"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|w| {
                Some(Fenetre {
                    libelle: texte(&w["libelle"])?,
                    utilise: f(&w["utilise_pct"]).or_else(|| f(&w["restant_pct"]).map(|r| 100.0 - r))?,
                    remise: w["remise"].as_str().and_then(epoch_iso),
                    duree_s: f(&w["duree_min"]).map(|m| m * 60.0),
                })
            })
            .collect();
        let budget = p["etat"].as_object().and_then(|_| {
            Some(Budget { libelle: texte(&p["etat"]["libelle"])?, limite: f(&p["etat"]["limite"])?, utilise: f(&p["etat"]["utilise"])? })
        });
        let conso = |k: &str| f(&p["conso"][k]).map(positif).unwrap_or(0.0);
        d.fournisseurs.push(Fournisseur {
            id: p["id"].as_str().unwrap_or("?").into(),
            nom: p["nom"].as_str().unwrap_or("?").into(),
            categorie: p["categorie"].as_str().unwrap_or("").into(),
            plan: texte(&p["plan"]),
            compte: texte(&p["compte"]).or_else(|| texte(&p["email"])),
            maj: p["maj"].as_str().and_then(epoch_iso),
            fenetres: fen,
            budget,
            aujourdhui: conso("aujourdhui"),
            j30: conso("30j"),
            facture_30j: f(&p["facture"]["30j"]).map(positif).filter(|x| *x > 0.0),
            jetons_jour: f(&p["jetons"]["aujourdhui"]),
            jetons_30j: f(&p["jetons"]["30j"]),
            erreur: texte(&p["erreur"]),
        });
    }
    d
}

/// Onglets : tous les fournisseurs de l'API (comme CodexBar, qui garde ceux sans donnée).
pub fn visibles(d: &Donnees) -> Vec<&Fournisseur> {
    d.fournisseurs.iter().collect()
}

/// Les deux voies de l'icône de barre : part **restante** (%) de la 1re fenêtre (ou du budget) et
/// de la 2e (ou du budget quand une fenêtre existe aussi).
pub fn voies(p: &Fournisseur) -> (Option<f64>, Option<f64>) {
    let rest = |u: f64| (100.0 - u).clamp(0.0, 100.0);
    let b = p.budget.as_ref().filter(|b| b.limite > 0.0).map(|b| rest(b.utilise / b.limite * 100.0));
    let w0 = p.fenetres.first().map(|w| rest(w.utilise));
    let w1 = p.fenetres.get(1).map(|w| rest(w.utilise));
    (w0.or(b), w1.or(if w0.is_some() { b } else { None }))
}

/// Fournisseur porté par l'icône de barre : celui dont la voie 1 est la plus entamée.
pub fn pour_icone<'a>(v: &[&'a Fournisseur]) -> Option<&'a Fournisseur> {
    v.iter().copied().filter_map(|p| voies(p).0.map(|r| (p, r))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
}

// ───────────────────────────── formats ─────────────────────────────

pub fn eur(x: f64) -> String {
    let neg = x < 0.0;
    let cents = (x.abs() * 100.0).round() as u64;
    let (ent, frac) = (cents / 100, cents % 100);
    let s = ent.to_string();
    let mut g = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            g.push('\u{202f}');
        }
        g.push(ch);
    }
    format!("{}{g},{frac:02}\u{a0}€", if neg && cents > 0 { "-" } else { "" })
}

pub fn pct(x: f64) -> String {
    format!("{}\u{a0}%", x.round() as i64)
}

/// « 3 h 53 min », « 3 j 20 h », « 45 min ».
pub fn duree(secondes: f64) -> String {
    let m = (secondes.max(0.0) / 60.0).floor() as i64;
    let (j, h, mi) = (m / 1440, (m % 1440) / 60, m % 60);
    if j > 0 {
        if h > 0 { format!("{j} j {h} h") } else { format!("{j} j") }
    } else if h > 0 {
        if mi > 0 { format!("{h} h {mi} min") } else { format!("{h} h") }
    } else if mi > 0 {
        format!("{mi} min")
    } else {
        "moins d'1 min".into()
    }
}

/// « 15K », « 218M », « 1,2 G » (jetons).
pub fn jetons(n: f64) -> String {
    let (v, u) = if n >= 1e9 {
        (n / 1e9, "G")
    } else if n >= 1e6 {
        (n / 1e6, "M")
    } else if n >= 1e3 {
        (n / 1e3, "K")
    } else {
        return format!("{}", n.round() as i64);
    };
    if v >= 10.0 { format!("{}{u}", v.round() as i64) } else { format!("{:.1}{u}", v).replace('.', ",") }
}

pub fn maj_relatif(now: i64, t: Option<i64>) -> String {
    let Some(t) = t else { return "Mise à jour inconnue".into() };
    let s = (now - t).max(0);
    match s {
        0..=59 => "Mis à jour à l'instant".into(),
        60..=3599 => format!("Mis à jour il y a {} min", s / 60),
        3600..=86399 => format!("Mis à jour il y a {} h", s / 3600),
        _ => format!("Mis à jour il y a {} j", s / 86400),
    }
}

pub fn libelle_fr(l: &str) -> String {
    match l {
        "Credits" => "Crédits",
        "Balance" => "Solde",
        "Included API" => "API incluse",
        "Monthly Plan" => "Forfait mensuel",
        "Voice slots" => "Emplacements de voix",
        "API credit" => "Crédit API",
        "Session" => "Session",
        "Weekly" => "Semaine",
        "Sonnet" => "Sonnet",
        autre => autre,
    }
    .into()
}

pub fn categorie_fr(c: &str) -> &str {
    match c {
        "cloud" => "Cloud",
        "frontier" => "Modèles",
        "tokens" => "Jetons",
        "services" => "Services",
        autre => autre,
    }
}

fn duree_heuristique(libelle: &str) -> Option<f64> {
    let l = libelle.to_lowercase();
    if l.contains("session") {
        Some(5.0 * 3600.0)
    } else if l.contains("weekly") || l.contains("semaine") || l.contains("week") {
        Some(7.0 * 86400.0)
    } else if l.contains("monthly") || l.contains("mensuel") {
        Some(30.0 * 86400.0)
    } else {
        None
    }
}

// ───────────────────────────── couleurs, icônes ─────────────────────────────

/// Couleur de marque (CodexBar : `ProviderDescriptor.branding.color`).
pub fn couleur_marque(id: &str) -> Coul {
    let h = |x: u32| Base::Rgb(((x >> 16) & 255) as f64 / 255.0, ((x >> 8) & 255) as f64 / 255.0, (x & 255) as f64 / 255.0);
    c(match id {
        "claude" | "claudeplatform" => h(0xCC7C5E),
        "grok" => h(0x10A37F),
        "gemini" => h(0xAB87EA),
        "openrouter" => h(0x6467F2),
        "moonshot" => h(0xFE603C),
        "deepseek" => h(0x4D6BFE),
        "mistral" => h(0xFF5229),
        "xai" => h(0x8E8E93),
        "elevenlabs" => h(0xEBEBE6),
        "huggingface" => h(0xFFD21E),
        "hetzner" => h(0xD50C2D),
        "ovh" => h(0x3A6FE0),
        "infomaniak" => h(0x0098FF),
        _ => h(0x8E8E93),
    })
}

/// Nom d'icône : fournisseur à SVG embarqué, sinon symbole SF.
pub fn nom_icone(id: &str) -> String {
    match id {
        "claude" | "claudeplatform" | "grok" | "gemini" | "openrouter" | "deepseek" | "mistral" | "xai" | "elevenlabs" | "huggingface" | "hetzner" | "ovh" | "infomaniak" => id.into(),
        "moonshot" => "kimi".into(),
        _ => "sf:circle.grid.2x2".into(),
    }
}

// ───────────────────────────── mises en page ─────────────────────────────

fn texte_op(x: f64, y: f64, t: impl Into<String>, taille: f64, poids: f64, coul: Coul, align: Align) -> Op {
    Op::Texte { x, y, t: t.into(), taille, poids, coul, align }
}

/// Colonnes de la grille d'onglets (CodexBar : 4 colonnes, Aperçu en premier).
const COLONNES: usize = 4;

/// Libellé d'onglet (CodexBar : le nom du fournisseur, sur 58 pt à 10 pt).
pub fn nom_onglet(p: &Fournisseur) -> String {
    match p.id.as_str() {
        "claudeplatform" => "Console".into(),
        "moonshot" => "Kimi".into(),
        _ => p.nom.split(" (").next().unwrap_or(&p.nom).into(),
    }
}

/// Grille d'onglets : « Aperçu » (indice 0), puis un onglet par fournisseur, 4 par rangée,
/// onglet choisi en bleu accent arrondi, jauge colorée sous les autres. `sel` : 0 = Aperçu,
/// i + 1 = fournisseur i.
pub fn commutateur(v: &[&Fournisseur], sel: usize) -> Vue {
    let n = v.len() + 1;
    let rangees = n.div_ceil(COLONNES);
    let mut out = Vue::default();
    let marge = 8.0;
    let pas = (LARGEUR - 2.0 * marge) / COLONNES as f64;
    let w = 58.0_f64.min(pas - 2.0);
    for i in 0..n {
        let (rg, col) = (i / COLONNES, i % COLONNES);
        let x = marge + col as f64 * pas + (pas - w) / 2.0;
        let y = 5.0 + rg as f64 * 39.0;
        let choisi = i == sel;
        if choisi {
            out.ops.push(Op::Rect { r: r(x, y, w, 35.0), rayon: 6.0, coul: c(Base::Accent) });
        }
        let texte = if choisi { c(Base::Blanc) } else { c(Base::Secondaire) };
        let (icone, nom, p) = if i == 0 {
            ("sf:square.grid.2x2".to_string(), "Aperçu".to_string(), None)
        } else {
            (nom_icone(&v[i - 1].id), nom_onglet(v[i - 1]), Some(v[i - 1]))
        };
        out.ops.push(Op::Icone { r: r(x + (w - 16.0) / 2.0, y + 2.0, 16.0, 16.0), nom: icone, coul: texte });
        out.ops.push(texte_op(x + w / 2.0, y + 23.5, nom, 10.0, if choisi { 0.23 } else { 0.0 }, texte, Align::C));
        if let Some(p) = p {
            let restant = voies(p).0;
            let (piste, plein) = if choisi {
                (ca(Base::Blanc, 0.3), c(Base::Blanc))
            } else {
                (ca(Base::Tertiaire, 0.5), couleur_marque(&p.id))
            };
            out.ops.push(Op::Jauge { r: r(x + 6.0, y + 30.0, w - 12.0, 3.0), piste, plein, frac: restant.unwrap_or(0.0) / 100.0, contour: None, marques: vec![] });
        }
        let zone = if i == 0 { Zone::Apercu } else { Zone::Fournisseur(i - 1) };
        out.zones.push((r(marge + col as f64 * pas, y, pas, 35.0), zone));
    }
    out.h = 5.0 + rangees as f64 * 35.0 + (rangees - 1) as f64 * 4.0 + 7.0;
    out.ops.push(Op::Ligne { x1: PAD, x2: LARGEUR - PAD, y: out.h - 0.5, coul: c(Base::Separateur) });
    out
}

/// Chiffres de la vue Aperçu (« Usage & Spend · 30d » de CodexBar), calculés sur 30 jours.
#[derive(Clone, Debug, PartialEq)]
pub struct Synthese {
    pub total: f64,
    pub avec_depenses: usize,
    pub abonnements: usize,
    pub jours_couverts: usize,
    pub jours_demandes: usize,
    pub tarifes: usize,
    pub non_tarifes: usize,
    pub non_mesures: usize,
    pub estimes: usize,
}

pub fn synthese(d: &Donnees) -> Synthese {
    let tous = &d.fournisseurs;
    let avec = tous.iter().filter(|p| p.j30 > 0.0).count();
    let erreurs = tous.iter().filter(|p| p.erreur.is_some() && p.j30 <= 0.0).count();
    Synthese {
        total: tous.iter().map(|p| p.j30).sum(),
        avec_depenses: avec,
        abonnements: tous.len(),
        jours_couverts: if d.maj.is_some() { 30 } else { 0 },
        jours_demandes: 30,
        tarifes: avec,
        non_tarifes: tous.len() - avec - erreurs,
        non_mesures: erreurs,
        estimes: 0,
    }
}

pub fn texte_synthese(s: &Synthese) -> Vec<String> {
    let approx = if s.non_mesures > 0 { "~" } else { "" };
    vec![
        "Usage et dépenses · 30 j".into(),
        format!("{approx}{}", eur(s.total)),
        format!("{} sur {} abonnements ont des dépenses", s.avec_depenses, s.abonnements),
        format!("Couverture : {} / {} · Mesuré et au tarif catalogue", s.jours_couverts, s.jours_demandes),
        format!("Tarifés {} · Non tarifés {} · Non mesurés {} · Estimés {}", s.tarifes, s.non_tarifes, s.non_mesures, s.estimes),
    ]
}

/// Section « Usage et dépenses · 30 j » de l'onglet Aperçu (cotes relevées sur CodexBar 0.85.0).
pub fn apercu(d: &Donnees) -> Vue {
    let t = texte_synthese(&synthese(d));
    let ops = vec![
        texte_op(PAD, 22.0, &t[0], 13.0, 0.3, c(Base::Secondaire), Align::G),
        texte_op(PAD, 46.0, &t[1], 22.0, 0.4, c(Base::Label), Align::G),
        texte_op(PAD, 70.0, &t[2], 10.0, 0.0, c(Base::Secondaire), Align::G),
        texte_op(PAD, 91.0, &t[3], 10.0, 0.0, c(Base::Secondaire), Align::G),
        texte_op(PAD, 111.0, &t[4], 10.0, 0.0, c(Base::Secondaire), Align::G),
        Op::Ligne { x1: PAD, x2: LARGEUR - PAD, y: 127.0, coul: c(Base::Separateur) },
    ];
    Vue { h: 127.5, ops, zones: vec![] }
}

/// Fournisseur le plus dépensier sur 30 j (carte montrée sous l'Aperçu).
pub fn plus_depensier<'a>(v: &[&'a Fournisseur]) -> Option<&'a Fournisseur> {
    v.iter().copied().max_by(|a, b| a.j30.total_cmp(&b.j30))
}

const MOIS: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];

/// « 1 janv. 2027 » (UTC).
pub fn date_fr(t: i64) -> String {
    let z = t.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let jour = doy - (153 * mp + 2) / 5 + 1;
    let mois = if mp < 10 { mp + 3 } else { mp - 9 };
    let an = yoe + era * 400 + if mois <= 2 { 1 } else { 0 };
    format!("{jour} {} {an}", MOIS[(mois - 1) as usize])
}

struct Plan {
    ops: Vec<Op>,
    y: f64,
    apres_ligne: bool,
}
impl Plan {
    fn diviseur(&mut self) {
        let y = self.y + 25.5;
        self.ops.push(Op::Ligne { x1: PAD, x2: LARGEUR - PAD, y, coul: c(Base::Separateur) });
        self.y = y;
        self.apres_ligne = true;
    }
    fn titre(&mut self, t: &str) -> f64 {
        let y = self.y + if self.apres_ligne { 26.0 } else { 27.0 };
        self.apres_ligne = false;
        self.ops.push(texte_op(PAD, y, t, 13.0, 0.3, c(Base::Label), Align::G));
        self.y = y;
        y
    }
    /// Barre « utilisé » + textes gauche/droite (budgets).
    fn barre(&mut self, y_titre: f64, frac: f64, tint: Coul, gauche: &str, droite: Option<&str>) {
        let yb = y_titre + 16.0;
        self.ops.push(Op::Jauge { r: r(PAD, yb - 3.0, CONTENU, 6.0), piste: ca(Base::Tertiaire, 0.22), plein: tint, frac, contour: None, marques: vec![] });
        let yt = y_titre + 32.0;
        self.ops.push(texte_op(PAD, yt, gauche, 11.0, 0.0, c(Base::Label), Align::G));
        if let Some(d) = droite {
            self.ops.push(texte_op(LARGEUR - PAD, yt, d, 11.0, 0.0, c(Base::Secondaire), Align::D));
        }
        self.y = yt;
    }
}

/// Ligne de réserve façon CodexBar 0.85 (« 4% in reserve · Lasts until reset »), fenêtres ≥ 2 j.
/// Rend (texte, part restante attendue en fraction).
pub fn reserve(utilise: f64, reste_s: f64, duree_s: f64) -> Option<(String, f64)> {
    if duree_s < 2.0 * 86400.0 || reste_s < 0.0 || reste_s > duree_s {
        return None;
    }
    let attendu = reste_s / duree_s; // part restante si la consommation était linéaire
    let ecart = (100.0 - utilise) - attendu * 100.0;
    let ecoule = duree_s - reste_s;
    let t = if ecart >= 0.0 {
        format!("{} en réserve · Tient jusqu'à la remise", pct(ecart))
    } else {
        let fin = if utilise > 0.0 && ecoule > 0.0 { (100.0 - utilise).max(0.0) / (utilise / ecoule) } else { reste_s };
        format!("{} de déficit · Épuisé dans {}", pct(-ecart), duree(fin.min(reste_s)))
    };
    Some((t, attendu))
}

/// Carte du fournisseur : en-tête (nom, compte, mise à jour, plan), fenêtres de quota en
/// % **restant** avec marqueur de rythme, budget, coût. `actualisation` : relevé en cours.
pub fn carte(p: &Fournisseur, d: &Donnees, now: i64, actualisation: bool) -> Vue {
    let mut pl = Plan { ops: vec![], y: 0.0, apres_ligne: true };
    let tint = couleur_marque(&p.id);
    pl.ops.push(texte_op(PAD, 19.0, &p.nom, 13.0, 0.3, c(Base::Label), Align::G));
    if let Some(compte) = &p.compte {
        pl.ops.push(texte_op(LARGEUR - PAD - 12.0, 19.0, compte, 11.0, 0.0, c(Base::Secondaire), Align::D));
        pl.ops.push(Op::Icone { r: r(LARGEUR - PAD - 8.0, 12.0, 8.0, 14.0), nom: "sf:chevron.right".into(), coul: c(Base::Secondaire) });
    }
    let sous = if actualisation { "Actualisation…".to_string() } else { maj_relatif(now, p.maj.or(d.maj)) };
    pl.ops.push(texte_op(PAD, 36.5, sous, 11.0, 0.0, c(Base::Secondaire), Align::G));
    let plan = p.plan.clone().unwrap_or_else(|| categorie_fr(&p.categorie).to_string());
    if !plan.is_empty() {
        pl.ops.push(texte_op(LARGEUR - PAD, 36.5, plan, 11.0, 0.0, c(Base::Secondaire), Align::D));
    }
    let mut y = 36.5;
    for a in d.alertes.iter().take(3) {
        y += 18.0;
        pl.ops.push(texte_op(PAD, y, a, 11.0, 0.0, c(Base::Rouge), Align::G));
    }
    if !d.fraiche {
        y += 18.0;
        pl.ops.push(texte_op(PAD, y, "Données anciennes", 11.0, 0.0, c(Base::Rouge), Align::G));
    }
    let mut section = false;
    if let Some(e) = &p.erreur {
        let yt = y + 30.0;
        pl.ops.push(texte_op(PAD, yt, "Erreur", 13.0, 0.3, c(Base::Label), Align::G));
        pl.ops.push(texte_op(PAD, yt + 20.0, e, 11.0, 0.0, c(Base::Rouge), Align::G));
        y = yt + 20.0;
        section = true;
    }
    let mut renouvelle: Option<i64> = None;
    for w in &p.fenetres {
        let yt = y + 30.0 - if section && p.fenetres.first() != Some(w) { 1.0 } else { 0.0 };
        let restant = (100.0 - w.utilise).clamp(0.0, 100.0);
        pl.ops.push(texte_op(PAD, yt, format!("{} {} restant", libelle_fr(&w.libelle), pct(restant)), 13.0, 0.3, c(Base::Label), Align::G));
        let reste = w.remise.map(|t| (t - now) as f64);
        if let Some(s) = reste.filter(|s| *s >= 0.0) {
            let titre = format!("{} {} restant", libelle_fr(&w.libelle), pct(restant));
            let long = format!("Remise à zéro dans {}", duree(s));
            // Largeurs estimées (13 pt semi-gras ≈ 7,3 pt/car., 10 pt ≈ 5,1) : on abrège si ça déborde.
            let texte = if titre.chars().count() as f64 * 7.3 + long.chars().count() as f64 * 5.1 > CONTENU - 8.0 { format!("Remise dans {}", duree(s)) } else { long };
            pl.ops.push(texte_op(LARGEUR - PAD, yt, texte, 10.0, 0.0, c(Base::Secondaire), Align::D));
        }
        let duree_w = w.duree_s.or_else(|| duree_heuristique(&w.libelle));
        let res = reste.zip(duree_w).and_then(|(rs, ds)| reserve(w.utilise, rs, ds));
        let marques = res.as_ref().map(|(_, a)| vec![*a]).unwrap_or_default();
        pl.ops.push(Op::Jauge { r: r(PAD, yt + 13.0, CONTENU, 6.0), piste: ca(Base::Tertiaire, 0.22), plein: tint, frac: restant / 100.0, contour: None, marques });
        y = yt + 16.0;
        if let Some((t, _)) = res {
            y += 15.5;
            pl.ops.push(texte_op(PAD, y, t, 11.0, 0.0, c(Base::Secondaire), Align::G));
        }
        if duree_w.is_some_and(|s| s >= 20.0 * 86400.0) {
            renouvelle = renouvelle.or(w.remise);
        }
        section = true;
    }
    if let Some(t) = renouvelle {
        y += 19.0;
        pl.ops.push(texte_op(PAD, y, format!("Forfait renouvelé le {}", date_fr(t)), 11.0, 0.0, c(Base::Secondaire), Align::G));
    }
    pl.y = y;
    pl.apres_ligne = false;
    if let Some(b) = &p.budget {
        if section {
            pl.diviseur();
        }
        let yt = pl.titre(&libelle_fr(&b.libelle));
        let part = if b.limite > 0.0 { b.utilise / b.limite * 100.0 } else { 0.0 };
        let gauche = format!("{} / {}", eur(b.utilise), eur(b.limite));
        pl.barre(yt, (part / 100.0).clamp(0.0, 1.0), tint, &gauche, Some(&format!("{} utilisé", pct(part))));
        section = true;
    }
    if section {
        pl.diviseur();
    } else {
        pl.y = y + 6.0;
        pl.apres_ligne = true;
    }
    let yt = pl.titre("Coût");
    let aj = match p.jetons_jour {
        Some(j) => format!("Aujourd'hui : {} · {} jetons", eur(p.aujourdhui), jetons(j)),
        None => format!("Aujourd'hui : {}", eur(p.aujourdhui)),
    };
    let t30 = match p.jetons_30j {
        Some(j) => format!("30 derniers jours : {} · {} jetons", eur(p.j30), jetons(j)),
        None => format!("30 derniers jours : {}", eur(p.j30)),
    };
    pl.ops.push(texte_op(PAD, yt + 20.0, aj, 11.0, 0.0, c(Base::Label), Align::G));
    pl.ops.push(texte_op(PAD, yt + 39.5, t30, 11.0, 0.0, c(Base::Label), Align::G));
    pl.y = yt + 39.5;
    if let Some(fa) = p.facture_30j {
        pl.y += 19.5;
        pl.ops.push(texte_op(PAD, pl.y, format!("Facturé sur 30 jours : {}", eur(fa)), 11.0, 0.0, c(Base::Label), Align::G));
    }
    pl.ops.push(Op::Icone { r: r(LARGEUR - PAD - 9.0, yt - 7.0, 9.0, 14.0), nom: "sf:chevron.right".into(), coul: c(Base::Secondaire) });
    let z = vec![(r(0.0, yt - 14.0, LARGEUR, pl.y - yt + 28.0), Zone::Tableau)];
    pl.diviseur();
    Vue { h: pl.y + 0.5, ops: pl.ops, zones: z }
}

/// Carte d'erreur globale (aucune donnée) : titre et message.
pub fn carte_vide(message: &str) -> Vue {
    let ops = vec![
        texte_op(PAD, 19.0, "Grignote", 13.0, 0.3, c(Base::Label), Align::G),
        texte_op(PAD, 40.0, message, 11.0, 0.0, c(Base::Rouge), Align::G),
        Op::Ligne { x1: PAD, x2: LARGEUR - PAD, y: 60.0, coul: c(Base::Separateur) },
    ];
    Vue { h: 60.5, ops, zones: vec![] }
}

/// Lignes d'action natives, dans l'ordre de CodexBar : (symbole, titre, raccourci, grisé).
/// (symbole SF, titre, raccourci, grisé)
pub type LignePied = (Option<&'static str>, String, &'static str, bool);

pub fn lignes_pied(version: &str, actualisation: bool) -> Vec<Vec<LignePied>> {
    vec![
        vec![
            (Some("chart.bar"), "Tableau de bord".into(), "", false),
            (Some("waveform.path.ecg"), "Page d'état".into(), "", false),
        ],
        vec![(None, "Actualiser".into(), "⌘R", actualisation)],
        vec![
            (Some("gearshape"), "Réglages…".into(), "⌘,", false),
            (Some("info.circle"), format!("À propos de Grignote Menu (v{version})"), "", false),
            (Some("xmark.rectangle"), "Quitter".into(), "⌘Q", false),
        ],
    ]
}

/// Ligne « Partager l'instantané d'usage… » et sa séparation (capture seulement ; native dans le menu).
pub fn partage_apercu() -> Vue {
    let ops = vec![
        Op::Icone { r: r(15.5, 10.0, 16.0, 16.0), nom: "sf:square.and.arrow.up".into(), coul: c(Base::Label) },
        texte_op(38.5, 18.0, "Partager l'instantané d'usage…", 13.0, 0.0, c(Base::Label), Align::G),
        Op::Ligne { x1: PAD, x2: LARGEUR - PAD, y: 35.5, coul: c(Base::Separateur) },
    ];
    Vue { h: 36.0, ops, zones: vec![] }
}

/// Aperçu des lignes natives pour la capture (le vrai menu a des NSMenuItem natifs).
pub fn actions_apercu(version: &str, actualisation: bool) -> Vue {
    let mut ops = vec![];
    let ligne = |ops: &mut Vec<Op>, y: f64, ic: Option<&str>, t: &str, k: &str, gris: bool| {
        let coul = if gris { c(Base::Tertiaire) } else { c(Base::Label) };
        if let Some(ic) = ic {
            ops.push(Op::Icone { r: r(15.5, y - 8.0, 16.0, 16.0), nom: format!("sf:{ic}"), coul });
        }
        ops.push(texte_op(38.5, y, t, 13.0, 0.0, coul, Align::G));
        if !k.is_empty() {
            ops.push(texte_op(LARGEUR - PAD, y, k, 13.0, 0.0, c(if gris { Base::Tertiaire } else { Base::Secondaire }), Align::D));
        }
    };
    let mut y = 6.0;
    let groupes = lignes_pied(version, actualisation);
    for (g, lignes) in groupes.iter().enumerate() {
        if g > 0 {
            ops.push(Op::Ligne { x1: PAD, x2: LARGEUR - PAD, y: y + 5.0, coul: c(Base::Separateur) });
            y += 10.0;
        }
        for (ic, t, k, gris) in lignes {
            ligne(&mut ops, y + 12.0, *ic, t, k, *gris);
            y += 24.0;
        }
    }
    Vue { h: y + 6.0, ops, zones: vec![] }
}

/// Icône de barre 18 × 18 pt (coordonnées d'en haut) : deux jauges, part restante (CodexBar :
/// `IconRenderer`, barres de 15 pt, 6 et 4 pt de haut). Piste 28 %, contour 44 % (18 % / 28 % si
/// les données sont anciennes) ; voie absente = piste à 45 %.
pub fn icone_barre(haut: Option<f64>, bas: Option<f64>, fraiche: bool) -> Vue {
    let (fp, fc) = if fraiche { (0.28, 0.44) } else { (0.18, 0.28) };
    let voie = |ry: f64, rh: f64, v: Option<f64>| {
        let k = if v.is_some() { 1.0 } else { 0.45 };
        Op::Jauge {
            r: r(1.5, ry, 15.0, rh),
            piste: ca(Base::Noir, fp * k),
            plein: ca(Base::Noir, k),
            frac: v.map(|x| x / 100.0).unwrap_or(0.0).clamp(0.0, 1.0),
            contour: Some(ca(Base::Noir, fc * k)),
            marques: vec![],
        }
    };
    Vue { h: 18.0, ops: vec![voie(2.5, 6.0, haut), voie(11.5, 4.0, bas)], zones: vec![] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn exemple() -> Value {
        json!({"maj":"2026-12-04T09:42:44Z","vue_fraiche":true,"alertes":[],"fournisseurs":[
         {"id":"mistral","nom":"Mistral","categorie":"tokens","conso":{"aujourdhui":0.03,"30j":18.37},"erreur":null,"etat":null,"facture":null,
          "fenetres":[{"libelle":"Included API","utilise_pct":6.97,"remise":"2027-01-01T00:00:00Z"},{"libelle":"Monthly Plan","utilise_pct":0,"remise":"2027-01-01T00:00:00Z"}]},
         {"id":"ovh","nom":"OVHcloud","categorie":"cloud","conso":{"aujourdhui":5.8,"30j":145.46},"etat":{"libelle":"AI Endpoints · mois","limite":60.0,"utilise":27.86},
          "facture":{"30j":178.48},"fenetres":[],"erreur":null},
         {"id":"xai","nom":"xAI","categorie":"tokens","conso":{"aujourdhui":0.0,"30j":0.0},"fenetres":[],"etat":null,"facture":null,"erreur":null}]})
    }

    #[test]
    fn epoch() {
        assert_eq!(epoch_iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(epoch_iso("2026-12-04T09:42:44Z"), Some(1796377364));
        assert_eq!(epoch_iso("2000-03-01T00:00:00Z"), Some(951868800));
        assert_eq!(epoch_iso("n'importe quoi"), None);
    }

    #[test]
    fn formats() {
        assert_eq!(duree(3.0 * 3600.0 + 53.0 * 60.0 + 20.0), "3 h 53 min");
        assert_eq!(duree(3.0 * 86400.0 + 20.0 * 3600.0 + 59.0 * 60.0), "3 j 20 h");
        assert_eq!(duree(2.0 * 86400.0), "2 j");
        assert_eq!(duree(45.0 * 60.0), "45 min");
        assert_eq!(duree(5.0), "moins d'1 min");
        assert_eq!(duree(2.0 * 3600.0), "2 h");
        assert_eq!(eur(1.08), "1,08\u{a0}€");
        assert_eq!(eur(1234.5), "1\u{202f}234,50\u{a0}€");
        assert_eq!(eur(-0.001), "0,00\u{a0}€");
        assert_eq!(pct(2.4), "2\u{a0}%");
        assert_eq!(jetons(15_000.0), "15K");
        assert_eq!(jetons(218_000_000.0), "218M");
        assert_eq!(jetons(1_260_000_000.0), "1,3G");
        assert_eq!(jetons(950.0), "950");
        assert_eq!(maj_relatif(100, Some(100)), "Mis à jour à l'instant");
        assert_eq!(maj_relatif(1000, Some(100)), "Mis à jour il y a 15 min");
        assert_eq!(maj_relatif(100000, Some(100)), "Mis à jour il y a 1 j");
        assert_eq!(maj_relatif(1, None), "Mise à jour inconnue");
    }

    #[test]
    fn analyse_et_visibilite() {
        let d = analyser(&exemple());
        assert_eq!(d.fournisseurs.len(), 3);
        assert!(d.fraiche);
        assert_eq!(visibles(&d).len(), 3);
        assert_eq!(d.fournisseurs[0].fenetres[0].remise, Some(1798761600));
        assert_eq!(d.fournisseurs[1].facture_30j, Some(178.48));
        assert_eq!(d.fournisseurs[1].budget.as_ref().unwrap().limite, 60.0);
    }

    #[test]
    fn voies_icone() {
        let d = analyser(&exemple());
        let (m, o) = (&d.fournisseurs[0], &d.fournisseurs[1]);
        let (h, b) = voies(m);
        assert!((h.unwrap() - 93.03).abs() < 0.01 && b == Some(100.0));
        let (h, b) = voies(o);
        assert!((h.unwrap() - 53.57).abs() < 0.01 && b.is_none());
        let v = visibles(&d);
        assert_eq!(pour_icone(&v).unwrap().id, "ovh");
    }

    #[test]
    fn grille_apercu_en_premier_quatre_colonnes() {
        let mut grand = Donnees::default();
        for i in 0..15 {
            grand.fournisseurs.push(Fournisseur { id: format!("f{i}"), nom: format!("F{i}"), ..Default::default() });
        }
        let v = visibles(&grand);
        let s = commutateur(&v, 0);
        // Aperçu + 15 fournisseurs = 16 onglets, 4 rangées de 4, tous dans la largeur du menu.
        assert_eq!(s.zones.len(), 16);
        assert_eq!(s.zones[0].1, Zone::Apercu);
        assert_eq!(s.zones[1].1, Zone::Fournisseur(0));
        assert!((s.h - (5.0 + 4.0 * 35.0 + 3.0 * 4.0 + 7.0)).abs() < 1e-9, "{}", s.h);
        assert!(s.zones.iter().all(|(z, _)| z.x >= 0.0 && z.x + z.w <= LARGEUR));
        assert_eq!(s.zones[4].0.y, s.zones[0].0.y + 39.0);
        // Un seul fond accent, sur l'onglet choisi (ici l'Aperçu : pas de jauge sous lui).
        assert_eq!(s.ops.iter().filter(|o| matches!(o, Op::Rect { .. })).count(), 1);
        assert!(matches!(&s.ops[0], Op::Rect { r, .. } if r.x < s.zones[1].0.x));
    }

    #[test]
    fn synthese_apercu() {
        let d = analyser(&exemple());
        let s = synthese(&d);
        assert_eq!((s.avec_depenses, s.abonnements, s.tarifes, s.non_tarifes, s.non_mesures), (2, 3, 2, 1, 0));
        assert!((s.total - 163.83).abs() < 1e-9);
        let t = texte_synthese(&s);
        assert_eq!(t[0], "Usage et dépenses · 30 j");
        assert_eq!(t[1], "163,83\u{a0}€");
        assert_eq!(t[2], "2 sur 3 abonnements ont des dépenses");
        assert_eq!(t[3], "Couverture : 30 / 30 · Mesuré et au tarif catalogue");
        assert_eq!(t[4], "Tarifés 2 · Non tarifés 1 · Non mesurés 0 · Estimés 0");
        // Un fournisseur en erreur sans dépense : total approximatif.
        let mut d2 = d.clone();
        d2.fournisseurs[2].erreur = Some("x".into());
        assert!(texte_synthese(&synthese(&d2))[1].starts_with('~'));
        assert!(apercu(&d).h > 120.0);
        assert_eq!(plus_depensier(&visibles(&d)).unwrap().id, "ovh");
    }

    #[test]
    fn dates() {
        assert_eq!(date_fr(1798761600), "1 janv. 2027");
        assert_eq!(date_fr(0), "1 janv. 1970");
        assert_eq!(date_fr(epoch_iso("2026-12-04T09:42:44Z").unwrap()), "4 déc. 2026");
    }

    #[test]
    fn reserve_codexbar() {
        let semaine = 7.0 * 86400.0;
        // 32 % restant à 1 j 22 h de la fin : attendu ≈ 27 % → ≈ 4-5 % en réserve (capture CodexBar 0.85).
        let (t, att) = reserve(68.0, 1.0 * 86400.0 + 22.0 * 3600.0, semaine).unwrap();
        assert!(t.starts_with("5\u{a0}% en réserve · Tient jusqu'à la remise") || t.starts_with("4\u{a0}% en réserve"), "{t}");
        assert!((att - 46.0 / 168.0).abs() < 1e-9);
        let (t, _) = reserve(90.0, semaine / 2.0, semaine).unwrap();
        assert!(t.starts_with("40\u{a0}% de déficit · Épuisé dans "), "{t}");
        assert!(reserve(2.0, 3600.0, 5.0 * 3600.0).is_none());
    }

    #[test]
    fn carte_mistral_a_la_cotes_codexbar() {
        let d = analyser(&exemple());
        let now = epoch_iso("2026-12-04T09:43:00Z").unwrap();
        let v = carte(&d.fournisseurs[0], &d, now, false);
        let textes: Vec<&str> = v.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.as_str()) } else { None }).collect();
        assert!(textes.contains(&"Mis à jour à l'instant"));
        assert!(textes.contains(&"API incluse 93\u{a0}% restant") && textes.contains(&"Forfait mensuel 100\u{a0}% restant"), "{textes:?}");
        assert!(textes.iter().any(|t| t.starts_with("Remise à zéro dans 27 j") || t.starts_with("Remise dans 27 j")), "{textes:?}");
        assert!(textes.iter().any(|t| t.contains("en réserve")), "{textes:?}");
        assert!(textes.iter().any(|t| t.starts_with("Forfait renouvelé le 1 janv. 2027")));
        assert!(textes.contains(&"Coût"));
        assert!(textes.iter().any(|t| t.starts_with("30 derniers jours : 18,37")));
        // 1re fenêtre : titre à +30 sous la ligne de mise à jour (36,5), barre à +13 du titre.
        let ys: Vec<f64> = v.ops.iter().filter_map(|o| if let Op::Texte { y, t, .. } = o { t.starts_with("API incluse").then_some(*y) } else { None }).collect();
        assert!((ys[0] - 66.5).abs() < 1e-9, "{ys:?}");
        // Le forfait mensuel porte un marqueur de rythme ; l'actualisation remplace « Mis à jour ».
        assert!(v.ops.iter().any(|o| matches!(o, Op::Jauge { marques, .. } if marques.len() == 1)));
        let a = carte(&d.fournisseurs[0], &d, now, true);
        assert!(a.ops.iter().any(|o| matches!(o, Op::Texte { t, .. } if t == "Actualisation…")));
        assert!(v.h > 150.0 && v.zones.len() == 1);
    }

    #[test]
    fn carte_budget_et_facture() {
        let d = analyser(&exemple());
        let v = carte(&d.fournisseurs[1], &d, 0, false);
        let textes: Vec<String> = v.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.clone()) } else { None }).collect();
        assert!(textes.iter().any(|t| t == "AI Endpoints · mois"));
        assert!(textes.iter().any(|t| t == "27,86\u{a0}€ / 60,00\u{a0}€"));
        assert!(textes.iter().any(|t| t == "46\u{a0}% utilisé"));
        assert!(textes.iter().any(|t| t.starts_with("Facturé sur 30 jours : 178,48")));
        let frac = v.ops.iter().find_map(|o| if let Op::Jauge { frac, .. } = o { Some(*frac) } else { None }).unwrap();
        assert!((frac - 27.86 / 60.0).abs() < 1e-9);
    }

    #[test]
    fn icone_erreur_et_pied() {
        let i = icone_barre(Some(50.0), None, true);
        assert_eq!(i.ops.len(), 2);
        let Op::Jauge { frac, r, .. } = &i.ops[0] else { panic!() };
        assert!((*frac - 0.5).abs() < 1e-9 && r.w == 15.0 && r.h == 6.0);
        let Op::Jauge { frac, plein, .. } = &i.ops[1] else { panic!() };
        assert_eq!(*frac, 0.0);
        assert!((plein.a - 0.45).abs() < 1e-9);
        let mut d = analyser(&exemple());
        d.fournisseurs[0].erreur = Some("Not logged in".into());
        d.fournisseurs[0].compte = Some("a@b.c".into());
        let v = carte(&d.fournisseurs[0], &d, 0, false);
        assert!(v.ops.iter().any(|o| matches!(o, Op::Texte { t, coul, .. } if t == "Not logged in" && coul.base == Base::Rouge)));
        assert!(v.ops.iter().any(|o| matches!(o, Op::Texte { t, .. } if t == "a@b.c")));
        assert!(carte_vide("hors ligne").h > 40.0);
        // Pied : ordre de CodexBar, Actualiser grisé pendant le relevé.
        let p = lignes_pied("1.2.3", true);
        assert_eq!(p.len(), 3);
        assert_eq!(p[1][0].1, "Actualiser");
        assert!(p[1][0].3 && !lignes_pied("1.2.3", false)[1][0].3);
        assert_eq!(p[2][1].1, "À propos de Grignote Menu (v1.2.3)");
        assert_eq!(p[2].iter().map(|l| l.2).collect::<Vec<_>>(), ["⌘,", "", "⌘Q"]);
        assert!(actions_apercu("1.2.3", false).h > 150.0 && partage_apercu().h > 30.0);
    }
}
