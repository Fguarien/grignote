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
    Jauge { r: R, piste: Coul, plein: Coul, frac: f64, contour: Option<Coul> },
    Rect { r: R, rayon: f64, coul: Coul },
    /// `nom` : id de fournisseur (SVG embarqué) ou `sf:<symbole>`.
    Icone { r: R, nom: String, coul: Coul },
    Ligne { x1: f64, x2: f64, y: f64, coul: Coul },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zone {
    Fournisseur(usize),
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

/// Onglets : un fournisseur sans consommation, sans quota, sans budget ni facture reste caché.
pub fn visibles(d: &Donnees) -> Vec<&Fournisseur> {
    d.fournisseurs
        .iter()
        .filter(|p| p.j30 > 0.0 || p.aujourdhui > 0.0 || !p.fenetres.is_empty() || p.budget.is_some() || p.facture_30j.is_some())
        .collect()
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

/// Ligne de rythme façon CodexBar (« Pace: Behind (-42%) · Lasts to reset »).
pub fn rythme(utilise: f64, reste_s: f64, duree_s: f64) -> Option<String> {
    if duree_s < 2.0 * 86400.0 || reste_s < 0.0 || reste_s > duree_s {
        return None;
    }
    let ecoule = duree_s - reste_s;
    let attendu = ecoule / duree_s * 100.0;
    let delta = utilise - attendu;
    let etat = if delta.abs() < 2.0 {
        "Dans le rythme".to_string()
    } else if delta < 0.0 {
        format!("En retard ({}\u{a0}%)", delta.round() as i64)
    } else {
        format!("En avance (+{}\u{a0}%)", delta.round() as i64)
    };
    let suite = if utilise <= 0.0 || ecoule <= 0.0 {
        "Tient jusqu'au bout".to_string()
    } else {
        let epuise = (100.0 - utilise).max(0.0) / (utilise / ecoule);
        if epuise < reste_s { format!("Épuisé dans {}", duree(epuise)) } else { "Tient jusqu'au bout".to_string() }
    };
    Some(format!("Rythme : {etat} · {suite}"))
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
        "claude" | "claudeplatform" | "grok" | "gemini" | "openrouter" | "deepseek" | "mistral" | "xai" | "elevenlabs" | "huggingface" => id.into(),
        "moonshot" => "kimi".into(),
        "hetzner" => "sf:server.rack".into(),
        "ovh" => "sf:cloud".into(),
        "infomaniak" => "sf:leaf".into(),
        _ => "sf:circle.grid.2x2".into(),
    }
}

// ───────────────────────────── mises en page ─────────────────────────────

fn texte_op(x: f64, y: f64, t: impl Into<String>, taille: f64, poids: f64, coul: Coul, align: Align) -> Op {
    Op::Texte { x, y, t: t.into(), taille, poids, coul, align }
}

/// Libellé d'onglet : 48 pt de large à 6 par rangée, donc court (CodexBar : « Codex », « Claude »).
pub fn nom_onglet(p: &Fournisseur) -> String {
    match p.id.as_str() {
        "claudeplatform" => "Platform".into(),
        "elevenlabs" => "Eleven".into(),
        "huggingface" => "HF".into(),
        "openrouter" => "Router".into(),
        "infomaniak" => "Infoman.".into(),
        "ovh" => "OVH".into(),
        _ => p.nom.split(" (").next().unwrap_or(&p.nom).into(),
    }
}

/// Rangée(s) d'onglets : 6 par rangée au plus, largeurs égales, 48 × 35 pt à 6 onglets.
pub fn commutateur(v: &[&Fournisseur], sel: usize) -> Vue {
    let n = v.len().max(1);
    let rangees = n.div_ceil(6);
    let par = n.div_ceil(rangees);
    let mut out = Vue::default();
    let marge = 8.0;
    let pas = (LARGEUR - 2.0 * marge) / par as f64;
    for (i, p) in v.iter().enumerate() {
        let (rg, col) = (i / par, i % par);
        // dernière rangée éventuellement plus courte : centrée avec la même largeur
        let dans = if rg == rangees - 1 { n - rg * par } else { par };
        let decal = (par - dans) as f64 * pas / 2.0;
        let x = marge + decal + col as f64 * pas;
        let y = 5.0 + rg as f64 * 39.0;
        let w = pas - 1.0;
        let choisi = i == sel;
        if choisi {
            out.ops.push(Op::Rect { r: r(x + 0.5, y, w, 35.0), rayon: 6.0, coul: c(Base::Accent) });
        }
        let texte = if choisi { c(Base::Blanc) } else { c(Base::Secondaire) };
        out.ops.push(Op::Icone { r: r(x + 0.5 + (w - 16.0) / 2.0, y + 2.0, 16.0, 16.0), nom: nom_icone(&p.id), coul: texte });
        let nom = nom_onglet(p);
        out.ops.push(texte_op(x + 0.5 + w / 2.0, y + 23.5, nom, 10.0, if choisi { 0.23 } else { 0.0 }, texte, Align::C));
        if let (Some(restant), _) = voies(p) {
            let l = w - 12.0;
            let (piste, plein) = if choisi {
                (ca(Base::Blanc, 0.3), c(Base::Blanc))
            } else {
                (ca(Base::Tertiaire, 0.5), couleur_marque(&p.id))
            };
            out.ops.push(Op::Jauge { r: r(x + 0.5 + 6.0, y + 30.0, l, 3.0), piste, plein, frac: restant / 100.0, contour: None });
        }
        out.zones.push((r(x, y, pas, 35.0), Zone::Fournisseur(i)));
    }
    out.h = 5.0 + rangees as f64 * 35.0 + (rangees - 1) as f64 * 4.0 + 7.0;
    out.ops.push(Op::Ligne { x1: PAD, x2: LARGEUR - PAD, y: out.h - 0.5, coul: c(Base::Separateur) });
    out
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
    /// Titre au 1er plan puis lignes : retourne le milieu du titre.
    fn titre(&mut self, t: &str) -> f64 {
        let y = self.y + if self.apres_ligne { 26.0 } else { 27.0 };
        self.apres_ligne = false;
        self.ops.push(texte_op(PAD, y, t, 13.0, 0.3, c(Base::Label), Align::G));
        self.y = y;
        y
    }
    fn barre(&mut self, y_titre: f64, frac: f64, tint: Coul, gauche: &str, droite: Option<&str>, rythme: Option<String>) {
        let yb = y_titre + 16.0;
        self.ops.push(Op::Jauge { r: r(PAD, yb - 3.0, CONTENU, 6.0), piste: ca(Base::Tertiaire, 0.22), plein: tint, frac, contour: None });
        let yt = y_titre + 32.0;
        self.ops.push(texte_op(PAD, yt, gauche, 11.0, 0.0, c(Base::Label), Align::G));
        if let Some(d) = droite {
            self.ops.push(texte_op(LARGEUR - PAD, yt, d, 11.0, 0.0, c(Base::Secondaire), Align::D));
        }
        self.y = yt;
        if let Some(rt) = rythme {
            self.y += 19.0;
            self.ops.push(texte_op(PAD, self.y, rt, 11.0, 0.0, c(Base::Secondaire), Align::G));
        }
    }
}

/// Carte du fournisseur sélectionné : en-tête, fenêtres de quota, budget, coût.
pub fn carte(p: &Fournisseur, d: &Donnees, now: i64) -> Vue {
    let mut pl = Plan { ops: vec![], y: 0.0, apres_ligne: true };
    let tint = couleur_marque(&p.id);
    pl.ops.push(texte_op(PAD, 19.0, &p.nom, 13.0, 0.3, c(Base::Label), Align::G));
    pl.ops.push(texte_op(PAD, 36.5, maj_relatif(now, p.maj.or(d.maj)), 11.0, 0.0, c(Base::Secondaire), Align::G));
    let plan = p.plan.clone().unwrap_or_else(|| categorie_fr(&p.categorie).to_string());
    if !plan.is_empty() {
        pl.ops.push(texte_op(LARGEUR - PAD, 36.5, plan, 11.0, 0.0, c(Base::Secondaire), Align::D));
    }
    pl.y = 36.5 - 25.5 + 13.0; // → 1er diviseur à 49,5
    pl.diviseur();
    if !d.fraiche || !d.alertes.is_empty() {
        for a in d.alertes.iter().take(3) {
            pl.y += 18.0;
            pl.ops.push(texte_op(PAD, pl.y, a, 11.0, 0.0, c(Base::Rouge), Align::G));
        }
        if !d.fraiche {
            pl.y += 18.0;
            pl.ops.push(texte_op(PAD, pl.y, "Données anciennes", 11.0, 0.0, c(Base::Rouge), Align::G));
        }
        pl.y -= 8.0;
        pl.apres_ligne = false;
    }
    let mut section = false;
    if let Some(e) = &p.erreur {
        let y = pl.titre("Erreur");
        pl.ops.push(texte_op(PAD, y + 20.0, e, 11.0, 0.0, c(Base::Rouge), Align::G));
        pl.y = y + 20.0;
        section = true;
    }
    for w in &p.fenetres {
        let y = pl.titre(&libelle_fr(&w.libelle));
        let reste = w.remise.map(|t| (t - now) as f64);
        let droite = reste.filter(|s| *s >= 0.0).map(|s| format!("Remise à zéro dans {}", duree(s)));
        let rt = reste.zip(w.duree_s.or_else(|| duree_heuristique(&w.libelle))).and_then(|(rs, ds)| rythme(w.utilise, rs, ds));
        pl.barre(y, (w.utilise / 100.0).clamp(0.0, 1.0), tint, &format!("{} utilisé", pct(w.utilise)), droite.as_deref(), rt);
        section = true;
    }
    if let Some(b) = &p.budget {
        if section {
            pl.diviseur();
        }
        let y = pl.titre(&libelle_fr(&b.libelle));
        let part = if b.limite > 0.0 { b.utilise / b.limite * 100.0 } else { 0.0 };
        let gauche = format!("{} / {}", eur(b.utilise), eur(b.limite));
        pl.barre(y, (part / 100.0).clamp(0.0, 1.0), tint, &gauche, Some(&format!("{} utilisé", pct(part))), None);
        section = true;
    }
    if section {
        pl.diviseur();
    }
    // Coût
    let y = pl.titre("Coût");
    let mut z = vec![];
    let aj = match p.jetons_jour {
        Some(j) => format!("Aujourd'hui : {} · {} jetons", eur(p.aujourdhui), jetons(j)),
        None => format!("Aujourd'hui : {}", eur(p.aujourdhui)),
    };
    let t30 = match p.jetons_30j {
        Some(j) => format!("30 derniers jours : {} · {} jetons", eur(p.j30), jetons(j)),
        None => format!("30 derniers jours : {}", eur(p.j30)),
    };
    pl.ops.push(texte_op(PAD, y + 20.0, aj, 11.0, 0.0, c(Base::Label), Align::G));
    pl.ops.push(texte_op(PAD, y + 39.5, t30, 11.0, 0.0, c(Base::Label), Align::G));
    pl.y = y + 39.5;
    if let Some(fa) = p.facture_30j {
        pl.y += 19.5;
        pl.ops.push(texte_op(PAD, pl.y, format!("Facturé sur 30 jours : {}", eur(fa)), 11.0, 0.0, c(Base::Label), Align::G));
    }
    pl.ops.push(Op::Icone { r: r(LARGEUR - PAD - 9.0, y - 7.0, 9.0, 14.0), nom: "sf:chevron.right".into(), coul: c(Base::Secondaire) });
    z.push((r(0.0, y - 14.0, LARGEUR, pl.y - y + 28.0), Zone::Tableau));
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

/// Aperçu des lignes d'action natives (le vrai menu en a de natives) : sert à la capture seulement.
pub fn actions_apercu() -> Vue {
    let lignes = [
        ("sf:chart.bar", "Tableau de bord"),
        ("sf:waveform.path.ecg", "Page d'état"),
        ("sf:arrow.clockwise", "Actualiser"),
    ];
    let mut ops = vec![];
    let mut y = 18.0;
    for (i, (ic, t)) in lignes.iter().enumerate() {
        ops.push(Op::Icone { r: r(15.5, y - 8.0, 16.0, 16.0), nom: (*ic).into(), coul: c(Base::Label) });
        ops.push(texte_op(38.5, y, *t, 13.0, 0.0, c(Base::Label), Align::G));
        if i + 1 < lignes.len() {
            y += 24.0;
        }
    }
    y += 17.0;
    ops.push(Op::Ligne { x1: PAD, x2: LARGEUR - PAD, y, coul: c(Base::Separateur) });
    for (i, t) in ["Réglages…", "À propos de Grignote Menu", "Quitter"].iter().enumerate() {
        ops.push(texte_op(PAD, y + 18.0 + i as f64 * 24.0, *t, 13.0, 0.0, c(Base::Label), Align::G));
    }
    Vue { h: y + 18.0 + 48.0 + 16.0, ops, zones: vec![] }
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
    fn rythme_codexbar() {
        // 3 % utilisé à 3 j 20 h de la fin d'une semaine : attendu ≈ 45 % → -42 %, tient.
        let semaine = 7.0 * 86400.0;
        let reste = 3.0 * 86400.0 + 20.0 * 3600.0;
        let t = rythme(3.0, reste, semaine).unwrap();
        assert_eq!(t, "Rythme : En retard (-42\u{a0}%) · Tient jusqu'au bout");
        // 90 % consommé à mi-parcours : en avance, épuisé avant la remise à zéro.
        let t = rythme(90.0, semaine / 2.0, semaine).unwrap();
        assert!(t.starts_with("Rythme : En avance (+40\u{a0}%) · Épuisé dans "), "{t}");
        assert!(rythme(50.0, 10.0, 0.0).is_none());
        assert!(rythme(50.0, 20.0, 10.0).is_none());
        // Fenêtre courte (session de 5 h) : pas de ligne de rythme, comme CodexBar.
        assert!(rythme(2.0, 3600.0, 5.0 * 3600.0).is_none());
        assert!(rythme(50.0, 3.5 * 86400.0, semaine).unwrap().contains("Dans le rythme"));
    }

    #[test]
    fn analyse_et_visibilite() {
        let d = analyser(&exemple());
        assert_eq!(d.fournisseurs.len(), 3);
        assert!(d.fraiche);
        let v = visibles(&d);
        assert_eq!(v.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["mistral", "ovh"]);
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
    fn commutateur_rangees() {
        let d = analyser(&exemple());
        let v = visibles(&d);
        let s = commutateur(&v, 0);
        assert_eq!(s.zones.len(), 2);
        assert!((s.h - 47.0).abs() < 1e-9, "{}", s.h);
        // 11 onglets → 2 rangées de 6 et 5, tous dans la largeur du menu.
        let mut grand = Donnees::default();
        for i in 0..11 {
            grand.fournisseurs.push(Fournisseur { id: format!("f{i}"), nom: format!("F{i}"), j30: 1.0, ..Default::default() });
        }
        let v = visibles(&grand);
        let s = commutateur(&v, 7);
        assert_eq!(s.zones.len(), 11);
        assert!(s.h > 47.0 + 35.0);
        assert!(s.zones.iter().all(|(z, _)| z.x >= 0.0 && z.x + z.w <= LARGEUR));
        // Un seul onglet sélectionné : un seul fond accent.
        assert_eq!(s.ops.iter().filter(|o| matches!(o, Op::Rect { .. })).count(), 1);
    }

    #[test]
    fn carte_mistral_a_la_cotes_codexbar() {
        let d = analyser(&exemple());
        let now = epoch_iso("2026-12-04T09:43:00Z").unwrap();
        let v = carte(&d.fournisseurs[0], &d, now);
        let textes: Vec<&str> = v.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.as_str()) } else { None }).collect();
        assert!(textes.contains(&"Mis à jour à l'instant"));
        assert!(textes.contains(&"API incluse") && textes.contains(&"Forfait mensuel"));
        assert!(textes.iter().any(|t| t.starts_with("Remise à zéro dans 27 j")), "{textes:?}");
        assert!(textes.iter().any(|t| t.starts_with("Rythme : ")));
        assert!(textes.contains(&"Coût"));
        assert!(textes.iter().any(|t| t.starts_with("30 derniers jours : 18,37")));
        // Titre d'en-tête à 19 pt, 1er diviseur à 49,5 pt, comme sur la capture de référence.
        let lignes: Vec<f64> = v.ops.iter().filter_map(|o| if let Op::Ligne { y, .. } = o { Some(*y) } else { None }).collect();
        assert!((lignes[0] - 49.5).abs() < 1e-9, "{lignes:?}");
        // 1re section : titre à +26, barre à +16, texte à +32 (cotes de la capture).
        let ys: Vec<f64> = v.ops.iter().filter_map(|o| if let Op::Texte { y, t, .. } = o { (t == "API incluse").then_some(*y) } else { None }).collect();
        assert!((ys[0] - 75.5).abs() < 1e-9, "{ys:?}");
        assert!(v.h > 150.0 && v.zones.len() == 1);
    }

    #[test]
    fn carte_budget_et_facture() {
        let d = analyser(&exemple());
        let v = carte(&d.fournisseurs[1], &d, 0);
        let textes: Vec<String> = v.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.clone()) } else { None }).collect();
        assert!(textes.iter().any(|t| t == "AI Endpoints · mois"));
        assert!(textes.iter().any(|t| t == "27,86\u{a0}€ / 60,00\u{a0}€"));
        assert!(textes.iter().any(|t| t == "46\u{a0}% utilisé"));
        assert!(textes.iter().any(|t| t.starts_with("Facturé sur 30 jours : 178,48")));
        // Jauge du budget : 27,86 / 60.
        let frac = v.ops.iter().find_map(|o| if let Op::Jauge { frac, .. } = o { Some(*frac) } else { None }).unwrap();
        assert!((frac - 27.86 / 60.0).abs() < 1e-9);
    }

    #[test]
    fn icone_et_erreur() {
        let i = icone_barre(Some(50.0), None, true);
        assert_eq!(i.ops.len(), 2);
        let Op::Jauge { frac, r, .. } = &i.ops[0] else { panic!() };
        assert!((*frac - 0.5).abs() < 1e-9 && r.w == 15.0 && r.h == 6.0);
        let Op::Jauge { frac, plein, .. } = &i.ops[1] else { panic!() };
        assert_eq!(*frac, 0.0);
        assert!((plein.a - 0.45).abs() < 1e-9);
        let mut d = analyser(&exemple());
        d.fournisseurs[0].erreur = Some("Not logged in".into());
        let v = carte(&d.fournisseurs[0], &d, 0);
        assert!(v.ops.iter().any(|o| matches!(o, Op::Texte { t, coul, .. } if t == "Not logged in" && coul.base == Base::Rouge)));
        assert!(carte_vide("hors ligne").h > 40.0);
        assert!(actions_apercu().h > 150.0);
    }
}
