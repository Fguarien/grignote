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
    Fenetre,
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
    Partager,
    Volet(u8),
    Bascule(u16),
    Lien(u16),
    /// Menu local d'un réglage (indice du catalogue).
    Choix(u16),
    /// Segment d'un contrôle segmenté : (réglage, indice de l'option).
    Option(u16, u8),
    /// Jeton de la palette (indice) ou de la bande (100 + indice).
    Jeton(u16),
    /// Éditeur de conditionnels : (action, indice). Voir `conditions_ui`.
    Cond(u8, u8),
    /// « Use all-providers layout » : retire la disposition propre du fournisseur choisi.
    BandeToutes,
    /// Menu des fuseaux des statistiques.
    Fuseau,
    /// Retour (-1) / avance (+1) de l'historique des volets.
    Nav(i8),
    /// Fournisseur de la barre latérale des Réglages.
    Prov(u8),
    Tri,
    /// Détail fournisseur : mode d'alerte d'une fenêtre (fournisseur, fenêtre, 0 global / 1 propre / 2 éteint).
    Alerte(u8, u8, u8),
    /// Métrique de la barre d'un fournisseur : (fournisseur, 0 = automatique | 1 + fenêtre).
    Metrique(u8, u8),
    /// Valeur d'un seuil propre (fournisseur, fenêtre, 0 avertissement / 1 critique).
    AlerteVal(u8, u8, u8),
    /// Graphique des dépenses : barre d'un jour, flèche précédent/suivant, menu des jours.
    Jour(u8),
    JourNav(i8),
    JourMenu,
    JourRaz,
    /// Lien « notes de version » d'une carte.
    Changelog,
    /// Pastille de couleur (NSColorPanel) et retour à la couleur de l'API.
    Accent(u8),
    AccentRaz(u8),
    /// Bouton de barre latérale : masque ou affiche la barre.
    BarreLaterale,
    Filtre,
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
    /// Rythme calculé côté Grignote (`UsagePace.weekly`) : part attendue **utilisée**, écart
    /// (< 0 = réserve, > 0 = déficit), tient jusqu'à la remise, épuisement dans (s).
    pub attendu: Option<f64>,
    pub ecart: Option<f64>,
    pub tient: Option<bool>,
    pub epuise_s: Option<f64>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Budget {
    pub libelle: String,
    pub limite: f64,
    pub utilise: f64,
}
/// Passerelle LiteLLM : trafic par période et principaux modèles. Déjà comptée dans les
/// fournisseurs : jamais ajoutée au total général.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Passerelle {
    pub inclus: bool,
    /// (période, €, requêtes, échecs, jetons)
    pub trafic: Vec<(String, f64, f64, f64, f64)>,
    /// (modèle, €, requêtes, échecs)
    pub modeles: Vec<(String, f64, f64, f64)>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Fournisseur {
    pub id: String,
    pub nom: String,
    pub categorie: String,
    pub plan: Option<String>,
    pub compte: Option<String>,
    pub couleur: Option<Coul>,
    pub renouvellement: Option<i64>,
    /// « Limit Reset Credits » : (disponibles, échéances).
    pub credits: Option<(u32, Vec<i64>)>,
    pub jours_couverts: Option<u32>,
    pub tarification: Option<String>,
    pub maj: Option<i64>,
    pub fenetres: Vec<Fenetre>,
    pub budget: Option<Budget>,
    pub aujourdhui: f64,
    pub j30: f64,
    pub facture_30j: Option<f64>,
    pub jetons_jour: Option<f64>,
    pub jetons_30j: Option<f64>,
    pub erreur: Option<String>,
    /// `solde.texte` (CodexBar : la ligne de solde sous la barre).
    pub solde: Option<String>,
    pub passerelle: Option<Passerelle>,
    /// Lignes de détail : (libellé, valeur).
    pub lignes: Vec<(String, String)>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Donnees {
    pub maj: Option<i64>,
    pub fraiche: bool,
    pub alertes: Vec<String>,
    pub fournisseurs: Vec<Fournisseur>,
    /// Séparations ordonnées de Grignote : (id, nom, ids de comptes).
    pub categories: Vec<(String, String, Vec<String>)>,
    pub depenses: Option<Depenses>,
    /// Même vue sur 7 jours (`depenses.7j`) et début du mois en cours (`periodes.mois.debut`).
    pub depenses_7j: Option<Depenses>,
    /// Objet `usage` de /api/barre (périodes 7j/30j/90j/mois/tout, série quotidienne, carte d'activité…).
    pub usage: Option<Usage>,
    pub debut_mois: Option<String>,
    /// Dollars pour 1 € (`taux.usd_par_eur`), 0 si l'API n'en donne pas.
    pub usd_par_eur: f64,
}

/// (jour ISO, total €, € par fournisseur)
pub type Jour = (String, f64, Vec<(String, f64)>);

fn passerelle(v: &Value) -> Option<Passerelle> {
    v.as_object()?;
    let mut trafic: Vec<(String, f64, f64, f64, f64)> = v["trafic"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, t)| (k.clone(), f(&t["eur"]).unwrap_or(0.0), f(&t["requetes"]).unwrap_or(0.0), f(&t["echecs"]).unwrap_or(0.0), f(&t["jetons"]).unwrap_or(0.0)))
        .collect();
    let rang = |k: &str| ["aujourdhui", "recent", "7j", "mois", "30j"].iter().position(|x| *x == k).unwrap_or(9);
    trafic.sort_by_key(|t| rang(&t.0));
    let mut modeles: Vec<(String, f64, f64, f64)> = v["modeles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| Some((texte(&m["modele"])?, f(&m["eur"]).unwrap_or(0.0), f(&m["requetes"]).unwrap_or(0.0), f(&m["echecs"]).unwrap_or(0.0))))
        .collect();
    modeles.sort_by(|a, b| b.1.total_cmp(&a.1));
    Some(Passerelle { inclus: v["inclus_dans_fournisseurs"].as_bool().unwrap_or(true), trafic, modeles })
}

/// Entier groupé par milliers (« 254 406 »).
pub fn entier(n: f64) -> String {
    let t = (n.round() as i64).to_string();
    let mut s = String::new();
    for (i, ch) in t.chars().enumerate() {
        if i > 0 && (t.len() - i).is_multiple_of(3) {
            s.push('\u{a0}');
        }
        s.push(ch);
    }
    s
}

/// `depenses["30j"]` de /api/barre : la vue « Usage & Spend » de CodexBar.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Depenses {
    pub total_eur: f64,
    pub jetons: f64,
    pub avec_depense: usize,
    pub abonnements: usize,
    pub jours: usize,
    pub sur: usize,
    pub tarifes: usize,
    pub non_tarifes: usize,
    pub non_mesures: usize,
    pub estimes: usize,
    /// (jour ISO, total €, € par fournisseur) sur 30 jours.
    pub par_jour: Vec<Jour>,
    /// (modèle, €, jetons), du plus cher au moins cher.
    pub par_modele: Vec<(String, f64, f64)>,
    /// Jetons par nature : entrée, sortie, cache lu, cache écrit, raisonnement.
    pub detail: Option<[f64; 5]>,
    pub par_fournisseur: Vec<DepFourn>,
    pub modeles: Vec<DepModele>,
    /// Requêtes de la période et, par jour, (jour, jetons, requêtes) : renseignés par l'objet `usage`.
    pub requetes: f64,
    pub jours_detail: Vec<(String, f64, f64)>,
    /// Modèles de chaque jour (`usage.jours[].par_modele`), du plus cher au moins cher.
    pub jours_modeles: Vec<(String, Vec<DepModele>)>,
}

/// (jour, service, crédits, unité), (jour, montant, devise), (jour, [(libellé, % utilisé)]), (libellé, t, % utilisé).
pub type CreditJour = (String, String, f64, String);
pub type Solde = (String, f64, String);
pub type FenetresJour = (String, Vec<(String, f64)>);
pub type PointFenetre = (String, i64, f64);

/// Objet `usage` de /api/barre.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    /// « 7j », « 30j », « 90j », « mois », « tout » → chiffres de la période.
    pub periodes: Vec<(String, Depenses)>,
    /// Jetons par jour sur 365 jours (carte d'activité) : (jour, jetons).
    pub heatmap: Vec<(String, f64)>,
    /// Jetons par jour et par fournisseur : (jour, [(id, jetons)]).
    pub jetons_jour: Vec<(String, Vec<(String, f64)>)>,
    pub heat_total: f64,
    pub heat_releves: usize,
    pub heat_sur: usize,
    /// Fournisseurs en échec de relevé : (id, nom, message).
    pub echecs: Vec<(String, String, String)>,
    pub fuseau: String,
    /// Fuseau des séries quotidiennes (`jours[]`, `par_modele`) : reste Europe/Brussels même si `?fuseau=` change les bornes.
    pub fuseau_donnees: String,
    pub aujourdhui: String,
    /// Jetons par minute sur la dernière heure, par fournisseur : (id, [(t epoch s, jetons)]). Vide si périmé (> 5 min).
    pub live: Vec<(String, Vec<(i64, f64)>)>,
    /// Consommation de crédits par jour : (id, [(jour, service, crédits, unité)]) — openrouter seulement côté API.
    pub credits_jour: Vec<(String, Vec<CreditJour>)>,
    /// Soldes (id, [(jour, montant, devise)]) et utilisation des fenêtres par jour (id, [(jour, [(libellé, % utilisé)])]).
    pub soldes: Vec<(String, Vec<Solde>)>,
    pub fenetres_jours: Vec<(String, Vec<FenetresJour>)>,
    /// Points d'utilisation des fenêtres (id, [(libellé, t epoch s, % utilisé)]).
    pub fenetres_points: Vec<(String, Vec<PointFenetre>)>,
}
/// Un fournisseur dans la ventilation des dépenses.
#[derive(Clone, Debug, PartialEq)]
pub struct DepFourn {
    pub id: String,
    pub nom: String,
    pub eur: f64,
    pub jetons: f64,
    /// « tarife » | « estime » | …
    pub tarification: String,
    pub couleur: Option<Coul>,
}
/// Un modèle dans la ventilation (fournisseur, €, jetons, requêtes).
#[derive(Clone, Debug, PartialEq)]
pub struct DepModele {
    pub modele: String,
    pub fournisseur_id: String,
    pub fournisseur: String,
    pub eur: f64,
    pub jetons: f64,
    pub requetes: f64,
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
        usd_par_eur: v["taux"]["usd_par_eur"].as_f64().unwrap_or(0.0),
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
                    attendu: f(&w["attendu_pct"]),
                    ecart: f(&w["ecart_pct"]),
                    tient: w["tient_jusqu_a_remise"].as_bool(),
                    epuise_s: f(&w["epuise_dans_s"]),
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
            couleur: texte(&p["couleur"]).and_then(|h| hex_coul(&h)),
            renouvellement: p["renouvellement"].as_str().and_then(epoch_iso),
            credits: p["credits_remise"].as_object().and_then(|_| {
                let n = p["credits_remise"]["disponibles"].as_u64()? as u32;
                let delais = p["credits_remise"]["delais"].as_array().into_iter().flatten().filter_map(|x| x.as_str().and_then(epoch_iso)).collect();
                Some((n, delais))
            }),
            jours_couverts: p["jours_couverts"].as_u64().map(|n| n as u32),
            tarification: texte(&p["tarification"]),
            maj: p["maj"].as_str().and_then(epoch_iso),
            fenetres: fen,
            budget,
            aujourdhui: conso("aujourdhui"),
            j30: conso("30j"),
            facture_30j: f(&p["facture"]["30j"]).map(positif).filter(|x| *x > 0.0),
            jetons_jour: f(&p["jetons"]["aujourdhui"]),
            jetons_30j: f(&p["jetons"]["30j"]),
            erreur: texte(&p["erreur"]).map(|e| crate::erreurs::nettoyer(&e, true)),
            solde: texte(&p["solde"]["texte"]),
            passerelle: passerelle(&p["passerelle"]),
            lignes: p["lignes"].as_array().into_iter().flatten().filter_map(|l| Some((texte(&l["libelle"])?, texte(&l["valeur"])?))).collect(),
        });
    }
    for c in v["categories"].as_array().into_iter().flatten() {
        let ids = c["fournisseurs"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
        d.categories.push((c["id"].as_str().unwrap_or("").into(), texte(&c["nom_fr"]).unwrap_or_default(), ids));
    }
    d.depenses = depenses(&v["depenses"]["30j"]);
    d.depenses_7j = depenses(&v["depenses"]["7j"]);
    d.usage = usage(&v["usage"]);
    d.debut_mois = texte(&v["periodes"]["mois"]["debut"]);
    d
}

/// Objet `usage` : chaque période est lue comme une `Depenses` (série quotidienne tirée de `usage.jours`).
fn usage(u: &Value) -> Option<Usage> {
    let jours = u["jours"].as_array().cloned().unwrap_or_default();
    let mut periodes = vec![];
    for (nom, p) in u["periodes"].as_object()? {
        let mut j = p.clone();
        if j["total_eur"].is_null() {
            j["total_eur"] = p["eur"].clone();
        }
        for k in ["tarifes", "non_tarifes", "non_mesures", "estimes"] {
            j[k] = p["tarification"][k].clone();
        }
        let Some(mut d) = depenses(&j) else { continue };
        let (debut, fin) = (texte(&p["debut"]).unwrap_or_default(), texte(&p["fin"]).unwrap_or_default());
        for x in &jours {
            let Some(jour) = texte(&x["jour"]) else { continue };
            if (!debut.is_empty() && jour < debut) || (!fin.is_empty() && jour > fin) {
                continue;
            }
            let par: Vec<(String, f64)> = x["par_fournisseur"].as_object().map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), f(&v["eur"])?))).collect()).unwrap_or_default();
            let requetes: f64 = x["par_fournisseur"].as_object().map(|m| m.values().filter_map(|v| f(&v["requetes"])).sum()).unwrap_or(0.0);
            let total: f64 = par.iter().map(|a| a.1).sum();
            d.par_jour.push((jour.clone(), total, par));
            let modeles: Vec<DepModele> = x["par_modele"].as_array().into_iter().flatten().filter_map(|m| Some(DepModele { modele: texte(&m["modele"])?, fournisseur_id: texte(&m["fournisseur_id"]).unwrap_or_default(), fournisseur: texte(&m["fournisseur"]).unwrap_or_default(), eur: f(&m["eur"])?, jetons: f(&m["jetons"]).unwrap_or(0.0), requetes: f(&m["requetes"]).unwrap_or(0.0) })).collect();
            d.jours_modeles.push((jour.clone(), modeles));
            d.jours_detail.push((jour, f(&x["jetons"]).unwrap_or(0.0), requetes));
        }
        periodes.push((nom.clone(), d));
    }
    let heat = &u["heatmap"];
    Some(Usage {
        periodes,
        heatmap: heat["jours"].as_array().into_iter().flatten().filter_map(|x| Some((texte(&x["jour"])?, f(&x["jetons"]).unwrap_or(0.0)))).collect(),
        jetons_jour: jours.iter().filter_map(|x| Some((texte(&x["jour"])?, x["par_fournisseur"].as_object().map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), f(&v["jetons"])?))).collect()).unwrap_or_default()))).collect(),
        heat_total: f(&heat["total_jetons"]).unwrap_or(0.0),
        heat_releves: heat["jours_releves"].as_u64().unwrap_or(0) as usize,
        heat_sur: heat["sur"].as_u64().unwrap_or(0) as usize,
        echecs: u["echecs_releve"]["liste"].as_array().into_iter().flatten().filter_map(|x| Some((texte(&x["id"])?, texte(&x["nom"]).unwrap_or_default(), texte(&x["erreur"]).unwrap_or_default()))).collect(),
        fuseau: texte(&u["fuseau"]).unwrap_or_default(),
        fuseau_donnees: texte(&u["fuseau_donnees"]).unwrap_or_default(),
        aujourdhui: texte(&u["aujourdhui"]).unwrap_or_default(),
        live: u["live"].as_object().into_iter().flatten().map(|(id, pts)| (id.clone(), pts.as_array().into_iter().flatten().filter_map(|p| Some((p["t"].as_i64()?, f(&p["jetons"]).unwrap_or(0.0)))).collect())).collect(),
        credits_jour: u["credits_jour"].as_object().into_iter().flatten().map(|(id, l)| (id.clone(), l.as_array().into_iter().flatten().filter_map(|x| Some((texte(&x["jour"])?, texte(&x["service"]).unwrap_or_default(), f(&x["credits"])?, texte(&x["unite"]).unwrap_or_default()))).collect())).collect(),
        soldes: u["soldes_historique"].as_object().into_iter().flatten().map(|(id, l)| (id.clone(), l.as_array().into_iter().flatten().filter_map(|x| Some((texte(&x["jour"])?, f(&x["montant"])?, texte(&x["devise"]).unwrap_or_default()))).collect())).collect(),
        fenetres_jours: u["fenetres_historique"].as_object().into_iter().flatten().map(|(id, h)| (id.clone(), h["jours"].as_array().into_iter().flatten().filter_map(|x| Some((texte(&x["jour"])?, x["fenetres"].as_array().into_iter().flatten().filter_map(|w| Some((texte(&w["libelle"])?, f(&w["utilise_pct"])?))).collect()))).collect())).collect(),
        fenetres_points: u["fenetres_historique"].as_object().into_iter().flatten().map(|(id, h)| (id.clone(), h["points"].as_array().into_iter().flatten().filter_map(|x| Some((texte(&x["libelle"])?, x["t"].as_i64()?, f(&x["utilise_pct"])?))).collect())).collect(),
    })
}

fn depenses(j: &Value) -> Option<Depenses> {
    let total_eur = f(&j["total_eur"])?;
    let n = |v: &Value| v.as_u64().unwrap_or(0) as usize;
    Some(Depenses {
        total_eur,
        jetons: f(&j["jetons"]).unwrap_or(0.0),
        avec_depense: n(&j["abonnements"]["avec_depense"]),
        abonnements: n(&j["abonnements"]["total"]),
        jours: n(&j["couverture"]["jours"]),
        sur: n(&j["couverture"]["sur"]),
        tarifes: n(&j["tarifes"]),
        non_tarifes: n(&j["non_tarifes"]),
        non_mesures: n(&j["non_mesures"]),
        estimes: n(&j["estimes"]),
        par_jour: j["par_jour"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| {
                let par = x["par_fournisseur"].as_object().map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), f(v)?))).collect()).unwrap_or_default();
                Some((texte(&x["jour"])?, f(&x["total_eur"])?, par))
            })
            .collect(),
        par_modele: j["par_modele"].as_array().into_iter().flatten().filter_map(|x| Some((texte(&x["modele"])?, f(&x["eur"])?, f(&x["jetons"]).unwrap_or(0.0)))).collect(),
        detail: j["jetons_detail"].as_object().map(|o| {
            let g = |k: &str| o.get(k).and_then(f).unwrap_or(0.0);
            [g("entree"), g("sortie"), g("cache_lu"), g("cache_ecrit"), g("raisonnement")]
        }),
        par_fournisseur: j["par_fournisseur"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| Some(DepFourn { id: texte(&x["id"])?, nom: texte(&x["nom"]).unwrap_or_default(), eur: f(&x["eur"])?, jetons: f(&x["jetons"]).unwrap_or(0.0), tarification: texte(&x["tarification"]).unwrap_or_default(), couleur: texte(&x["couleur"]).and_then(|h| hex_coul(&h)) }))
            .collect(),
        requetes: f(&j["requetes"]).unwrap_or(0.0),
        jours_detail: vec![],
        jours_modeles: vec![],
        modeles: j["par_modele"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| Some(DepModele { modele: texte(&x["modele"])?, fournisseur_id: texte(&x["fournisseur_id"]).unwrap_or_default(), fournisseur: texte(&x["fournisseur"]).unwrap_or_default(), eur: f(&x["eur"])?, jetons: f(&x["jetons"]).unwrap_or(0.0), requetes: f(&x["requetes"]).unwrap_or(0.0) }))
            .collect(),
    })
}

/// « #CC7C5E » → couleur.
pub fn hex_coul(h: &str) -> Option<Coul> {
    let h = h.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let x = u32::from_str_radix(h, 16).ok()?;
    Some(c(Base::Rgb(((x >> 16) & 255) as f64 / 255.0, ((x >> 8) & 255) as f64 / 255.0, (x & 255) as f64 / 255.0)))
}

/// Onglets : tous les fournisseurs de l'API, dans l'ordre des séparations de Grignote
/// (`categories`), puis ceux qui n'y figurent pas.
pub fn visibles(d: &Donnees) -> Vec<&Fournisseur> {
    visibles_avec(d, &config())
}
/// Onglets après masquage et ordre locaux des Réglages.
pub fn visibles_avec<'a>(d: &'a Donnees, cfg: &Config) -> Vec<&'a Fournisseur> {
    let tous = tous(d);
    let ids: Vec<String> = tous.iter().map(|p| p.id.clone()).collect();
    let ordre = crate::reglages::ordonner(&ids, &cfg.ordre, &cfg.masques, true);
    ordre.iter().filter_map(|id| tous.iter().find(|p| &p.id == id).copied()).collect()
}
/// Tous les fournisseurs de l'API, dans l'ordre des séparations de Grignote.
pub fn tous(d: &Donnees) -> Vec<&Fournisseur> {
    let mut v: Vec<&Fournisseur> = vec![];
    for (_, _, ids) in &d.categories {
        for id in ids {
            if let Some(p) = d.fournisseurs.iter().find(|p| &p.id == id) {
                v.push(p);
            }
        }
    }
    for p in &d.fournisseurs {
        if !v.iter().any(|q| q.id == p.id) {
            v.push(p);
        }
    }
    v
}

/// Les deux voies de l'icône de barre : part **restante** (%) de la 1re fenêtre (ou du budget) et
/// de la 2e (ou du budget quand une fenêtre existe aussi).
pub fn voies(p: &Fournisseur) -> (Option<f64>, Option<f64>) {
    voies_avec(p, None)
}
/// Idem, avec la fenêtre choisie pour la voie 1 (Réglages › Métrique de la barre).
pub fn voies_avec(p: &Fournisseur, metrique: Option<usize>) -> (Option<f64>, Option<f64>) {
    let rest = |u: f64| (100.0 - u).clamp(0.0, 100.0);
    let b = p.budget.as_ref().filter(|b| b.limite > 0.0).map(|b| rest(b.utilise / b.limite * 100.0));
    let w0 = metrique.and_then(|i| p.fenetres.get(i)).or(p.fenetres.first()).map(|w| rest(w.utilise));
    let w1 = p.fenetres.get(1).map(|w| rest(w.utilise));
    (w0.or(b), w1.or(if w0.is_some() { b } else { None }))
}

/// Fournisseur porté par l'icône de barre : celui dont la voie 1 est la plus entamée.
pub fn pour_icone<'a>(v: &[&'a Fournisseur]) -> Option<&'a Fournisseur> {
    v.iter().copied().filter_map(|p| voies(p).0.map(|r| (p, r))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
}

// ───────────────────────────── formats ─────────────────────────────

/// Réglages d'affichage de la fenêtre Réglages qui touchent le contenu du menu. Instantané global
/// posé par `mac.rs` à chaque changement ; les tests restent sur le défaut.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Montants en dollars (`usd_par_eur` de l'API) au lieu d'euros.
    pub usd: bool,
    pub taux: f64,
    /// Barres « utilisé » au lieu de « restant ».
    pub rempl_utilise: bool,
    /// Marqueurs de seuil sur les barres (Menus › marqueurs d'avertissement).
    pub marqueurs: bool,
    /// Seuils globaux (session, hebdomadaire) et surcharges par fenêtre.
    pub glob: (crate::reglages::Seuil, crate::reglages::Seuil),
    pub surcharges: Vec<crate::reglages::Surcharge>,
    /// Couleurs d'accent locales (id, « #RRGGBB »).
    pub accents: Vec<(String, String)>,
    /// Lignes d'utilisation masquées : « id|libellé de la fenêtre ».
    pub fenetres_masquees: Vec<String>,
    /// Fenêtre qui pilote le pourcentage de la barre, par fournisseur (« id|Libellé »).
    pub metriques: Vec<String>,
    /// Jours ouvrés de la semaine (repères sur la jauge hebdomadaire) ; `None` = automatique, pas de repères.
    pub jours_ouvres: Option<u32>,
    /// 0 = masqués, 1 = discrets, 2 = contrastés.
    pub ticks: u8,
    /// Lien « notes de version » dans la carte des fournisseurs pris en charge.
    pub changelog: bool,
    pub rythme: bool,
    /// Heure de remise à zéro (horloge) au lieu du compte à rebours.
    pub horloge: bool,
    pub masquer_infos: bool,
    pub credits: bool,
    pub survol: bool,
    pub compacte: bool,
    pub cout: bool,
    pub cout_sous_menu: bool,
    pub cout_jours: usize,
    /// Fenêtre de l'historique des coûts : « 1 », « 7 », « 30 », « 90 », « 365 », « mois » ou « tout ».
    pub cout_periode: String,
    /// Graphe du sous-menu : jetons plutôt que coût.
    pub cout_jetons: bool,
    pub cout_comparaison: bool,
    pub masques: Vec<String>,
    pub ordre: Vec<String>,
    pub cout_exclus: Vec<String>,
    /// Décalage local en secondes (est de UTC).
    pub decalage: i64,
}
impl Default for Config {
    fn default() -> Self {
        Config { usd: false, taux: 1.0, rempl_utilise: false, marqueurs: false, glob: (None, None), surcharges: vec![], accents: vec![], fenetres_masquees: vec![], metriques: vec![], jours_ouvres: None, ticks: 1, changelog: false, rythme: true, horloge: false, masquer_infos: false, credits: true, survol: true, compacte: false, cout: true, cout_sous_menu: true, cout_jours: 30, cout_periode: "30".into(), cout_jetons: false, cout_comparaison: false, masques: vec![], ordre: vec![], cout_exclus: vec![], decalage: 0 }
    }
}
/// Réglages (`Valeurs`) → instantané lu par les cartes : pur, donc testable ; `mac.rs` ne fait que l'appeler.
pub fn config_depuis(v: &crate::reglages::Valeurs, taux: f64, decalage: i64) -> Config {
    Config {
        usd: v.texte("devise") == "usd",
        taux,
        rempl_utilise: v.texte("remplissage") == "utilise",
        marqueurs: v.bool("marqueurs_alerte"),
        glob: crate::reglages::seuils(v),
        surcharges: crate::reglages::lire_surcharges(&v.liste("alertes_fenetres")),
        accents: crate::reglages::lire_accents(&v.liste("accents_locaux")),
        fenetres_masquees: v.liste("fenetres_masquees"),
        metriques: v.liste("metrique_fenetre"),
        jours_ouvres: v.texte("jours_ouvres").parse().ok().filter(|n| (2..=7).contains(n)),
        ticks: match v.texte("ticks_jours").as_str() { "hidden" => 0, "high" => 2, _ => 1 },
        changelog: v.bool("liens_changelog"),
        rythme: v.bool("afficher_rythme"),
        horloge: v.texte("heures_remise") == "heure",
        masquer_infos: v.bool("masquer_infos"),
        credits: v.bool("afficher_credits"),
        survol: v.bool("survol_cartes"),
        compacte: v.texte("vue_apercu") == "compacte",
        cout: v.bool("cout_suivi"),
        cout_sous_menu: v.texte("cout_style") == "les_deux",
        cout_jours: v.texte("cout_jours").parse().unwrap_or(30),
        cout_periode: v.texte("cout_jours"),
        cout_jetons: v.texte("cout_graphe_mode") == "tokens",
        cout_comparaison: v.bool("cout_comparaison"),
        masques: v.liste("masques_locaux"),
        ordre: v.liste("ordre_local"),
        cout_exclus: v.liste("cout_exclus"),
        decalage,
    }
}
#[cfg(not(test))]
static CONFIG: std::sync::RwLock<Option<Config>> = std::sync::RwLock::new(None);
// En test, chaque test tourne dans son fil : la configuration y est locale au fil (sinon deux tests
// qui la posent se marchent dessus).
#[cfg(test)]
thread_local! {
    static CONFIG_FIL: std::cell::RefCell<Option<Config>> = const { std::cell::RefCell::new(None) };
}
#[cfg(not(test))]
pub fn config() -> Config {
    CONFIG.read().unwrap().clone().unwrap_or_default()
}
#[cfg(test)]
pub fn config() -> Config {
    CONFIG_FIL.with(|c| c.borrow().clone().unwrap_or_default())
}
/// Survol des cartes actif (réglage « Mettre les cartes en surbrillance au survol »).
pub static SURVOL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub fn poser_config(c: Config) {
    SURVOL.store(c.survol, std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(test))]
    {
        *CONFIG.write().unwrap() = Some(c);
    }
    #[cfg(test)]
    CONFIG_FIL.with(|x| *x.borrow_mut() = Some(c));
}
/// « 14:30 » à l'heure locale (décalage de la configuration).
pub fn heure_locale(t: i64) -> String {
    heure_avec(t, config().decalage)
}
pub fn heure_avec(t: i64, decalage: i64) -> String {
    let s = (t + decalage).rem_euclid(86400);
    format!("{:02}:{:02}", s / 3600, s % 3600 / 60)
}

pub fn eur(x: f64) -> String {
    let cfg = config();
    if cfg.usd {
        return usd(x * cfg.taux);
    }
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

/// « 1 234,50 $ » (les séparateurs restent ceux du français).
pub fn usd(x: f64) -> String {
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
    format!("{}{g},{frac:02}\u{a0}$", if neg && cents > 0 { "-" } else { "" })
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

// ───────────────────────────── couleurs, icônes ─────────────────────────────

/// Couleur de marque (CodexBar : `ProviderDescriptor.branding.color`).
pub fn couleur_marque(id: &str) -> Coul {
    couleur_id(id)
}

/// Couleur d'accent : celle de l'API, sinon la couleur de marque CodexBar.
pub fn teinte(p: &Fournisseur) -> Coul {
    teinte_avec(p, &config())
}
/// Couleur locale (Réglages › fournisseur › Couleur d'accent), sinon `couleur` de l'API, sinon la marque.
pub fn teinte_avec(p: &Fournisseur, cfg: &Config) -> Coul {
    cfg.accents.iter().find(|(i, _)| *i == p.id).and_then(|(_, h)| hex_coul(h)).or(p.couleur).unwrap_or_else(|| couleur_marque(&p.id))
}

fn couleur_id(id: &str) -> Coul {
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
        "claude" | "claudeplatform" | "grok" | "gemini" | "openrouter" | "deepseek" | "mistral" | "xai" | "elevenlabs" | "huggingface" | "hetzner" | "ovh" | "infomaniak" | "zai" | "litellm" | "perplexity" | "opencode" | "typesafe" | "kimi" => id.into(),
        "moonshot" => "kimi".into(),
        _ => "sf:circle.grid.2x2".into(),
    }
}

// ───────────────────────────── mises en page ─────────────────────────────

fn texte_op(x: f64, y: f64, t: impl Into<String>, taille: f64, poids: f64, coul: Coul, align: Align) -> Op {
    Op::Texte { x, y, t: t.into(), taille, poids, coul, align }
}

/// Libellé d'onglet (CodexBar : le nom du fournisseur, sur 58 pt à 10 pt).
pub fn nom_onglet(p: &Fournisseur) -> String {
    match p.id.as_str() {
        "moonshot" => "Moonshot".into(),
        _ => p.nom.split(" (").next().unwrap_or(&p.nom).into(),
    }
}

/// Grille d'onglets : « Aperçu » (indice 0), puis un onglet par fournisseur, 4 par rangée,
/// onglet choisi en bleu accent arrondi, jauge colorée sous les autres. `sel` : 0 = Aperçu,
/// i + 1 = fournisseur i.
pub const PLAQUE_RAYON: f64 = 6.0;

/// Plaque d'une cellule : le bouton lui-même (CodexBar : `layer.cornerRadius = 6` sur le bouton de
/// largeur uniforme). UN seul calcul pour la plaque de sélection (bleue) ET celle du survol (grise).
pub fn rect_plaque(cellule: R) -> R {
    cellule
}

/// Corps du libellé d'un onglet (CodexBar : `smallSystemFontSize - 2` = 9 pt, et 8 pt dès 4 rangées).
pub fn corps_onglet(rangees: usize) -> f64 {
    if rangees >= 4 { 8.0 } else { 9.0 }
}

/// Libellé coupé en queue (« Claude Platf… ») pour tenir dans un bouton de `largeur` pt : chasse moyenne
/// de la police système, 0,56 × le corps.
pub fn titre_tronque(titre: &str, largeur: f64, corps: f64) -> String {
    let max = ((largeur - 8.0) / (0.56 * corps)).floor().max(1.0) as usize;
    let n = titre.chars().count();
    if n <= max {
        titre.to_string()
    } else {
        titre.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    }
}

/// Marge extérieure du sélecteur (CodexBar `switcherOuterPadding` : 16, puis 10, puis 6 si les
/// boutons deviendraient trop étroits).
pub fn marge_commutateur(largeur: f64, n: usize) -> f64 {
    let confort = if n >= 5 { 50.0 } else { 54.0 };
    let moyenne = |m: f64| (largeur - 2.0 * m - n.saturating_sub(1) as f64) / n.max(1) as f64;
    [16.0, 10.0].into_iter().find(|m| moyenne(*m) >= confort).unwrap_or(6.0)
}

fn largeur_max_segment(largeur: f64, n: usize, marge: f64) -> f64 {
    let dispo = largeur - 2.0 * marge - n.saturating_sub(1) as f64;
    if n == 0 || dispo <= 0.0 { 0.0 } else { (dispo / n as f64).floor() }
}

/// Nombre de rangées (CodexBar `switcherRowCount`) : 1 si les segments tiennent à 54 pt (50 avec
/// icônes empilées), sinon 2 à 4, et 4 d'office à partir de 15 segments.
pub fn nb_rangees(largeur: f64, n: usize) -> usize {
    if n <= 1 {
        return 1;
    }
    let max = n.min(4);
    let confort = if n > 3 { 50.0 } else { 54.0 };
    if n >= 15 {
        return max;
    }
    if largeur_max_segment(largeur, n, marge_commutateur(largeur, n)) >= confort {
        return 1;
    }
    (2..=max)
        .find(|r| {
            let par = n.div_ceil(*r);
            largeur_max_segment(largeur, par, marge_commutateur(largeur, par)) >= confort
        })
        .unwrap_or(max)
}

/// Répartition des segments par rangée (CodexBar `splitRows` : base + 1 pour les premières).
pub fn repartition_rangees(n: usize, rangees: usize) -> Vec<usize> {
    let r = rangees.max(1);
    (0..r).map(|i| n / r + usize::from(i < n % r)).collect()
}

/// Géométrie de la grille d'onglets (CodexBar `applyMultiRowLayout`) : largeur uniforme des boutons =
/// plus long libellé + 9 pt, arrondie au pair et bornée par la place disponible ; colonnes réparties de la
/// marge gauche à la marge droite.
pub struct GrilleOnglets {
    pub tailles: Vec<usize>,
    pub largeur: f64,
    pub ecart: f64,
    pub marge: f64,
    pub hauteur: f64,
    pub corps: f64,
}
pub fn grille_onglets(titres: &[String]) -> GrilleOnglets {
    let n = titres.len();
    let tailles = repartition_rangees(n, nb_rangees(LARGEUR, n));
    let colonnes = tailles.iter().copied().max().unwrap_or(1).max(1);
    let corps = corps_onglet(tailles.len());
    let marge = marge_commutateur(LARGEUR, colonnes);
    let permis = largeur_max_segment(LARGEUR, colonnes, marge);
    let pair = |x: f64| if x % 2.0 == 0.0 { x } else { x + 1.0 };
    let voulu = pair((titres.iter().map(|t| t.chars().count()).max().unwrap_or(0) as f64 * 0.56 * corps + 9.0).ceil());
    let permis_pair = if permis % 2.0 == 0.0 { permis } else { permis - 1.0 };
    let largeur = if permis_pair > 0.0 { voulu.min(permis_pair) } else { voulu };
    let ecart = if colonnes > 1 { ((LARGEUR - 2.0 * marge - largeur * colonnes as f64) / (colonnes - 1) as f64).max(1.0) } else { 0.0 };
    let hauteur = if tailles.len() >= 3 { 39.0 } else { 36.0 };
    GrilleOnglets { tailles, largeur, ecart, marge, hauteur, corps }
}

const ESPACE_RANGEES: f64 = 4.0;

pub fn commutateur(v: &[&Fournisseur], sel: usize) -> Vue {
    let n = v.len() + 1;
    let noms: Vec<String> = std::iter::once("Aperçu".to_string()).chain(v.iter().map(|p| nom_onglet(p))).collect();
    let g = grille_onglets(&noms);
    let rangees = g.tailles.len();
    let mut out = Vue::default();
    let positions: Vec<(usize, usize)> = g.tailles.iter().enumerate().flat_map(|(rg, t)| (0..*t).map(move |c| (rg, c))).collect();
    for i in 0..n {
        let (rg, col) = positions[i];
        let y = 5.0 + rg as f64 * (g.hauteur + ESPACE_RANGEES);
        let cellule = r(g.marge + col as f64 * (g.largeur + g.ecart), y, g.largeur, g.hauteur);
        let plaque = rect_plaque(cellule);
        let (x, w) = (plaque.x, plaque.w);
        let choisi = i == sel;
        if choisi {
            out.ops.push(Op::Rect { r: plaque, rayon: PLAQUE_RAYON, coul: c(Base::Accent) });
        }
        let texte = if choisi { c(Base::Blanc) } else { c(Base::Secondaire) };
        let (icone, p) = if i == 0 { ("sf:square.grid.2x2".to_string(), None) } else { (nom_icone(&v[i - 1].id), Some(v[i - 1])) };
        out.ops.push(Op::Icone { r: r(x + (w - 16.0) / 2.0, y + 2.0, 16.0, 16.0), nom: icone, coul: texte });
        out.ops.push(texte_op(x + w / 2.0, y + 18.0 + g.corps * 0.65, titre_tronque(&noms[i], w, g.corps), g.corps, 0.0, texte, Align::C));
        if let Some(p) = p {
            // Souligné d'usage (CodexBar `addQuotaIndicator`) : seulement s'il y a une mesure, 2 pt de haut,
            // à 8 pt des bords et 2 pt du bas, piste tertiaire à 22 %, remplissage à la couleur du fournisseur.
            if let Some(restant) = voies(p).0 {
                out.ops.push(Op::Jauge { r: r(x + 8.0, y + g.hauteur - 4.0, w - 16.0, 2.0), piste: ca(Base::Tertiaire, 0.22), plein: teinte(p), frac: (restant / 100.0).clamp(0.0, 1.0), contour: None, marques: vec![] });
            }
        }
        let zone = if i == 0 { Zone::Apercu } else { Zone::Fournisseur(i - 1) };
        out.zones.push((cellule, zone));
    }
    out.h = 5.0 + rangees as f64 * g.hauteur + (rangees - 1) as f64 * ESPACE_RANGEES + 7.0;
    out.ops.push(Op::Ligne { x1: PAD, x2: LARGEUR - PAD, y: out.h - 0.5, coul: c(Base::Separateur) });
    out
}

/// Chiffres de la vue Aperçu (« Usage & Spend · 30d » de CodexBar), calculés sur 30 jours.
#[derive(Clone, Debug, PartialEq)]
pub struct Synthese {
    pub total: f64,
    pub jetons: Option<f64>,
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
    if let Some(x) = &d.depenses {
        return Synthese {
            total: x.total_eur,
            jetons: Some(x.jetons).filter(|j| *j > 0.0),
            avec_depenses: x.avec_depense,
            abonnements: x.abonnements,
            jours_couverts: x.jours,
            jours_demandes: x.sur,
            tarifes: x.tarifes,
            non_tarifes: x.non_tarifes,
            non_mesures: x.non_mesures,
            estimes: x.estimes,
        };
    }
    let tous: Vec<&Fournisseur> = d.fournisseurs.iter().filter(|p| p.passerelle.is_none()).collect();
    let avec = tous.iter().filter(|p| p.j30 > 0.0).count();
    let erreurs = tous.iter().filter(|p| p.erreur.is_some() && p.j30 <= 0.0).count();
    Synthese {
        total: tous.iter().map(|p| p.j30).sum(),
        jetons: None,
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
    let partiel = s.non_mesures > 0 || s.estimes > 0 || s.jours_couverts < s.jours_demandes;
    let approx = if partiel { "~" } else { "" };
    let mut l2 = format!("{} sur {} abonnements ont des dépenses", s.avec_depenses, s.abonnements);
    if let Some(j) = s.jetons {
        l2 += &format!(" · {approx}{} jetons", jetons(j));
    }
    vec![
        "Usage et dépenses · 30 j".into(),
        format!("{approx}{}", eur(s.total)),
        l2,
        format!("Couverture : {} / {} · Mesuré et au tarif catalogue", s.jours_couverts, s.jours_demandes),
        format!("Tarifés {} · Non tarifés {} · Non mesurés {} · Estimés {}", s.tarifes, s.non_tarifes, s.non_mesures, s.estimes),
    ]
}

/// Section « Usage et dépenses · 30 j » de l'onglet Aperçu (cotes relevées sur CodexBar 0.85.0).
pub fn apercu(d: &Donnees) -> Vue {
    apercu_avec(d, &config())
}
/// Aperçu ; en disposition « compacte » (Réglages › Menu) les deux lignes de détail disparaissent.
pub fn apercu_avec(d: &Donnees, cfg: &Config) -> Vue {
    let t = texte_synthese(&synthese(d));
    let mut ops = vec![
        texte_op(PAD, 22.0, &t[0], 13.0, 0.3, c(Base::Secondaire), Align::G),
        texte_op(PAD, 46.0, &t[1], 22.0, 0.4, c(Base::Label), Align::G),
        texte_op(PAD, 70.0, &t[2], 10.0, 0.0, c(Base::Secondaire), Align::G),
    ];
    if cfg.compacte {
        ops.push(Op::Ligne { x1: PAD, x2: LARGEUR - PAD, y: 87.0, coul: c(Base::Separateur) });
        return Vue { h: 87.5, ops, zones: vec![] };
    }
    ops.push(texte_op(PAD, 91.0, &t[3], 10.0, 0.0, c(Base::Secondaire), Align::G));
    ops.push(texte_op(PAD, 111.0, &t[4], 10.0, 0.0, c(Base::Secondaire), Align::G));
    ops.push(Op::Ligne { x1: PAD, x2: LARGEUR - PAD, y: 127.0, coul: c(Base::Separateur) });
    Vue { h: 127.5, ops, zones: vec![] }
}

/// Fournisseurs que connaît l'app (icônes embarquées) : (id, nom). Ceux que l'API ne rapporte pas
/// figurent dans les Réglages, grisés.
pub const CATALOGUE: &[(&str, &str)] = &[
    ("claude", "Claude"),
    ("claudeplatform", "Claude Platform"),
    ("grok", "Grok"),
    ("gemini", "Gemini"),
    ("openrouter", "OpenRouter"),
    ("kimi", "Kimi"),
    ("deepseek", "DeepSeek"),
    ("mistral", "Mistral"),
    ("xai", "xAI"),
    ("elevenlabs", "ElevenLabs"),
    ("huggingface", "Hugging Face"),
    ("hetzner", "Hetzner"),
    ("ovh", "OVHcloud"),
    ("infomaniak", "Infomaniak"),
    ("zai", "z.ai"),
    ("litellm", "LiteLLM"),
    ("perplexity", "Perplexity"),
    ("typesafe", "TypeSafe"),
];

/// Lignes de détail d'un fournisseur pour son volet de Réglages.
pub fn lignes_fournisseur(p: &Fournisseur, now: i64) -> Vec<(String, String)> {
    let mut v = vec![];
    for w in &p.fenetres {
        let reste = w.remise.map(|t| t - now).filter(|s| *s >= 0).map(|s| format!(" · {}", duree(s as f64))).unwrap_or_default();
        v.push((libelle_fr(&w.libelle).to_string(), format!("{} utilisé{reste}", pct(w.utilise))));
    }
    if let Some(b) = &p.budget {
        v.push((b.libelle.clone(), format!("{} / {}", eur(b.utilise), eur(b.limite))));
    }
    if let Some(s) = &p.solde {
        v.push(("Solde".into(), s.clone()));
    }
    v.push(("Aujourd'hui".into(), eur(p.aujourdhui)));
    v.push(("30 jours".into(), eur(p.j30)));
    v
}

/// Fournisseurs des Réglages : ceux de l'API (masquage local appliqué) puis le reste du catalogue.
pub fn provs_reglages(d: Option<&Donnees>, cfg: &Config, now: i64) -> Vec<crate::reglages::Prov> {
    let mut out: Vec<crate::reglages::Prov> = vec![];
    for p in d.map(tous).unwrap_or_default() {
        out.push(crate::reglages::Prov {
            id: p.id.clone(),
            nom: p.nom.clone(),
            present: true,
            masque: cfg.masques.contains(&p.id),
            erreur: p.erreur.clone(),
            plan: p.plan.clone(),
            compte: p.compte.clone(),
            maj: maj_relatif(now, p.maj.or(d.and_then(|d| d.maj))),
            lignes: lignes_fournisseur(p, now),
            accent: hex_de(teinte_avec(p, cfg)),
            accent_perso: cfg.accents.iter().any(|(i, _)| *i == p.id),
            fenetres: fenetres_alerte(&p.fenetres.iter().map(|w| w.libelle.clone()).collect::<Vec<_>>(), &p.id, cfg),
            metrique: crate::reglages::metrique_index(&cfg.metriques, &p.id, &p.fenetres.iter().map(|w| w.libelle.clone()).collect::<Vec<_>>()).map(|i| i + 1).unwrap_or(0),
            masquees: p.fenetres.iter().filter(|w| cfg.fenetres_masquees.contains(&format!("{}|{}", p.id, w.libelle))).map(|w| w.libelle.clone()).collect(),
        });
    }
    for (id, nom) in CATALOGUE {
        if !out.iter().any(|p| p.id == *id) {
            out.push(crate::reglages::Prov {
                id: id.to_string(),
                nom: nom.to_string(),
                masque: cfg.masques.contains(&id.to_string()),
                accent: hex_de(cfg.accents.iter().find(|(i, _)| i == id).and_then(|(_, h)| hex_coul(h)).unwrap_or_else(|| couleur_marque(id))),
                accent_perso: cfg.accents.iter().any(|(i, _)| i == id),
                fenetres: fenetres_alerte(&[], id, cfg),
                ..Default::default()
            });
        }
    }
    out
}

/// Fenêtres d'un fournisseur avec leur mode d'alerte ; Session et Weekly à défaut de données.
fn fenetres_alerte(libelles: &[String], id: &str, cfg: &Config) -> Vec<(String, crate::reglages::Alerte)> {
    let l: Vec<String> = if libelles.is_empty() { vec!["Session".into(), "Weekly".into()] } else { libelles.to_vec() };
    l.into_iter().map(|w| { let m = crate::reglages::mode_fenetre(&cfg.surcharges, id, &w); (w, m) }).collect()
}
/// « #RRGGBB » d'une couleur (sRGB) ; gris si la couleur n'est pas un RGB.
pub fn hex_de(c: Coul) -> String {
    match c.base {
        Base::Rgb(r, g, b) => format!("#{:02X}{:02X}{:02X}", (r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8),
        _ => "#808080".into(),
    }
}

/// Dépenses des 30 derniers jours (€ par jour, du plus ancien au plus récent), sans les sources exclues.
pub fn jours_depenses(d: &Donnees, exclus: &[String]) -> Vec<f64> {
    let Some(x) = &d.depenses else { return vec![] };
    x.par_jour
        .iter()
        .map(|(_, total, par)| if exclus.is_empty() { *total } else { par.iter().filter(|(id, _)| !exclus.contains(id)).map(|a| a.1).sum() })
        .collect()
}

/// JSON d'export des dépenses (Réglages › Usage et dépenses › Copier / Exporter le JSON).
pub fn export_json(d: &Donnees, exclus: &[String], cfg: &Config) -> String {
    let k = if cfg.usd { cfg.taux } else { 1.0 };
    let jours: Vec<serde_json::Value> = d
        .depenses
        .iter()
        .flat_map(|x| x.par_jour.iter())
        .map(|(j, total, par)| {
            let par: Vec<&(String, f64)> = par.iter().filter(|(id, _)| !exclus.contains(id)).collect();
            let somme: f64 = if exclus.is_empty() { *total } else { par.iter().map(|a| a.1).sum() };
            serde_json::json!({"jour": j, "total": (somme * k * 100.0).round() / 100.0, "par_fournisseur": par.iter().map(|(id, v)| (id.clone(), serde_json::json!((v * k * 100.0).round() / 100.0))).collect::<serde_json::Map<_, _>>()})
        })
        .collect();
    let total: f64 = jours.iter().filter_map(|j| j["total"].as_f64()).sum();
    serde_json::to_string_pretty(&serde_json::json!({"source": "grignote", "devise": if cfg.usd { "USD" } else { "EUR" }, "total": (total * 100.0).round() / 100.0, "jours": jours})).unwrap_or_default()
}

/// Icône de barre recolorée : jauges à la teinte du fournisseur, contraste renforcé pour les
/// écrans inactifs. Sans option, l'icône reste en gabarit noir.
/// `barre_sombre` : apparence du bouton de la barre (`Some(true)` = barre sombre). Une image en couleur
/// n'est pas un gabarit : macOS ne l'adapte pas à la barre. Seul le remplissage prend donc la teinte du
/// fournisseur ; la piste et le contour restent dans la couleur du texte de la barre (blanc sur barre
/// sombre, noir sur barre claire), comme le gabarit de CodexBar, sinon ils disparaissent sur un fond
/// de teinte proche (violet sur violet).
pub fn icone_teinte(mut v: Vue, tint: Option<Coul>, contraste: bool, barre_sombre: Option<bool>) -> Vue {
    for o in &mut v.ops {
        if let Op::Jauge { piste, plein, contour, .. } = o {
            if let Some(t) = tint {
                let k = plein.a;
                let encre = match barre_sombre {
                    Some(true) => Some(Base::Blanc),
                    Some(false) => Some(Base::Noir),
                    None => None,
                };
                piste.base = encre.unwrap_or(t.base);
                plein.base = t.base;
                plein.a = k;
                if let Some(c) = contour {
                    c.base = encre.unwrap_or(t.base);
                }
            }
            if contraste {
                piste.a = (piste.a * 1.8).min(1.0);
                if let Some(c) = contour {
                    c.a = (c.a * 1.8).min(1.0);
                }
            }
        }
    }
    v
}

/// Fournisseur le plus dépensier sur 30 j (carte montrée sous l'Aperçu).
pub fn plus_depensier<'a>(v: &[&'a Fournisseur]) -> Option<&'a Fournisseur> {
    v.iter().copied().filter(|p| p.passerelle.is_none()).max_by(|a, b| a.j30.total_cmp(&b.j30))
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

/// Carte du fournisseur : en-tête (nom, compte, mise à jour, plan), fenêtres de quota en
/// % **restant** avec marqueur de rythme, budget, coût. `actualisation` : relevé en cours.
pub fn carte(p: &Fournisseur, d: &Donnees, now: i64, actualisation: bool) -> Vue {
    carte_avec(p, d, now, actualisation, &config())
}
pub fn carte_avec(p: &Fournisseur, d: &Donnees, now: i64, actualisation: bool, cfg: &Config) -> Vue {
    let mut pl = Plan { ops: vec![], y: 0.0, apres_ligne: true };
    let tint = teinte(p);
    pl.ops.push(texte_op(PAD, 19.0, &p.nom, 13.0, 0.3, c(Base::Label), Align::G));
    if let Some(compte) = p.compte.as_ref().map(|c| if cfg.masquer_infos { crate::reglages::masquer_email(c) } else { c.clone() }) {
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
    for (i, w) in p.fenetres.iter().enumerate().filter(|(_, w)| !cfg.fenetres_masquees.contains(&format!("{}|{}", p.id, w.libelle))) {
        let yt = y + 30.0 - if section && p.fenetres.first() != Some(w) { 1.0 } else { 0.0 };
        let restant = (100.0 - w.utilise).clamp(0.0, 100.0);
        let affiche = if cfg.rempl_utilise { w.utilise.clamp(0.0, 100.0) } else { restant };
        let titre = format!("{} {} {}", libelle_fr(&w.libelle), pct(affiche), if cfg.rempl_utilise { "utilisé" } else { "restant" });
        pl.ops.push(texte_op(PAD, yt, &titre, 13.0, 0.3, c(Base::Label), Align::G));
        let reste = w.remise.map(|t| (t - now) as f64);
        if let Some(s) = reste.filter(|s| *s >= 0.0) {
            let (long, court) = if cfg.horloge {
                let h = heure_avec(w.remise.unwrap_or(0), cfg.decalage);
                (format!("Remise à zéro à {h}"), format!("Remise à {h}"))
            } else {
                (format!("Remise à zéro dans {}", duree(s)), format!("Remise dans {}", duree(s)))
            };
            // Largeurs estimées (13 pt semi-gras ≈ 7,3 pt/car., 10 pt ≈ 5,1) : on abrège si ça déborde.
            let texte = if titre.chars().count() as f64 * 7.3 + long.chars().count() as f64 * 5.1 > CONTENU - 8.0 { court } else { long };
            pl.ops.push(texte_op(LARGEUR - PAD, yt, texte, 10.0, 0.0, c(Base::Secondaire), Align::D));
        }
        // Rythme : calculé par Grignote (attendu_pct, ecart_pct < 0 = réserve) ; rien sans lui.
        let rt = w.ecart.filter(|_| cfg.rythme).map(|e| {
            if e <= 0.0 {
                format!("{} en réserve · Tient jusqu'à la remise", pct(-e))
            } else {
                let fin = w.epuise_s.map(|s| format!(" · Épuisé dans {}", duree(s))).unwrap_or_default();
                format!("{} de déficit{fin}", pct(e))
            }
        });
        let sens = |pos_restant: f64| if cfg.rempl_utilise { 1.0 - pos_restant } else { pos_restant };
        let mut marques: Vec<f64> = w.attendu.filter(|_| cfg.rythme).map(|a| vec![sens((100.0 - a) / 100.0)]).unwrap_or_default();
        if cfg.marqueurs {
            if let Some((a, k)) = crate::reglages::seuil_fenetre(cfg.glob, &cfg.surcharges, &p.id, &w.libelle, i) {
                marques.extend([a, k].iter().map(|m| sens(m / 100.0)));
            }
        }
        pl.ops.push(Op::Jauge { r: r(PAD, yt + 13.0, CONTENU, 6.0), piste: ca(Base::Tertiaire, 0.22), plein: tint, frac: affiche / 100.0, contour: None, marques });
        if let (Some(n), true) = (cfg.jours_ouvres, cfg.ticks > 0 && est_hebdo(&w.libelle)) {
            for k in 1..n {
                let x = PAD + CONTENU * f64::from(k) / f64::from(n);
                pl.ops.push(Op::Rect { r: r(x - 0.5, yt + 13.0, 1.0, 6.0), rayon: 0.0, coul: ca(Base::Label, if cfg.ticks > 1 { 0.75 } else { 0.28 }) });
            }
        }
        y = yt + 16.0;
        if let Some(t) = rt {
            y += 15.5;
            pl.ops.push(texte_op(PAD, y, t, 10.0, 0.0, c(Base::Secondaire), Align::G));
        }
        section = true;
    }
    if let Some(t) = p.renouvellement {
        y += 19.0;
        pl.ops.push(texte_op(PAD, y, format!("Forfait renouvelé le {}", date_fr(t)), 11.0, 0.0, c(Base::Secondaire), Align::G));
        section = true;
    }
    if let Some((n, delais)) = p.credits.as_ref().filter(|_| cfg.credits) {
        y += 34.0;
        pl.ops.push(texte_op(PAD, y, "Crédits de remise de limite", 13.0, 0.3, c(Base::Label), Align::G));
        y += 18.0;
        let disp = if *n == 1 { "1 disponible".to_string() } else { format!("{n} disponibles") };
        pl.ops.push(texte_op(PAD, y, disp, 11.0, 0.3, c(Base::Label), Align::G));
        let ts: Vec<String> = delais.iter().map(|t| duree((*t - now) as f64)).collect();
        if !ts.is_empty() {
            let t = ts.join(" · ");
            let w = t.chars().count() as f64 * 5.3;
            pl.ops.push(texte_op(LARGEUR - PAD, y, t, 10.0, 0.0, c(Base::Secondaire), Align::D));
            pl.ops.push(Op::Icone { r: r(LARGEUR - PAD - w - 16.0, y - 6.0, 12.0, 12.0), nom: "sf:clock".into(), coul: c(Base::Secondaire) });
        }
        section = true;
    }
    if let Some(sd) = p.solde.as_deref().filter(|t| cfg.credits && Some(*t) != p.plan.as_deref()) {
        y += if section { 19.0 } else { 26.0 };
        pl.ops.push(texte_op(PAD, y, sd, 11.0, 0.0, c(Base::Label), Align::G));
        section = true;
    }
    for (l, v) in &p.lignes {
        y += if section { 19.0 } else { 26.0 };
        pl.ops.push(texte_op(PAD, y, l, 11.0, 0.0, c(Base::Label), Align::G));
        pl.ops.push(texte_op(LARGEUR - PAD, y, v, 11.0, 0.0, c(Base::Secondaire), Align::D));
        section = true;
    }
    if let Some(g) = &p.passerelle {
        y += if section { 34.0 } else { 40.0 };
        pl.ops.push(texte_op(PAD, y, "Passerelle", 13.0, 0.3, c(Base::Label), Align::G));
        let noms = [("aujourdhui", "Aujourd'hui"), ("30j", "30 derniers jours")];
        for (k, nom) in noms {
            if let Some(t) = g.trafic.iter().find(|t| t.0 == k) {
                y += 19.0;
                pl.ops.push(texte_op(PAD, y, format!("{nom} : {} · {} requêtes", eur(t.1), entier(t.2)), 11.0, 0.0, c(Base::Label), Align::G));
            }
        }
        if let Some(t) = g.trafic.iter().find(|t| t.0 == "30j") {
            y += 19.0;
            pl.ops.push(texte_op(PAD, y, format!("{} échecs · {} jetons (30 j)", entier(t.3), jetons(t.4)), 11.0, 0.0, c(Base::Label), Align::G));
        }
        if g.inclus {
            y += 17.0;
            pl.ops.push(texte_op(PAD, y, "Inclus dans les fournisseurs, hors total général", 10.0, 0.0, c(Base::Secondaire), Align::G));
        }
        section = true;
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
    if !section {
        pl.y = y + 6.0;
    }
    let mut zones = vec![];
    if cfg.changelog && CLI_CHANGELOG.contains(&p.id.as_str()) {
        let yl = pl.y + 24.0;
        pl.ops.push(Op::Icone { r: r(PAD, yl - 6.0, 12.0, 12.0), nom: "sf:arrow.up.right.square".into(), coul: c(Base::Secondaire) });
        pl.ops.push(texte_op(PAD + 18.0, yl, "Notes de version", 11.0, 0.0, c(Base::Label), Align::G));
        zones.push((r(0.0, yl - 12.0, LARGEUR, 24.0), Zone::Changelog));
        pl.y = yl + 12.0;
    }
    pl.diviseur();
    Vue { h: pl.y + 0.5, ops: pl.ops, zones }
}

/// Fournisseurs à CLI pour lesquels CodexBar ajoute un lien de notes de version.
pub const CLI_CHANGELOG: [&str; 3] = ["claude", "openai", "gemini"];
/// Notes de version de Grignote Menu (CHANGELOG.md du dépôt).
pub const URL_NOTES: &str = "https://github.com/Fguarien/grignote/blob/main/menu/CHANGELOG.md";
/// Lien des notes de version (fork Fguarien de CodexBar).
pub const URL_CHANGELOG: &str = "https://github.com/Fguarien/CodexBar/releases";
pub fn est_hebdo(libelle: &str) -> bool {
    let l = libelle.to_lowercase();
    l.contains("weekly") || l.contains("hebdo")
}

/// Section « Coût » (élément de menu à part, avec chevron et sous-menu d'historique).
#[cfg(test)]
pub fn cout(p: &Fournisseur) -> Vue {
    cout_avec(p, None)
}

/// Totaux courts « 7 / 30 / 90 jours » de CodexBar (`comparisonSummaries`) : seulement ceux qui tiennent
/// strictement dans la fenêtre d'historique choisie, calculés sur la même série quotidienne.
pub fn lignes_comparaison(p: &Fournisseur, d: &Donnees, cfg: &Config) -> Vec<String> {
    let longueur = |c: &Config| serie_historique(Some(p), d, &Config { cout_periode: c.cout_periode.clone(), ..c.clone() }).len();
    let fenetre = longueur(cfg);
    let tout = Config { cout_periode: "tout".into(), cout_jetons: false, ..cfg.clone() };
    let couts = serie_historique(Some(p), d, &tout);
    let jet = d.usage.as_ref().map(|_| serie_historique(Some(p), d, &Config { cout_jetons: true, ..tout.clone() }));
    [7usize, 30, 90]
        .into_iter()
        .filter(|n| *n < fenetre)
        .map(|n| {
            let somme = |s: &[(String, f64)]| s[s.len().saturating_sub(n)..].iter().map(|x| x.1).sum::<f64>();
            let cout = eur(somme(&couts));
            match jet.as_deref().map(somme).filter(|j| *j > 0.0) {
                Some(j) => format!("{n} derniers jours : {cout} · {} jetons", jetons(j)),
                None => format!("{n} derniers jours : {cout}"),
            }
        })
        .collect()
}

pub fn cout_avec(p: &Fournisseur, d: Option<&Donnees>) -> Vue {
    let mut ops = vec![];
    let yt = 25.0;
    ops.push(texte_op(PAD, yt, "Coût", 13.0, 0.3, c(Base::Label), Align::G));
    let aj = match p.jetons_jour.filter(|j| *j > 0.0) {
        Some(j) => format!("Aujourd'hui : {} · {} jetons", eur(p.aujourdhui), jetons(j)),
        None => format!("Aujourd'hui : {}", eur(p.aujourdhui)),
    };
    let t30 = match p.jetons_30j.filter(|j| *j > 0.0) {
        Some(j) => format!("30 derniers jours : {} · {} jetons", eur(p.j30), jetons(j)),
        None => format!("30 derniers jours : {}", eur(p.j30)),
    };
    ops.push(texte_op(PAD, yt + 20.0, aj, 11.0, 0.0, c(Base::Label), Align::G));
    ops.push(texte_op(PAD, yt + 39.5, t30, 11.0, 0.0, c(Base::Label), Align::G));
    let mut y = yt + 39.5;
    let cfg = config();
    if let Some(d) = d.filter(|_| cfg.cout_comparaison) {
        for l in lignes_comparaison(p, d, &cfg) {
            y += 19.5;
            ops.push(texte_op(PAD, y, l, 11.0, 0.0, c(Base::Label), Align::G));
        }
    }
    if let Some(fa) = p.facture_30j {
        y += 19.5;
        ops.push(texte_op(PAD, y, format!("Facturé sur 30 jours : {}", eur(fa)), 11.0, 0.0, c(Base::Label), Align::G));
    }
    ops.push(Op::Icone { r: r(LARGEUR - PAD - 9.0, yt - 7.0, 9.0, 14.0), nom: "sf:chevron.right".into(), coul: c(Base::Secondaire) });
    let ligne = y + 25.5;
    ops.push(Op::Ligne { x1: PAD, x2: LARGEUR - PAD, y: ligne, coul: c(Base::Separateur) });
    let zone = r(0.0, 0.0, LARGEUR, ligne);
    Vue { h: ligne + 0.5, ops, zones: vec![(zone, Zone::Tableau)] }
}


/// Sous-menu Coût de la passerelle : principaux modèles sur 30 jours.
pub fn modeles_passerelle(g: &Passerelle) -> Vue {
    let mut ops = vec![texte_op(PAD, 19.0, "Principaux modèles · 30 j", 13.0, 0.3, c(Base::Label), Align::G)];
    let mut y = 19.0;
    for (nom, e, req, ech) in g.modeles.iter().take(8) {
        y += 21.0;
        ops.push(texte_op(PAD, y, nom, 11.0, 0.0, c(Base::Label), Align::G));
        let fin = if *ech > 0.0 { format!("{} · {} req. · {} éch.", eur(*e), entier(*req), entier(*ech)) } else { format!("{} · {} req.", eur(*e), entier(*req)) };
        ops.push(texte_op(LARGEUR - PAD, y, fin, 10.0, 0.0, c(Base::Secondaire), Align::D));
    }
    if g.modeles.is_empty() {
        y += 21.0;
        ops.push(texte_op(PAD, y, "Aucune donnée", 11.0, 0.0, c(Base::Secondaire), Align::G));
    }
    Vue { h: y + 16.0, ops, zones: vec![] }
}

/// « 2026-11-05 » → « 5 nov. ».
pub fn jour_court(iso: &str) -> String {
    let (m, j) = (iso.get(5..7).and_then(|x| x.parse::<usize>().ok()), iso.get(8..10).and_then(|x| x.parse::<u32>().ok()));
    match (m, j) {
        (Some(m @ 1..=12), Some(j)) => format!("{j} {}", MOIS[m - 1]),
        _ => iso.to_string(),
    }
}

/// Graduation « ronde » du maximum : 1, 2, 2,5, 5, 10 × 10ⁿ.
pub fn echelle(max: f64) -> f64 {
    if max <= 0.0 {
        return 1.0;
    }
    let e = 10f64.powf(max.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|k| k * e).find(|v| *v >= max).unwrap_or(10.0 * e)
}

/// Sous-menu du chevron « Coût » (CodexBar : `CostHistoryChartMenuView`) : histogramme des
/// 30 derniers jours, par jour, du fournisseur (ou de tous pour l'Aperçu), avec graduations.
pub fn historique(p: Option<&Fournisseur>, d: &Donnees) -> Vue {
    let base = historique_couts(p, d);
    match (p, d.usage.as_ref()) {
        (Some(p), Some(u)) => {
            let mut vues = vec![base];
            vues.extend(crate::graphes::tous(p, u));
            empiler_vues(vues)
        }
        _ => base,
    }
}
/// Série du graphe selon « History window » (1, 7, 30, 90, 365 jours, mois en cours, tout) et « Display mode »
/// (coût ou jetons). Avec l'objet `usage`, la série couvre toute la conservation (365 j) ; sans lui, les 30 jours de `depenses`.
pub fn serie_historique(p: Option<&Fournisseur>, d: &Donnees, cfg: &Config) -> Vec<(String, f64)> {
    let mut serie: Vec<(String, f64)> = match (&d.usage, cfg.cout_jetons) {
        (Some(u), true) => u.jetons_jour.iter().map(|(j, par)| (j.clone(), match p { Some(p) => par.iter().find(|(k, _)| *k == p.id).map(|a| a.1).unwrap_or(0.0), None => par.iter().map(|a| a.1).sum() })).collect(),
        (Some(u), false) if u.periodes.iter().any(|x| x.0 == "tout") => u.periodes.iter().find(|x| x.0 == "tout").map(|x| x.1.par_jour.iter().map(|(j, t, par)| (j.clone(), match p { Some(p) => par.iter().find(|(k, _)| *k == p.id).map(|a| a.1).unwrap_or(0.0), None => *t })).collect()).unwrap_or_default(),
        _ => d.depenses.as_ref().map(|x| x.par_jour.iter().map(|(j, t, par)| (j.clone(), match p { Some(p) => par.iter().find(|(k, _)| *k == p.id).map(|a| a.1).unwrap_or(0.0), None => *t })).collect()).unwrap_or_default(),
    };
    serie.sort_by(|a, b| a.0.cmp(&b.0));
    match cfg.cout_periode.as_str() {
        "tout" => serie,
        "mois" => {
            let debut = d.debut_mois.clone().unwrap_or_default();
            serie.into_iter().filter(|x| x.0 >= debut).collect()
        }
        n => {
            let n = n.parse::<usize>().unwrap_or(30).max(1);
            let debut = serie.len().saturating_sub(n);
            serie[debut..].to_vec()
        }
    }
}
fn historique_couts(p: Option<&Fournisseur>, d: &Donnees) -> Vue {
    if let Some(g) = p.and_then(|p| p.passerelle.as_ref()) {
        return modeles_passerelle(g);
    }
    let mode = if config().cout_jetons && d.usage.is_some() { "jetons" } else { "coûts" };
    let titre = match p {
        Some(p) => format!("Historique des {mode} · {}", p.nom),
        None => format!("Historique des {mode}"),
    };
    let mut ops = vec![texte_op(PAD, 19.0, titre, 13.0, 0.3, c(Base::Label), Align::G)];
    let cfg = config();
    let serie = serie_historique(p, d, &cfg);
    let jetons = cfg.cout_jetons && d.usage.is_some();
    let fmt = |v: f64| if jetons { crate::tableau::compact(v) } else { eur(v) };
    if serie.is_empty() {
        ops.push(texte_op(PAD, 48.0, "Aucune donnée", 11.0, 0.0, c(Base::Secondaire), Align::G));
        return Vue { h: 70.0, ops, zones: vec![] };
    }
    let tint = p.map(teinte).unwrap_or(c(Base::Accent));
    let max = serie.iter().map(|s| s.1).fold(0.0, f64::max);
    let haut = echelle(max);
    let (gx, gy, gw, gh) = (PAD + 40.0, 38.0, LARGEUR - 2.0 * PAD - 40.0, 110.0);
    for k in 0..=3 {
        let y = gy + gh - gh * k as f64 / 3.0;
        ops.push(Op::Ligne { x1: gx, x2: gx + gw, y, coul: ca(Base::Separateur, 0.45) });
        let v = haut * k as f64 / 3.0;
        let t = if jetons { crate::tableau::compact(v) } else if v == 0.0 { "0 €".to_string() } else if v < 10.0 { eur(v).replace(",00", "") } else { format!("{} €", v.round() as i64) };
        ops.push(texte_op(gx - 6.0, y, t, 9.0, 0.0, c(Base::Secondaire), Align::D));
    }
    let n = serie.len();
    let pas = gw / n as f64;
    for (i, (_, v)) in serie.iter().enumerate() {
        let h = (v / haut * gh).clamp(0.0, gh);
        let h = if *v > 0.0 { h.max(1.5) } else { 0.0 };
        if h > 0.0 {
            ops.push(Op::Rect { r: r(gx + i as f64 * pas + pas * 0.15, gy + gh - h, pas * 0.7, h), rayon: 1.5, coul: tint });
        }
    }
    for i in [0, n / 4, n / 2, 3 * n / 4, n - 1] {
        let x = gx + (i as f64 + 0.5) * pas;
        ops.push(texte_op(x, gy + gh + 12.0, jour_court(&serie[i].0), 9.0, 0.0, c(Base::Secondaire), Align::C));
    }
    let total: f64 = serie.iter().map(|s| s.1).sum();
    let (jmax, vmax) = serie.iter().fold((String::new(), 0.0), |a, s| if s.1 > a.1 { (s.0.clone(), s.1) } else { a });
    ops.push(texte_op(PAD, 186.0, format!("Total : {} · Moyenne : {}/j", fmt(total), fmt(total / n as f64)), 11.0, 0.0, c(Base::Label), Align::G));
    if vmax > 0.0 {
        ops.push(texte_op(PAD, 204.0, format!("Pic : {} le {}", fmt(vmax), jour_court(&jmax)), 11.0, 0.0, c(Base::Secondaire), Align::G));
    }
    Vue { h: 222.0, ops, zones: vec![] }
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

fn decaler(o: Op, dy: f64) -> Op {
    match o {
        Op::Texte { x, y, t, taille, poids, coul, align } => Op::Texte { x, y: y + dy, t, taille, poids, coul, align },
        Op::Jauge { r: q, piste, plein, frac, contour, marques } => Op::Jauge { r: R { y: q.y + dy, ..q }, piste, plein, frac, contour, marques },
        Op::Rect { r: q, rayon, coul } => Op::Rect { r: R { y: q.y + dy, ..q }, rayon, coul },
        Op::Icone { r: q, nom, coul } => Op::Icone { r: R { y: q.y + dy, ..q }, nom, coul },
        Op::Ligne { x1, x2, y, coul } => Op::Ligne { x1, x2, y: y + dy, coul },
    }
}

/// Empile des vues de haut en bas en une seule (ordres et zones décalés).
pub fn empiler_vues(vs: Vec<Vue>) -> Vue {
    let mut sortie = Vue::default();
    for v in vs {
        let dy = sortie.h;
        sortie.ops.extend(v.ops.into_iter().map(|o| decaler(o, dy)));
        sortie.zones.extend(v.zones.into_iter().map(|(q, z)| (R { y: q.y + dy, ..q }, z)));
        sortie.h += v.h;
    }
    sortie
}

/// Contenu du premier élément du menu pour l'onglet `sel` (0 = Aperçu) : grille d'onglets, puis
/// l'aperçu et la carte du fournisseur. Rend aussi le fournisseur dont le Coût s'affiche dessous.
pub fn contenu<'a>(vis: &[&'a Fournisseur], d: &Donnees, sel: usize, now: i64, actualisation: bool) -> (Vue, Option<&'a Fournisseur>) {
    let mut v = vec![commutateur(vis, sel)];
    let fiche = if sel == 0 {
        v.push(apercu(d));
        v.push(partage_apercu());
        plus_depensier(vis)
    } else {
        vis.get(sel - 1).copied()
    };
    if let Some(p) = fiche {
        v.push(carte(p, d, now, actualisation));
    }
    (empiler_vues(v), fiche)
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
    Vue { h: 36.0, ops, zones: vec![(r(0.0, 0.0, LARGEUR, 36.0), Zone::Partager)] }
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
          "fenetres":[{"libelle":"Included API","utilise_pct":6.97,"restant_pct":93.03,"remise":"2027-01-01T00:00:00Z","duree_min":44640,"attendu_pct":11.15,"ecart_pct":-4.18,"tient_jusqu_a_remise":true},{"libelle":"Monthly Plan","utilise_pct":0,"remise":"2027-01-01T00:00:00Z","duree_min":44640,"attendu_pct":11.15,"ecart_pct":-11.15,"tient_jusqu_a_remise":true}],"renouvellement":"2027-01-01T00:00:00Z"},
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
        assert!((s.h - (5.0 + 4.0 * 39.0 + 3.0 * 4.0 + 7.0)).abs() < 1e-9, "{}", s.h);
        assert!(s.zones.iter().all(|(z, _)| z.x >= 0.0 && z.x + z.w <= LARGEUR));
        assert_eq!(s.zones[4].0.y, s.zones[0].0.y + 39.0 + 4.0);
        // Un seul fond accent, sur l'onglet choisi (ici l'Aperçu : pas de jauge sous lui).
        assert_eq!(s.ops.iter().filter(|o| matches!(o, Op::Rect { .. })).count(), 1);
        assert!(matches!(&s.ops[0], Op::Rect { r, .. } if r.x < s.zones[1].0.x));
    }

    #[test]
    fn commutateur_comme_codexbar_rangees_et_repartition() {
        // 310 pt : Aperçu + 3 fournisseurs tiennent sur une rangée, 6 segments passent à 2 rangées.
        assert_eq!(nb_rangees(LARGEUR, 1), 1);
        assert_eq!(nb_rangees(LARGEUR, 4), 1);
        assert_eq!(nb_rangees(LARGEUR, 5), 1);
        assert_eq!(nb_rangees(LARGEUR, 6), 2);
        assert!((2..=4).contains(&nb_rangees(LARGEUR, 14)));
        assert_eq!(nb_rangees(LARGEUR, 15), 4);
        assert_eq!(nb_rangees(LARGEUR, 30), 4);
        // Marge extérieure : 16, puis 10, puis 6 quand les boutons deviennent trop étroits.
        assert_eq!(marge_commutateur(LARGEUR, 4), 16.0);
        assert_eq!(marge_commutateur(LARGEUR, 6), 6.0);
        // splitRows : base + 1 sur les premières rangées.
        assert_eq!(repartition_rangees(7, 3), vec![3, 2, 2]);
        assert_eq!(repartition_rangees(16, 4), vec![4, 4, 4, 4]);
        assert_eq!(repartition_rangees(5, 1), vec![5]);
        // La vue suit : 7 onglets = 2 rangées 4 + 3, toutes les cellules dans la largeur.
        let mut d = Donnees::default();
        for i in 0..6 {
            d.fournisseurs.push(Fournisseur { id: format!("f{i}"), nom: format!("F{i}"), ..Default::default() });
        }
        let v = visibles(&d);
        let s = commutateur(&v, 2);
        assert_eq!(s.zones.len(), 7);
        let rangees: std::collections::BTreeSet<i64> = s.zones.iter().map(|(z, _)| z.y as i64).collect();
        assert_eq!(rangees.len(), 2);
        assert!(s.zones.iter().all(|(z, _)| z.x >= 0.0 && z.x + z.w <= LARGEUR));
        // Une seule rangée pour 4 onglets : une seule ordonnée.
        let mut p = Donnees::default();
        for i in 0..3 {
            p.fournisseurs.push(Fournisseur { id: format!("g{i}"), nom: format!("G{i}"), ..Default::default() });
        }
        let vp = visibles(&p);
        let un = commutateur(&vp, 0);
        assert_eq!(un.zones.iter().map(|(z, _)| z.y as i64).collect::<std::collections::BTreeSet<_>>().len(), 1);
    }

    #[test]
    fn onglets_aux_metriques_de_codexbar() {
        // Corps : 9 pt, 8 pt dès 4 rangées ; libellé coupé en queue ; noms de CodexBar.
        assert_eq!((corps_onglet(1), corps_onglet(3), corps_onglet(4)), (9.0, 9.0, 8.0));
        let t = titre_tronque("Claude Platform", 54.0, 8.0);
        assert!(t.ends_with('…') && t.chars().count() < "Claude Platform".chars().count(), "{t}");
        assert_eq!(titre_tronque("Kimi Code", 54.0, 8.0), "Kimi Code");
        let p = |id: &str, nom: &str| Fournisseur { id: id.into(), nom: nom.into(), ..Default::default() };
        assert_eq!(nom_onglet(&p("claudeplatform", "Claude Platform")), "Claude Platform");
        assert_eq!(nom_onglet(&p("moonshot", "Moonshot (Kimi)")), "Moonshot");
        assert_eq!(nom_onglet(&p("kimi", "Kimi Code")), "Kimi Code");
        // 20 onglets (19 fournisseurs) : 4 rangées de 5, boutons de 54 pt, hauteur 39, espacement 4.
        let mut d = Donnees::default();
        for i in 0..19 {
            let mut f = p(&format!("f{i}"), &format!("F{i}"));
            if i == 3 {
                f.fenetres = vec![];
            }
            d.fournisseurs.push(f);
        }
        let v = visibles(&d);
        let noms: Vec<String> = std::iter::once("Aperçu".to_string()).chain(v.iter().map(|x| nom_onglet(x))).collect();
        let g = grille_onglets(&noms);
        assert_eq!(g.tailles, vec![5, 5, 5, 5]);
        assert_eq!((g.hauteur, g.corps, g.marge), (39.0, 8.0, 16.0));
        assert!(g.largeur <= 54.0 && g.largeur % 2.0 == 0.0);
        let s = commutateur(&v, 0);
        // Sans mesure d'usage, aucun souligné (CodexBar n'en pose que là où il y a un quota).
        assert_eq!(s.ops.iter().filter(|o| matches!(o, Op::Jauge { .. })).count(), 0);
        assert!(s.ops.iter().all(|o| !matches!(o, Op::Texte { poids, .. } if *poids != 0.0)), "libellés en graisse regular");
    }

    #[test]
    fn souligne_d_usage_fin_et_court_comme_codexbar() {
        let d = analyser(&exemple());
        let v = visibles(&d);
        let s = commutateur(&v, 0);
        let barres: Vec<(R, Coul, Coul)> = s.ops.iter().filter_map(|o| if let Op::Jauge { r, piste, plein, .. } = o { Some((*r, *piste, *plein)) } else { None }).collect();
        assert!(!barres.is_empty());
        for (rr, piste, _) in &barres {
            assert_eq!(rr.h, 2.0, "2 pt de haut");
            assert!((piste.a - 0.22).abs() < 1e-9 && piste.base == Base::Tertiaire, "piste tertiaire à 22 %");
        }
        let g = grille_onglets(&std::iter::once("Aperçu".to_string()).chain(v.iter().map(|x| nom_onglet(x))).collect::<Vec<_>>());
        assert!(barres.iter().all(|(rr, ..)| (rr.w - (g.largeur - 16.0)).abs() < 1e-9), "à 8 pt des bords du bouton");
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
    fn fenetre_et_mode_du_graphe_de_cout() {
        let jours: Vec<serde_json::Value> = (1..=10).map(|j| serde_json::json!({"jour": format!("2026-12-{j:02}"), "jetons": 100 * j, "par_fournisseur": {"claude": {"eur": j as f64, "jetons": 10 * j, "requetes": 1}, "grok": {"eur": 1.0, "jetons": 5, "requetes": 1}}})).collect();
        let per = serde_json::json!({"debut": "2026-12-01", "fin": "2026-12-10", "eur": 1.0, "total_eur": 1.0, "jetons": 1, "couverture": {"jours": 10, "sur": 10}, "abonnements": {"avec_depense": 1, "total": 1}, "tarification": {"tarifes": 1, "estimes": 0, "non_tarifes": 0, "non_mesures": 0}, "par_fournisseur": [], "par_modele": []});
        let d = analyser(&serde_json::json!({"fournisseurs": [{"id": "claude", "nom": "Claude", "categorie": "tokens", "conso": {}, "fenetres": []}, {"id": "grok", "nom": "Grok", "categorie": "tokens", "conso": {}, "fenetres": []}],
            "periodes": {"mois": {"debut": "2026-12-04"}},
            "usage": {"periodes": {"tout": per}, "jours": jours}}));
        let claude = &d.fournisseurs[0];
        let cfg = |periode: &str, jetons: bool| Config { cout_periode: periode.into(), cout_jetons: jetons, ..Config::default() };
        let eur_s = |c: &Config| serie_historique(Some(claude), &d, c).iter().map(|x| x.1).collect::<Vec<_>>();
        assert_eq!(eur_s(&cfg("1", false)), vec![10.0], "aujourd'hui");
        assert_eq!(eur_s(&cfg("7", false)).len(), 7);
        assert_eq!(eur_s(&cfg("90", false)).len(), 10, "90 jours : tout ce qui existe");
        assert_eq!(eur_s(&cfg("tout", false)).len(), 10);
        assert_eq!(d.debut_mois.as_deref(), Some("2026-12-04"));
        assert_eq!(eur_s(&cfg("mois", false)).len(), 7, "depuis le 4 décembre");
        assert_eq!(eur_s(&cfg("7", true)), vec![40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0], "mode jetons : jetons du fournisseur");
        assert_eq!(serie_historique(None, &d, &cfg("1", true)), vec![("2026-12-10".to_string(), 105.0)], "Aperçu : somme des fournisseurs (100 + 5)");
        poser_config(cfg("1", true));
        let t = |v: &Vue| v.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.clone()) } else { None }).collect::<Vec<_>>();
        assert!(t(&historique(Some(claude), &d)).iter().any(|x| x.starts_with("Historique des jetons")));
        poser_config(cfg("1", false));
        assert!(t(&historique(Some(claude), &d)).iter().any(|x| x.starts_with("Historique des coûts")));
        poser_config(Config::default());
    }
    #[test]
    fn periodes_de_comparaison_selon_le_reglage_et_la_fenetre() {
        let jours: Vec<serde_json::Value> = (1..=10).map(|j| serde_json::json!({"jour": format!("2026-12-{j:02}"), "jetons": 100 * j, "par_fournisseur": {"claude": {"eur": j as f64, "jetons": 10 * j, "requetes": 1}}})).collect();
        let per = serde_json::json!({"debut": "2026-12-01", "fin": "2026-12-10", "eur": 1.0, "total_eur": 1.0, "jetons": 1, "couverture": {"jours": 10, "sur": 10}, "abonnements": {"avec_depense": 1, "total": 1}, "tarification": {"tarifes": 1, "estimes": 0, "non_tarifes": 0, "non_mesures": 0}, "par_fournisseur": [], "par_modele": []});
        let d = analyser(&serde_json::json!({"fournisseurs": [{"id": "claude", "nom": "Claude", "categorie": "tokens", "conso": {}, "fenetres": []}],
            "usage": {"periodes": {"tout": per}, "jours": jours}}));
        let p = &d.fournisseurs[0];
        let cfg = |periode: &str, on: bool| Config { cout_periode: periode.into(), cout_comparaison: on, ..Config::default() };
        let t = |v: &Vue| v.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.clone()) } else { None }).collect::<Vec<_>>();
        // Fenêtre de 10 jours : seul « 7 jours » tient strictement dedans (4 + … + 10 = 49).
        let l = lignes_comparaison(p, &d, &cfg("tout", true));
        assert_eq!(l.len(), 1);
        assert!(l[0].starts_with("7 derniers jours : 49,00") && l[0].contains("490 jetons"), "{l:?}");
        // Fenêtre de 7 jours : rien ne tient strictement dedans.
        assert!(lignes_comparaison(p, &d, &cfg("7", true)).is_empty());
        // Le réglage commande l'affichage dans la carte Coût.
        poser_config(cfg("tout", false));
        assert!(!t(&cout_avec(p, Some(&d))).iter().any(|x| x.starts_with("7 derniers jours")));
        let h_sans = cout_avec(p, Some(&d)).h;
        poser_config(cfg("tout", true));
        let avec = cout_avec(p, Some(&d));
        assert!(t(&avec).iter().any(|x| x.starts_with("7 derniers jours")));
        assert!((avec.h - h_sans - 19.5).abs() < 1e-9, "une ligne de plus");
        poser_config(Config::default());
    }
    #[test]
    fn sous_menu_ajoute_les_graphes_de_usage() {
        let sans = analyser(&serde_json::json!({"fournisseurs": [{"id": "claude", "nom": "Claude", "categorie": "tokens", "conso": {}, "fenetres": []}]}));
        let avec = analyser(&serde_json::json!({"fournisseurs": [{"id": "claude", "nom": "Claude", "categorie": "tokens", "conso": {}, "fenetres": []}],
            "usage": {"periodes": {}, "fenetres_historique": {"claude": {"jours": [{"jour": "2026-12-04", "fenetres": [{"libelle": "Weekly", "utilise_pct": 81.0}]}], "points": [{"libelle": "Weekly", "t": 1000, "utilise_pct": 81.0}]}}}}));
        let (p0, p1) = (&sans.fournisseurs[0], &avec.fournisseurs[0]);
        let (h0, h1) = (historique(Some(p0), &sans), historique(Some(p1), &avec));
        assert!(h1.h > h0.h + 100.0, "plan + burndown empilés sous l'historique des coûts : {} → {}", h0.h, h1.h);
        let t = |v: &Vue| v.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.clone()) } else { None }).collect::<Vec<_>>();
        assert!(t(&h1).iter().any(|x| x.starts_with("Utilisation du plan")) && t(&h1).iter().any(|x| x.starts_with("Quota restant")));
        assert!(!t(&h0).iter().any(|x| x.starts_with("Quota restant")), "sans usage : rien d'ajouté");
        assert!(historique(None, &avec).h < 300.0, "l'Aperçu (tous) n'empile pas de graphe de fournisseur");
    }
    #[test]
    fn historique_sous_menu() {
        let mut v = exemple();
        v["depenses"] = json!({"30j": {"total_eur": 7.0, "abonnements": {"total": 3, "avec_depense": 2}, "couverture": {"jours": 3, "sur": 30},
            "par_jour": [{"jour":"2026-12-01","total_eur":1.0,"par_fournisseur":{"ovh":1.0}},{"jour":"2026-12-02","total_eur":6.0,"par_fournisseur":{"ovh":4.0,"mistral":2.0}},{"jour":"2026-12-03","total_eur":0.0,"par_fournisseur":{}}]}});
        let d = analyser(&v);
        let ovh = &d.fournisseurs[1];
        let h = historique(Some(ovh), &d);
        let barres = h.ops.iter().filter(|o| matches!(o, Op::Rect { .. })).count();
        assert_eq!(barres, 2, "un jour à 0 € n'a pas de barre");
        let textes: Vec<String> = h.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.clone()) } else { None }).collect();
        assert!(textes.iter().any(|t| t.starts_with("Total : 5,00\u{a0}€")), "{textes:?}");
        assert!(textes.iter().any(|t| t == "Pic : 4,00\u{a0}€ le 2 déc."), "{textes:?}");
        assert!(textes.iter().any(|t| t == "1 déc."));
        assert!(historique(None, &d).ops.iter().any(|o| matches!(o, Op::Texte { t, .. } if t.starts_with("Total : 7,00"))));
        assert!(historique(None, &analyser(&exemple())).h < 100.0);
        assert_eq!(jour_court("2026-11-05"), "5 nov.");
        assert_eq!(echelle(0.0), 1.0);
        assert_eq!(echelle(4.0), 5.0);
        assert_eq!(echelle(23.0), 25.0);
        assert_eq!(echelle(26.0), 50.0);
    }

    #[test]
    fn solde_passerelle_et_exclusion() {
        let mut v = exemple();
        v["fournisseurs"][0]["solde"] = json!({"texte": "Balance: $5.46", "montant": 5.46, "devise": "USD"});
        v["fournisseurs"][0]["plan"] = json!("Balance: $5.46");
        v["fournisseurs"][1]["solde"] = json!({"texte": "$1.00 (Paid: $1.00 / Granted: $0.00)"});
        v["fournisseurs"][1]["passerelle"] = json!({"inclus_dans_fournisseurs": true,
            "trafic": {"30j": {"eur": 249.57, "requetes": 857132, "echecs": 29821, "jetons": 3154020797.0}, "aujourdhui": {"eur": 11.07, "requetes": 254406, "echecs": 483, "jetons": 5.0}},
            "modeles": [{"modele": "petit", "eur": 1.0, "requetes": 2, "echecs": 0}, {"modele": "gros", "eur": 108.95, "requetes": 81962, "echecs": 19282}]});
        v["fournisseurs"][1]["lignes"] = json!([{"libelle": "Personal spend", "valeur": "$0.0019"}]);
        let d = analyser(&v);
        let t = |vue: &Vue| -> Vec<String> { vue.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.clone()) } else { None }).collect() };
        // Solde identique au plan : affiché une seule fois (côté plan).
        let a = t(&carte(&d.fournisseurs[0], &d, 0, false));
        assert_eq!(a.iter().filter(|x| x.contains("Balance: $5.46")).count(), 1);
        let b = t(&carte(&d.fournisseurs[1], &d, 0, false));
        assert!(b.iter().any(|x| x.starts_with("$1.00 (Paid")), "{b:?}");
        assert!(b.contains(&"Personal spend".to_string()));
        assert!(b.iter().any(|x| x.starts_with("Aujourd'hui : 11,07") && x.contains("254\u{a0}406 requêtes")), "{b:?}");
        assert!(b.iter().any(|x| x.starts_with("29\u{a0}821 échecs")), "{b:?}");
        assert!(b.iter().any(|x| x.contains("hors total général")));
        // Sous-menu : modèles triés par dépense.
        let m = t(&historique(Some(&d.fournisseurs[1]), &d));
        assert_eq!(m[1], "gros");
        // Exclue du plus dépensier.
        let vis = visibles(&d);
        assert_ne!(plus_depensier(&vis).map(|p| p.id.as_str()), Some(d.fournisseurs[1].id.as_str()));
        assert_eq!(entier(1234567.0), "1\u{a0}234\u{a0}567");
    }

    #[test]
    fn contenu_en_une_vue() {
        let d = analyser(&exemple());
        let vis = visibles(&d);
        let (a, f0) = contenu(&vis, &d, 0, 0, false);
        let (b, f1) = contenu(&vis, &d, 1, 0, false);
        assert!(f0.is_some() && f1.is_some());
        assert!(a.h > b.h - 200.0 && a.h > 100.0);
        // Zones décalées : le partage est sous l'aperçu, les onglets restent en haut.
        let partage = a.zones.iter().find(|z| z.1 == Zone::Partager).unwrap();
        assert!(partage.0.y > commutateur(&vis, 0).h);
        assert!(a.zones.iter().filter(|z| matches!(z.1, Zone::Fournisseur(_) | Zone::Apercu)).count() == vis.len() + 1);
        // La hauteur totale est la somme des parties.
        let somme = commutateur(&vis, 1).h + carte(vis[0], &d, 0, false).h;
        assert!((b.h - somme).abs() < 0.01);
    }

    #[test]
    fn plaque_survol_egale_plaque_selection() {
        let d = analyser(&exemple());
        let vis = visibles(&d);
        for sel in 0..=vis.len() {
            let v = commutateur(&vis, sel);
            let bleue = v.ops.iter().find_map(|o| match o { Op::Rect { r, coul, .. } if coul.base == Base::Accent => Some(*r), _ => None }).unwrap();
            let (cellule, _) = v.zones[sel];
            // Le survol dessine rect_plaque(cellule) : identique à la plaque de sélection.
            assert_eq!(rect_plaque(cellule), bleue, "cellule {sel}");
        }
        let c0 = r(8.0, 5.0, 54.0, 39.0);
        assert_eq!(rect_plaque(c0), c0, "la plaque est le bouton lui-même");
    }

    #[test]
    fn dates() {
        assert_eq!(date_fr(1798761600), "1 janv. 2027");
        assert_eq!(date_fr(0), "1 janv. 1970");
        assert_eq!(date_fr(epoch_iso("2026-12-04T09:42:44Z").unwrap()), "4 déc. 2026");
    }

    #[test]
    fn schema_enrichi() {
        let mut v = exemple();
        v["fournisseurs"][1]["couleur"] = json!("#3A6FE0");
        v["fournisseurs"][1]["credits_remise"] = json!({"disponibles": 3, "delais": ["2026-12-10T00:00:00Z"]});
        v["fournisseurs"][1]["jours_couverts"] = json!(28);
        v["categories"] = json!([{"id":"cloud","nom_fr":"Cloud","fournisseurs":["ovh"]},{"id":"t","nom_fr":"T","fournisseurs":["mistral"]}]);
        v["depenses"] = json!({"30j": {"total_eur": 0.6, "jetons": 462000.0, "abonnements": {"total": 15, "avec_depense": 3},
            "couverture": {"jours": 5, "sur": 30}, "tarifes": 4, "non_tarifes": 0, "non_mesures": 0, "estimes": 0,
            "par_jour": [{"jour": "2026-12-03", "total_eur": 1.5, "par_fournisseur": {"ovh": 1.0}}], "par_modele": [{"modele": "m", "eur": 2.0, "jetons": 10.0}]}});
        let d = analyser(&v);
        assert_eq!(d.fournisseurs[1].couleur, hex_coul("#3A6FE0"));
        assert_eq!(d.fournisseurs[1].credits.as_ref().unwrap().0, 3);
        assert_eq!(d.fournisseurs[1].jours_couverts, Some(28));
        // Ordre des séparations : ovh avant mistral, puis le reste.
        assert_eq!(visibles(&d).iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["ovh", "mistral", "xai"]);
        let t = texte_synthese(&synthese(&d));
        assert_eq!(t[1], "~0,60\u{a0}€");
        assert_eq!(t[2], "3 sur 15 abonnements ont des dépenses · ~462K jetons");
        assert_eq!(t[3], "Couverture : 5 / 30 · Mesuré et au tarif catalogue");
        assert_eq!(t[4], "Tarifés 4 · Non tarifés 0 · Non mesurés 0 · Estimés 0");
        let v = carte(&d.fournisseurs[1], &d, epoch_iso("2026-12-04T00:00:00Z").unwrap(), false);
        let textes: Vec<String> = v.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.clone()) } else { None }).collect();
        assert!(textes.iter().any(|t| t == "Crédits de remise de limite") && textes.iter().any(|t| t == "3 disponibles"), "{textes:?}");
        assert!(textes.iter().any(|t| t == "6 j"));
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
        assert!(textes.contains(&"4\u{a0}% en réserve · Tient jusqu'à la remise"), "{textes:?}");
        assert!(textes.iter().any(|t| t.starts_with("Forfait renouvelé le 1 janv. 2027")));
        // 1re fenêtre : titre à +30 sous la ligne de mise à jour (36,5), barre à +13 du titre.
        let ys: Vec<f64> = v.ops.iter().filter_map(|o| if let Op::Texte { y, t, .. } = o { t.starts_with("API incluse").then_some(*y) } else { None }).collect();
        assert!((ys[0] - 66.5).abs() < 1e-9, "{ys:?}");
        // Le forfait mensuel porte un marqueur de rythme ; l'actualisation remplace « Mis à jour ».
        assert!(v.ops.iter().any(|o| matches!(o, Op::Jauge { marques, .. } if marques.len() == 1)));
        let a = carte(&d.fournisseurs[0], &d, now, true);
        assert!(a.ops.iter().any(|o| matches!(o, Op::Texte { t, .. } if t == "Actualisation…")));
        assert!(v.h > 100.0);
        let k = cout(&d.fournisseurs[0]);
        assert!(k.ops.iter().any(|o| matches!(o, Op::Texte { t, .. } if t.starts_with("30 derniers jours : 18,37"))));
        assert_eq!(k.zones.len(), 1);
    }

    #[test]
    fn carte_budget_et_facture() {
        let d = analyser(&exemple());
        let v = carte(&d.fournisseurs[1], &d, 0, false);
        let textes: Vec<String> = v.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.clone()) } else { None }).collect();
        assert!(textes.iter().any(|t| t == "AI Endpoints · mois"));
        assert!(textes.iter().any(|t| t == "27,86\u{a0}€ / 60,00\u{a0}€"));
        assert!(textes.iter().any(|t| t == "46\u{a0}% utilisé"));
        assert!(cout(&d.fournisseurs[1]).ops.iter().any(|o| matches!(o, Op::Texte { t, .. } if t.starts_with("Facturé sur 30 jours : 178,48"))));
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

#[cfg(test)]
mod tests_reglages {
    use super::*;
    use serde_json::json;

    fn donnees() -> Donnees {
        let mut v = json!({"maj":"2026-12-04T09:42:44Z","vue_fraiche":true,"alertes":[],"taux":{"date":"2026-12-03","usd_par_eur":1.1},"fournisseurs":[
          {"id":"claude","nom":"Claude","categorie":"abonnement","compte":"jean@exemple.fr","conso":{"aujourdhui":2.0,"30j":30.0},"erreur":null,"etat":null,"facture":null,
           "fenetres":[{"libelle":"Session","utilise_pct":24.0,"remise":"2026-12-04T14:30:00Z","duree_min":300,"attendu_pct":20.0,"ecart_pct":4.0,"tient_jusqu_a_remise":true}],
           "credits_remise":{"disponibles":2,"delais":["2026-12-10T00:00:00Z"]}},
          {"id":"grok","nom":"Grok","categorie":"tokens","conso":{"aujourdhui":1.0,"30j":10.0},"fenetres":[],"etat":null,"facture":null,"erreur":null},
          {"id":"mistral","nom":"Mistral","categorie":"tokens","conso":{"aujourdhui":0.0,"30j":0.0},"fenetres":[],"etat":null,"facture":null,"erreur":null}]});
        v["depenses"] = json!({"30j": {"total_eur": 7.0, "abonnements": {"total": 3, "avec_depense": 2}, "couverture": {"jours": 3, "sur": 30},
          "par_jour": [{"jour":"2026-12-01","total_eur":3.0,"par_fournisseur":{"claude":2.0,"grok":1.0}},{"jour":"2026-12-02","total_eur":4.0,"par_fournisseur":{"claude":1.0,"grok":3.0}}]}});
        analyser(&v)
    }
    fn textes(v: &Vue) -> Vec<String> {
        v.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.clone()) } else { None }).collect()
    }
    const NOW: i64 = 1_796_378_160; // 2026-12-04 09:56 UTC

    #[test]
    fn taux_lu_et_dollars() {
        let d = donnees();
        assert_eq!(d.usd_par_eur, 1.1);
        assert_eq!(usd(1234.5), "1\u{202f}234,50\u{a0}$");
        assert_eq!(usd(-0.001), "0,00\u{a0}$");
        assert_eq!(analyser(&json!({"fournisseurs": []})).usd_par_eur, 0.0, "sans taux : 0 (l'appelant retombe sur 1)");
    }
    #[test]
    fn remplissage_utilise_ou_restant() {
        let d = donnees();
        let p = &d.fournisseurs[0];
        let restant = carte_avec(p, &d, NOW, false, &Config::default());
        let utilise = carte_avec(p, &d, NOW, false, &Config { rempl_utilise: true, ..Config::default() });
        assert!(textes(&restant).iter().any(|t| t.contains("76") && t.ends_with("restant")), "{:?}", textes(&restant));
        assert!(textes(&utilise).iter().any(|t| t.contains("24") && t.ends_with("utilisé")), "{:?}", textes(&utilise));
        let frac = |v: &Vue| v.ops.iter().find_map(|o| if let Op::Jauge { frac, .. } = o { Some(*frac) } else { None }).unwrap();
        assert!((frac(&restant) - 0.76).abs() < 1e-9 && (frac(&utilise) - 0.24).abs() < 1e-9);
        let marque = |v: &Vue| v.ops.iter().find_map(|o| if let Op::Jauge { marques, .. } = o { marques.first().copied() } else { None }).unwrap();
        assert!((marque(&restant) - 0.80).abs() < 1e-9 && (marque(&utilise) - 0.20).abs() < 1e-9, "le repère de rythme suit le sens de la barre");
    }
    /// Preuve d'effet : chaque réglage du catalogue qui pilote les cartes change `Config`, et
    /// (sauf `survol_cartes`, lu par le survol AppKit) change ce que dessinent aperçu et cartes.
    #[test]
    fn chaque_reglage_de_carte_change_ce_que_l_on_voit() {
        use crate::reglages::{Valeurs, DEFS};
        use std::collections::HashMap;
        let d = donnees();
        let signature = |cfg: &Config| -> String {
            let mut s = format!("{:?}", apercu_avec(&d, cfg));
            for p in &d.fournisseurs {
                s += &format!("{:?}", carte_avec(p, &d, NOW, false, cfg));
                s += &format!("{:?}", lignes_fournisseur(p, NOW));
            }
            s
        };
        let cas: [(&str, &str); 14] = [
            ("devise", "usd"), ("remplissage", "utilise"), ("marqueurs_alerte", "0"), ("afficher_rythme", "0"), ("heures_remise", "heure"), ("masquer_infos", "1"), ("afficher_credits", "0"),
            ("vue_apercu", "compacte"), ("cout_suivi", "0"), ("cout_style", "ligne"), ("cout_jours", "7"), ("survol_cartes", "0"), ("seuil_session_avert", "30"), ("seuil_session_actif", "0"),
        ];
        let base_v = Valeurs::charge(&HashMap::<String, String>::new());
        let base = config_depuis(&base_v, 1.1, 0);
        let sig_base = signature(&base);
        for (cle, val) in cas {
            assert!(DEFS.iter().any(|x| x.cle == cle), "{cle} n'est pas au catalogue");
            let mut m = HashMap::new();
            m.insert(cle.to_string(), val.to_string());
            let cfg = config_depuis(&Valeurs::charge(&m), 1.1, 0);
            assert_ne!(cfg, base, "{cle}={val} n'atteint pas Config");
            if cle == "devise" {
                // `eur()` lit la config posée (globale) : l'effet se mesure sur l'export, qui prend la config en argument.
                assert_ne!(export_json(&d, &[], &cfg), export_json(&d, &[], &base), "devise ne change pas les montants");
            } else if !["survol_cartes", "cout_suivi", "cout_style", "cout_jours"].contains(&cle) {
                // survol : AppKit ; cout_suivi / cout_style : assemblage du menu dans mac.rs ; cout_jours : testé via config globale.
                assert!(signature(&cfg) != sig_base, "{cle}={val} ne change rien à l'écran");
            }
        }
    }
    #[test]
    fn reperes_de_jours_ouvres_sur_la_jauge_hebdo() {
        let mut d = donnees();
        let w = d.fournisseurs[0].fenetres[0].clone();
        d.fournisseurs[0].fenetres.push(Fenetre { libelle: "Weekly".into(), utilise: 40.0, ..w });
        let p = &d.fournisseurs[0];
        let reperes = |c: &Config| carte_avec(p, &d, NOW, false, c).ops.iter().filter(|o| matches!(o, Op::Rect { r, rayon, .. } if r.w == 1.0 && *rayon == 0.0)).count();
        let cfg = |paires: &[(&str, &str)]| {
            let m: std::collections::HashMap<String, String> = paires.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            config_depuis(&crate::reglages::Valeurs::charge(&m), 1.1, 0)
        };
        assert_eq!(reperes(&cfg(&[])), 0, "automatique : pas de repères");
        assert_eq!(reperes(&cfg(&[("jours_ouvres", "5")])), 4, "5 jours ouvrés = 4 repères entre les jours");
        assert_eq!(reperes(&cfg(&[("jours_ouvres", "7")])), 6);
        assert_eq!(reperes(&cfg(&[("jours_ouvres", "5"), ("ticks_jours", "hidden")])), 0, "repères masqués");
        let fort = carte_avec(p, &d, NOW, false, &cfg(&[("jours_ouvres", "4"), ("ticks_jours", "high")]));
        let faible = carte_avec(p, &d, NOW, false, &cfg(&[("jours_ouvres", "4"), ("ticks_jours", "subtle")]));
        assert_ne!(fort, faible, "contrasté ≠ discret");
        // Seule la jauge hebdomadaire porte les repères : la session n'en a pas.
        let seule = Fournisseur { fenetres: vec![d.fournisseurs[0].fenetres[0].clone()], ..p.clone() };
        assert_eq!(carte_avec(&seule, &d, NOW, false, &cfg(&[("jours_ouvres", "5")])).ops.iter().filter(|o| matches!(o, Op::Rect { r, .. } if r.w == 1.0)).count(), 0);
    }
    #[test]
    fn lien_changelog_des_fournisseurs_a_cli() {
        let d = donnees();
        let p = &d.fournisseurs[0];
        assert_eq!(p.id, "claude");
        let sans = carte_avec(p, &d, NOW, false, &Config::default());
        let avec = carte_avec(p, &d, NOW, false, &Config { changelog: true, ..Config::default() });
        assert!(sans.zones.is_empty() && avec.zones.iter().any(|z| z.1 == Zone::Changelog));
        assert!(avec.h > sans.h && textes(&avec).iter().any(|t| t == "Notes de version"));
        let mistral = &d.fournisseurs[2];
        assert!(carte_avec(mistral, &d, NOW, false, &Config { changelog: true, ..Config::default() }).zones.is_empty(), "pas de CLI : pas de lien");
        assert!(URL_CHANGELOG.contains("Fguarien/CodexBar") && !URL_CHANGELOG.contains("steipete"));
        let m: std::collections::HashMap<String, String> = [("liens_changelog".to_string(), "1".to_string())].into();
        assert!(config_depuis(&crate::reglages::Valeurs::charge(&m), 1.0, 0).changelog);
    }
    #[test]
    fn metrique_de_barre_par_fournisseur() {
        use crate::reglages::{metrique_index, poser_metrique, texte_jeton, ContexteBande};
        let mut d = donnees();
        let w = d.fournisseurs[0].fenetres[0].clone();
        d.fournisseurs[0].fenetres.push(Fenetre { libelle: "Weekly".into(), utilise: 70.0, ..w });
        let p = &d.fournisseurs[0];
        let fens: Vec<String> = p.fenetres.iter().map(|w| w.libelle.clone()).collect();
        let mut l = vec![];
        assert_eq!(metrique_index(&l, &p.id, &fens), None, "automatique par défaut");
        let auto = voies_avec(p, None);
        poser_metrique(&mut l, &p.id, Some("Weekly"));
        assert_eq!(l, vec!["claude|Weekly".to_string()]);
        let idx = metrique_index(&l, &p.id, &fens);
        assert_eq!(idx, Some(1));
        assert_ne!(voies_avec(p, idx).0, auto.0, "la voie 1 de l'icône suit la fenêtre choisie");
        assert_eq!(voies_avec(p, idx).0, Some(30.0));
        let cx = ContexteBande { utilise: true, rythme_signe_deficit: true, now: 0, cout_fenetre: 0.0, metrique: None, libelles: false, serre: false, fr: false, conditionnels: vec![] };
        let a = texte_jeton("auto_pct", p, &cx).unwrap();
        let b = texte_jeton("auto_pct", p, &ContexteBande { metrique: idx, ..cx }).unwrap();
        assert_eq!((a.as_str(), b.as_str()), ("24%", "70%"), "le pourcentage de la barre suit la fenêtre choisie");
        let cfg = Config { metriques: l.clone(), ..Config::default() };
        assert_eq!(provs_reglages(Some(&d), &cfg, NOW).iter().find(|x| x.id == p.id).unwrap().metrique, 2, "1 + indice de la fenêtre");
        assert_eq!(provs_reglages(Some(&d), &Config::default(), NOW).iter().find(|x| x.id == p.id).unwrap().metrique, 0);
        // Retour à l'automatique ; une fenêtre disparue retombe sur l'automatique.
        assert_eq!(metrique_index(&l, &p.id, &["Session".to_string()]), None);
        poser_metrique(&mut l, &p.id, None);
        assert!(l.is_empty());
        let mut m = std::collections::HashMap::new();
        m.insert("metrique_fenetre".to_string(), "claude|Weekly".to_string());
        assert_eq!(config_depuis(&crate::reglages::Valeurs::charge(&m), 1.0, 0).metriques, vec!["claude|Weekly".to_string()]);
    }
    #[test]
    fn ligne_masquee_absente_du_menu() {
        let d = donnees();
        let p = &d.fournisseurs[0];
        let nb = |v: &Vue| v.ops.iter().filter(|o| matches!(o, Op::Jauge { .. })).count();
        let tout = carte_avec(p, &d, NOW, false, &Config::default());
        let cle = format!("{}|{}", p.id, p.fenetres[0].libelle);
        let cfg = Config { fenetres_masquees: vec![cle], ..Config::default() };
        let moins = carte_avec(p, &d, NOW, false, &cfg);
        assert_eq!(nb(&moins) + 1, nb(&tout), "une jauge de moins");
        let ps = provs_reglages(Some(&d), &cfg, NOW);
        assert_eq!(ps.iter().find(|x| x.id == p.id).unwrap().masquees, vec![p.fenetres[0].libelle.clone()]);
        let mut l = cfg.fenetres_masquees.clone();
        l.push("autre|Session".into());
        crate::reglages::raz_fenetres_masquees(&mut l, &p.id);
        assert_eq!(l, vec!["autre|Session".to_string()], "Rétablir : seulement ce fournisseur");
    }
    #[test]
    fn rythme_marqueurs_et_horloge() {
        let d = donnees();
        let p = &d.fournisseurs[0];
        let base = carte_avec(p, &d, NOW, false, &Config::default());
        assert!(textes(&base).iter().any(|t| t.contains("de déficit")));
        let sans = carte_avec(p, &d, NOW, false, &Config { rythme: false, ..Config::default() });
        assert!(!textes(&sans).iter().any(|t| t.contains("de déficit")), "texte de rythme masqué");
        let marques = |v: &Vue| v.ops.iter().find_map(|o| if let Op::Jauge { marques, .. } = o { Some(marques.clone()) } else { None }).unwrap();
        assert_eq!(marques(&sans), Vec::<f64>::new(), "repère de rythme masqué");
        let avec = carte_avec(p, &d, NOW, false, &Config { rythme: false, marqueurs: true, glob: (Some((50.0, 20.0)), None), ..Config::default() });
        assert_eq!(marques(&avec), vec![0.5, 0.2], "marqueurs de seuil (part restante)");
        assert!(textes(&base).iter().any(|t| t.starts_with("Remise") && t.contains(" dans ")), "{:?}", textes(&base));
        let h = carte_avec(p, &d, NOW, false, &Config { horloge: true, decalage: 3600, ..Config::default() });
        assert!(textes(&h).iter().any(|t| t == "Remise à zéro à 15:30"), "{:?}", textes(&h));
    }
    #[test]
    fn identite_credits_et_survol() {
        let d = donnees();
        let p = &d.fournisseurs[0];
        let clair = carte_avec(p, &d, NOW, false, &Config::default());
        assert!(textes(&clair).iter().any(|t| t == "jean@exemple.fr"));
        assert!(textes(&clair).iter().any(|t| t.contains("Crédits")));
        let masque = carte_avec(p, &d, NOW, false, &Config { masquer_infos: true, credits: false, ..Config::default() });
        assert!(textes(&masque).iter().any(|t| t == "j•••@e•••.fr") && !textes(&masque).iter().any(|t| t == "jean@exemple.fr"));
        assert!(!textes(&masque).iter().any(|t| t.contains("Crédits")), "crédits masqués");
    }
    #[test]
    fn apercu_compact() {
        let d = donnees();
        let large = apercu_avec(&d, &Config::default());
        let compact = apercu_avec(&d, &Config { compacte: true, ..Config::default() });
        assert!(compact.h < large.h && compact.ops.len() < large.ops.len());
    }
    #[test]
    fn masque_et_ordre_locaux_des_onglets() {
        let d = donnees();
        let ids = |c: &Config| visibles_avec(&d, c).iter().map(|p| p.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&Config::default()), vec!["claude", "grok", "mistral"]);
        assert_eq!(ids(&Config { masques: vec!["grok".into()], ..Config::default() }), vec!["claude", "mistral"]);
        assert_eq!(ids(&Config { ordre: vec!["mistral".into(), "claude".into()], ..Config::default() }), vec!["mistral", "claude", "grok"]);
        assert_eq!(tous(&d).len(), 3, "les Réglages voient tous les fournisseurs, masqués compris");
    }
    #[test]
    fn jours_depenses_et_export() {
        let d = donnees();
        assert_eq!(jours_depenses(&d, &[]), vec![3.0, 4.0]);
        assert_eq!(jours_depenses(&d, &["grok".to_string()]), vec![2.0, 1.0]);
        let j: Value = serde_json::from_str(&export_json(&d, &["grok".to_string()], &Config::default())).unwrap();
        assert_eq!(j["devise"], "EUR");
        assert_eq!(j["total"], 3.0);
        assert_eq!(j["jours"][0]["par_fournisseur"]["claude"], 2.0);
        assert!(j["jours"][0]["par_fournisseur"].get("grok").is_none());
        let u: Value = serde_json::from_str(&export_json(&d, &[], &Config { usd: true, taux: 1.1, ..Config::default() })).unwrap();
        assert_eq!(u["devise"], "USD");
        assert_eq!(u["total"], 7.7);
    }
    #[test]
    fn historique_borne_par_la_fenetre() {
        let d = donnees();
        let nb = |v: &Vue| v.ops.iter().filter(|o| matches!(o, Op::Rect { .. })).count();
        poser_config(Config { cout_periode: "1".into(), ..Config::default() });
        let court = historique(None, &d);
        poser_config(Config::default());
        let long = historique(None, &d);
        assert!(nb(&court) < nb(&long) || court.ops.len() < long.ops.len(), "7/14/30 jours bornent la série");
    }
    #[test]
    fn provs_des_reglages_et_catalogue() {
        let d = donnees();
        let cfg = Config { masques: vec!["grok".into()], ..Config::default() };
        let v = provs_reglages(Some(&d), &cfg, NOW);
        assert_eq!(v.len(), 3 + CATALOGUE.len() - 3, "API puis le reste du catalogue, sans doublon");
        let grok = v.iter().find(|p| p.id == "grok").unwrap();
        assert!(grok.present && grok.masque && !grok.actif());
        let gem = v.iter().find(|p| p.id == "gemini").unwrap();
        assert!(!gem.present && !gem.actif());
        let claude = v.iter().find(|p| p.id == "claude").unwrap();
        assert!(claude.actif() && claude.lignes.iter().any(|(l, v)| l == "Session" && v.starts_with("24")));
        assert!(!provs_reglages(None, &cfg, NOW).iter().any(|p| p.present));
    }
    #[test]
    fn icone_teinte_et_contraste() {
        let base = icone_barre(Some(50.0), Some(50.0), true);
        let intacte = icone_teinte(base.clone(), None, false, None);
        assert_eq!(intacte, base);
        let t = c(Base::Rgb(0.8, 0.4, 0.2));
        let col = icone_teinte(base.clone(), Some(t), false, None);
        assert!(col.ops.iter().all(|o| matches!(o, Op::Jauge { plein, .. } if plein.base == t.base)));
        let fort = icone_teinte(base.clone(), None, true, None);
        let (Op::Jauge { piste: p1, .. }, Op::Jauge { piste: p2, .. }) = (&base.ops[0], &fort.ops[0]) else { panic!() };
        assert!(p2.a > p1.a);
        // Barre sombre : piste et contour en blanc (lisibles), remplissage à la teinte ; barre claire : noir.
        for (sombre, encre) in [(true, Base::Blanc), (false, Base::Noir)] {
            let v = icone_teinte(base.clone(), Some(t), false, Some(sombre));
            for o in &v.ops {
                let Op::Jauge { piste, plein, contour, .. } = o else { panic!() };
                assert_eq!(piste.base, encre);
                assert_eq!(contour.as_ref().unwrap().base, encre);
                assert_eq!(plein.base, t.base, "le remplissage garde la teinte");
            }
        }
    }
    #[test]
    fn couleur_locale_prime_sur_l_api_et_marqueurs_par_fenetre() {
        let mut d = donnees();
        d.fournisseurs[0].couleur = hex_coul("#3A6FE0");
        let p = &d.fournisseurs[0];
        assert_eq!(teinte_avec(p, &Config::default()), hex_coul("#3A6FE0").unwrap(), "défaut : couleur de l'API");
        let cfg = Config { accents: vec![("claude".into(), "#AB87EA".into())], ..Config::default() };
        assert_eq!(teinte_avec(p, &cfg), hex_coul("#AB87EA").unwrap());
        assert_eq!(hex_de(teinte_avec(p, &cfg)), "#AB87EA");
        let pr = provs_reglages(Some(&d), &cfg, NOW);
        let cl = pr.iter().find(|x| x.id == "claude").unwrap();
        assert!(cl.accent_perso && cl.accent == "#AB87EA");
        assert!(!pr.iter().find(|x| x.id == "grok").unwrap().accent_perso);
        // Marqueurs : seuils propres à la fenêtre, sinon globaux, rien si éteint.
        let marques = |c: &Config| carte_avec(p, &d, NOW, false, c).ops.iter().find_map(|o| if let Op::Jauge { marques, .. } = o { Some(marques.clone()) } else { None }).unwrap();
        let base = Config { rythme: false, marqueurs: true, glob: (Some((50.0, 20.0)), None), ..Config::default() };
        assert_eq!(marques(&base), vec![0.5, 0.2]);
        let perso = Config { surcharges: vec![crate::reglages::Surcharge { id: "claude".into(), fenetre: "Session".into(), mode: crate::reglages::Alerte::Perso(70.0, 30.0) }], ..base.clone() };
        assert_eq!(marques(&perso), vec![0.7, 0.3]);
        let off = Config { surcharges: vec![crate::reglages::Surcharge { id: "claude".into(), fenetre: "Session".into(), mode: crate::reglages::Alerte::Off }], ..base.clone() };
        assert!(marques(&off).is_empty());
    }
    #[test]
    fn heure_locale_suit_le_decalage() {
        poser_config(Config { decalage: 3600, ..Config::default() });
        assert_eq!(heure_locale(14 * 3600 + 30 * 60), "15:30");
        poser_config(Config::default());
        assert_eq!(heure_locale(14 * 3600 + 30 * 60), "14:30");
    }
}
