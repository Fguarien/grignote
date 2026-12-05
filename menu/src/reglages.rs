#![cfg_attr(not(target_os = "macos"), allow(dead_code))] // fenêtre AppKit : macOS seulement ; sous Linux seuls les tests lisent ce module
//! Fenêtre Réglages : copie de celle de CodexBar 0.85.0 (`Settings/Preferences*.swift`), en mise
//! en page pure — ordres de dessin + zones cliquables interprétés par `dessin.rs`. Les libellés
//! viennent des fichiers `Localizable.strings` (en, fr) de CodexBar, réunis dans `textes.rs`.
//! Design d'après CodexBar (Peter Steinberger, MIT).
//!
//! Ce module porte : le catalogue des réglages (`DEFS`, valeur par défaut, options), leur
//! persistance (`Magasin`, NSUserDefaults sur Mac, une table en test), les valeurs dérivées
//! (intervalle effectif, bande de la barre) et la mise en page des volets.
//!
//! Partage des réglages serveur : `GET/PUT /api/parametres` exigent une session OIDC **humaine**
//! que l'app Mac n'a pas (et ne doit pas fabriquer) : ce qui touche le serveur s'ouvre dans la page
//! web Paramètres ; tout le reste est local.
use crate::carte::Fournisseur;
use crate::textes;
use std::collections::HashMap;

pub const LARGEUR: f64 = 800.0;
pub const HAUTEUR: f64 = 620.0;
pub const BARRE: f64 = 267.0;
pub const ENTETE: f64 = 52.0;
pub const HAUT_BARRE: f64 = 84.0;

/// Identité de la clé de texte : sert au générateur de `textes.rs` (il cherche les appels `k` ci-dessous).
pub const fn k(s: &'static str) -> &'static str {
    s
}

// ───────────────────────────── langue ─────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lang {
    Fr,
    En,
}
impl Lang {
    /// `choix` : « systeme », « fr » ou « en » ; `systeme_fr` : la langue préférée du Mac est le français.
    pub fn resoudre(choix: &str, systeme_fr: bool) -> Lang {
        match choix {
            "fr" => Lang::Fr,
            "en" => Lang::En,
            _ if systeme_fr => Lang::Fr,
            _ => Lang::En,
        }
    }
}
/// Texte d'une clé dans la langue ; `%@` / `%d` / `%1$@` à remplacer par l'appelant.
pub fn t(cle: &str, l: Lang) -> String {
    textes::cherche(cle, l == Lang::Fr).to_string()
}

// ───────────────────────────── catalogue ─────────────────────────────

pub enum Genre {
    Bool,
    /// (valeur, clé de texte)
    Choix(&'static [(&'static str, &'static str)]),
}
pub struct Def {
    pub cle: &'static str,
    pub titre: &'static str,
    pub sous: Option<&'static str>,
    pub genre: Genre,
    pub defaut: &'static str,
}
const fn b(cle: &'static str, titre: &'static str, sous: Option<&'static str>, defaut: bool) -> Def {
    Def { cle, titre, sous, genre: Genre::Bool, defaut: if defaut { "1" } else { "0" } }
}
const fn ch(cle: &'static str, titre: &'static str, sous: Option<&'static str>, opts: &'static [(&'static str, &'static str)], defaut: &'static str) -> Def {
    Def { cle, titre, sous, genre: Genre::Choix(opts), defaut }
}

const O_LANGUE: &[(&str, &str)] = &[("systeme", k("language_system")), ("fr", k("language_french")), ("en", k("language_english"))];
const O_DEVISE: &[(&str, &str)] = &[("eur", k("EUR (€)")), ("usd", k("USD ($)"))];
const O_INTERVALLE: &[(&str, &str)] = &[("manuel", k("refresh_manual")), ("1", k("refresh_1min")), ("2", k("refresh_2min")), ("5", k("refresh_5min")), ("15", k("refresh_15min")), ("30", k("refresh_30min")), ("adaptatif", k("refresh_adaptive"))];
const O_FAIBLE: &[(&str, &str)] = &[("off", k("Off")), ("on", k("On")), ("auto", k("Automatic"))];
const O_STYLE: &[(&str, &str)] = &[("barres", k("menu_bar_style_bars")), ("icone_pct", k("menu_bar_style_icon_percent"))];
const O_SIGNE: &[(&str, &str)] = &[("deficit", k("Ahead of pace is +")), ("reserve", k("Reserve is +"))];
const O_REMPLISSAGE: &[(&str, &str)] = &[("restant", k("usage_bars_fill_remaining")), ("utilise", k("usage_bars_fill_used"))];
const O_REMISE: &[(&str, &str)] = &[("duree", k("reset_times_countdown")), ("heure", k("reset_times_clock"))];
const O_VUE: &[(&str, &str)] = &[("detaillee", k("overview_layout_detailed")), ("compacte", k("overview_layout_compact"))];
const O_SOURCE: &[(&str, &str)] = &[("selection", k("Current selection")), ("max", k("Highest usage"))];
const O_PCT: &[(&str, &str)] = &[("5", k("5 %")), ("10", k("10 %")), ("15", k("15 %")), ("20", k("20 %")), ("25", k("25 %")), ("30", k("30 %")), ("40", k("40 %")), ("50", k("50 %")), ("60", k("60 %")), ("70", k("70 %")), ("80", k("80 %")), ("90", k("90 %"))];
const O_JOURS: &[(&str, &str)] = &[("mois", k("Month to date")), ("tout", k("All")), ("1", k("history_window_1d")), ("7", k("7 days")), ("30", k("30 days")), ("90", k("90 days")), ("365", k("365 days"))];
const O_MODE_GRAPHE: &[(&str, &str)] = &[("cost", k("Cost")), ("tokens", k("Token"))];
const O_PERIODE: &[(&str, &str)] = &[("7j", k("7d")), ("30j", k("30d")), ("90j", k("90d")), ("mois", k("Month to date")), ("tout", k("All"))];
const O_VENTIL: &[(&str, &str)] = &[("fournisseurs", k("Providers")), ("modeles", k("Models"))];
const O_TAILLE: &[(&str, &str)] = &[("petite", k("menu_bar_layout_size_small")), ("normale", k("menu_bar_layout_size_regular")), ("grande", k("menu_bar_layout_size_large"))];
const O_ESPACE: &[(&str, &str)] = &[("serre", k("menu_bar_layout_gap_tight")), ("normal", k("menu_bar_layout_gap_regular"))];
const O_JOURS_OUVRES: &[(&str, &str)] = &[("auto", k("Automatic")), ("4", k("4 days")), ("5", k("5 days")), ("7", k("7 days"))];
const O_TICKS: &[(&str, &str)] = &[("hidden", k("workday_tick_appearance_hidden")), ("subtle", k("workday_tick_appearance_subtle")), ("high", k("workday_tick_appearance_high_contrast"))];
const O_CONFETTIS: &[(&str, &str)] = &[("off", k("confetti_option_off")), ("session", k("confetti_option_session")), ("weekly", k("confetti_option_weekly")), ("both", k("confetti_option_both"))];
const O_VUE_ACT: &[(&str, &str)] = &[("jour", k("Daily")), ("semaine", k("Weekly")), ("cumul", k("Cumulative"))];
const O_COUT: &[(&str, &str)] = &[("les_deux", k("cost_summary_style_both")), ("ligne", k("cost_summary_style_inline")), ("sous_menu", k("cost_summary_style_submenu"))];

pub const DEFS: &[Def] = &[
    // 0 Général
    ch("langue", k("language_title"), Some(k("language_subtitle")), O_LANGUE, "systeme"),
    ch("devise", k("currency_title"), Some(k("currency_subtitle")), O_DEVISE, "eur"),
    b("demarrage", k("start_at_login_title"), None, false),
    ch("intervalle_min", k("refresh_interval_title"), None, O_INTERVALLE, "5"),
    b("rafraichir_ouverture", k("refresh_on_open_title"), None, false),
    ch("faible_conso", k("Low Power Mode"), Some(k("low_power_subtitle")), O_FAIBLE, "off"),
    b("statut_fournisseurs", k("check_provider_status_title"), Some(k("check_provider_status_subtitle")), false),
    // 7 Barre des menus
    ch("barre_style", k("menu_bar_style_title"), None, O_STYLE, "barres"),
    b("barre_contraste", k("menu_bar_inactive_display_contrast_title"), Some(k("menu_bar_inactive_display_contrast_subtitle")), false),
    b("barre_rythme_couleur", k("Color Pace Indicator"), Some(k("Green pace indicator when behind pace, red when ahead of pace (risk of running out early)")), true),
    ch("signe_rythme", k("Pace sign"), None, O_SIGNE, "deficit"),
    b("barre_couleur_fournisseur", k("Color by provider"), None, false),
    ch("source_icone", k("combined_icon_source_title"), Some(k("combined_icon_source_subtitle")), O_SOURCE, "max"),
    b("icone_utilise", k("Show used share on the icon"), Some(k("icon_used_subtitle")), false),
    b("fusionner_icones", k("merge_icons_title"), Some(k("merge_icons_subtitle")), true),
    // 14 Menu
    ch("remplissage", k("usage_bars_fill_title"), None, O_REMPLISSAGE, "restant"),
    b("marqueurs_alerte", k("show_quota_warning_markers_title"), Some(k("show_quota_warning_markers_subtitle")), true),
    b("afficher_rythme", k("show_pace_title"), Some(k("show_pace_subtitle")), true),
    ch("heures_remise", k("reset_times_title"), None, O_REMISE, "duree"),
    b("survol_cartes", k("highlight_menu_cards_on_hover_title"), None, true),
    ch("vue_apercu", k("overview_layout_title"), Some(k("overview_layout_subtitle")), O_VUE, "detaillee"),
    b("afficher_credits", k("show_credits_extra_usage_title"), Some(k("show_credits_extra_usage_subtitle")), true),
    b("rouvrir_apercu", k("Reopen on Overview"), Some(k("reopen_overview_subtitle")), false),
    b("cout_suivi", k("cost_summary_title"), Some(k("show_cost_summary_subtitle_grignote")), true),
    ch("cout_style", k("cost_summary_style_title"), None, O_COUT, "les_deux"),
    ch("cout_jours", k("cost_history_window_title"), Some(k("cost_history_window_help")), O_JOURS, "30"),
    ch("cout_graphe_mode", k("Display mode"), None, O_MODE_GRAPHE, "cost"),
    b("cout_comparaison", k("cost_comparison_periods_title"), Some(k("cost_comparison_periods_subtitle")), false),
    // 25 Notifications
    b("notif_identifiants", k("credential_expiry_notifications_title"), Some(k("credential_expiry_notifications_subtitle")), false),
    b("notif_epuise", k("quota_depleted_title"), Some(k("session_quota_notifications_subtitle")), false),
    b("notif_seuils", k("threshold_warnings_title"), Some(k("quota_warning_notifications_subtitle")), false),
    b("notif_rythme", k("predictive_pace_warnings_title"), Some(k("predictive_pace_warnings_subtitle")), false),
    b("notif_remise", k("limit_reset_notifications_title"), Some(k("limit_reset_notifications_subtitle")), false),
    b("notif_credits", k("codex_reset_credit_expiry_notifications_title"), Some(k("codex_reset_credit_expiry_notifications_subtitle")), false),
    b("notif_avant_remise", k("upcoming_reset_notifications_title"), Some(k("upcoming_reset_notifications_subtitle")), false),
    b("seuil_session_actif", k("Session"), None, true),
    ch("seuil_session_avert", k("quota_warning_warning"), None, O_PCT, "50"),
    ch("seuil_session_crit", k("quota_warning_critical"), None, O_PCT, "20"),
    b("seuil_hebdo_actif", k("quota_warning_weekly_capitalized"), None, true),
    ch("seuil_hebdo_avert", k("quota_warning_warning"), None, O_PCT, "50"),
    ch("seuil_hebdo_crit", k("quota_warning_critical"), None, O_PCT, "20"),
    b("notif_son", k("quota_warning_sound"), None, true),
    b("notif_texte", k("quota_warning_onscreen_alert"), None, false),
    // 40 Usage et dépenses
    ch("activite_vue", k("Activity view"), None, O_VUE_ACT, "jour"),
    ch("jours_ouvres", k("weekly_progress_work_days_title"), Some(k("weekly_progress_work_days_subtitle")), O_JOURS_OUVRES, "auto"),
    ch("ticks_jours", k("workday_tick_appearance_title"), Some(k("workday_tick_appearance_subtitle")), O_TICKS, "subtle"),
    b("liens_changelog", k("show_provider_changelog_links_title"), Some(k("show_provider_changelog_links_subtitle")), false),
    ch("confettis", k("confetti_on_reset_title"), Some(k("confetti_on_reset_subtitle")), O_CONFETTIS, "off"),
    b("surprise_me", k("surprise_me_title"), Some(k("surprise_me_subtitle")), false),
    ch("barre_taille", k("menu_bar_layout_size"), None, O_TAILLE, "normale"),
    ch("barre_espace", k("menu_bar_layout_gap"), None, O_ESPACE, "normal"),
    b("barre_chiffres_mono", k("menu_bar_layout_monospaced_digits"), None, false),
    b("barre_libelles", k("menu_bar_layout_show_window_labels"), None, false),
    ch("depenses_periode", k("Time range"), None, O_PERIODE, "30j"),
    ch("depenses_ventilation", k("Usage & Spend"), None, O_VENTIL, "fournisseurs"),
    // 41 Avancé
    b("masquer_infos", k("hide_personal_info_title"), Some(k("hide_personal_info_subtitle")), false),
    b("debug", k("show_debug_settings_title"), Some(k("show_debug_settings_subtitle_grignote")), false),
];

pub fn def(cle: &str) -> Option<(usize, &'static Def)> {
    DEFS.iter().enumerate().find(|(_, d)| d.cle == cle)
}
pub fn id_de(cle: &str) -> u16 {
    def(cle).map(|(i, _)| i as u16).unwrap_or(u16::MAX)
}

// ───────────────────────────── persistance ─────────────────────────────

/// Magasin clé/valeur texte : NSUserDefaults sur Mac, une table dans les tests.
pub trait Magasin {
    fn lire(&self, cle: &str) -> Option<String>;
    fn ecrire(&mut self, cle: &str, valeur: &str);
}
impl Magasin for HashMap<String, String> {
    fn lire(&self, cle: &str) -> Option<String> {
        self.get(cle).cloned()
    }
    fn ecrire(&mut self, cle: &str, valeur: &str) {
        self.insert(cle.into(), valeur.into());
    }
}

/// Valeurs courantes (défauts + magasin), toujours valides : une valeur inconnue retombe au défaut.
#[derive(Clone, Debug, Default)]
pub struct Valeurs {
    m: HashMap<String, String>,
}
impl Valeurs {
    pub fn charge(mag: &dyn Magasin) -> Valeurs {
        let mut m = HashMap::new();
        for d in DEFS {
            if let Some(v) = mag.lire(d.cle) {
                if valide(d, &v) {
                    m.insert(d.cle.to_string(), v);
                }
            }
        }
        for cle in ["masques_locaux", "ordre_local", "barre_bande", "barre_fournisseur", "tri_alpha", "seulement_actifs", "alertes_fenetres", "accents_locaux", "fenetres_masquees", "metrique_fenetre", "conditionnels", "cond_edition", "bandes_fournisseur", "ordre_precedent", "fuseau_stats"] {
            if let Some(v) = mag.lire(cle) {
                m.insert(cle.to_string(), v);
            }
        }
        Valeurs { m }
    }
    pub fn texte(&self, cle: &str) -> String {
        match (self.m.get(cle), def(cle)) {
            (Some(v), _) => v.clone(),
            (None, Some((_, d))) => d.defaut.to_string(),
            (None, None) => self.m.get(cle).cloned().unwrap_or_default(),
        }
    }
    pub fn bool(&self, cle: &str) -> bool {
        matches!(self.texte(cle).as_str(), "1" | "true" | "oui" | "YES")
    }
    pub fn nombre(&self, cle: &str) -> f64 {
        self.texte(cle).parse().unwrap_or(0.0)
    }
    pub fn liste(&self, cle: &str) -> Vec<String> {
        self.texte(cle).split(',').filter(|s| !s.is_empty()).map(String::from).collect()
    }
    pub fn langue(&self, systeme_fr: bool) -> Lang {
        Lang::resoudre(&self.texte("langue"), systeme_fr)
    }
}
fn valide(d: &Def, v: &str) -> bool {
    match d.genre {
        Genre::Bool => matches!(v, "0" | "1" | "true" | "false" | "YES" | "NO"),
        Genre::Choix(o) => o.iter().any(|(val, _)| *val == v),
    }
}
/// Écrit une valeur (bool normalisé en 0/1) ; rend `false` si elle est refusée.
pub fn ecrire(mag: &mut dyn Magasin, cle: &str, v: &str) -> bool {
    match def(cle) {
        Some((_, d)) if !valide(d, v) => false,
        Some((_, Def { genre: Genre::Bool, .. })) => {
            mag.ecrire(cle, if matches!(v, "1" | "true" | "YES") { "1" } else { "0" });
            true
        }
        _ => {
            mag.ecrire(cle, v);
            true
        }
    }
}
/// Bascule un booléen ; rend la nouvelle valeur.
pub fn basculer(mag: &mut dyn Magasin, cle: &str) -> bool {
    let v = Valeurs::charge(mag);
    let n = !v.bool(cle);
    ecrire(mag, cle, if n { "1" } else { "0" });
    n
}
// ───────────────────────────── effets calculables ─────────────────────────────

/// Intervalle de relevé effectif en secondes, `None` = manuel.
/// - « adaptatif » : 2 min si le menu a été ouvert il y a moins de 10 min, 10 min sinon ;
/// - mode faible consommation (ou système en économie d'énergie si « auto ») : jamais sous 30 min.
pub fn intervalle_effectif(choix: &str, faible: &str, systeme_faible: bool, dernier_menu: Option<i64>, now: i64) -> Option<i64> {
    let base = match choix {
        "manuel" => return None,
        "adaptatif" => match dernier_menu {
            Some(t) if now - t < 600 => 120,
            _ => 600,
        },
        n => n.parse::<i64>().map(|m| m * 60).unwrap_or(300),
    };
    let plafond = faible == "on" || (faible == "auto" && systeme_faible);
    Some(if plafond { base.max(1800) } else { base })
}

/// Seuils d'alerte (part restante %) à marquer sur les barres : (avertissement, critique) de la
/// session et de l'hebdomadaire, ceux dont la case est cochée.
/// (avertissement %, critique %) d'une fenêtre.
pub type Seuil = Option<(f64, f64)>;
pub fn seuils(v: &Valeurs) -> (Seuil, Seuil) {
    let s = v.bool("seuil_session_actif").then(|| (v.nombre("seuil_session_avert"), v.nombre("seuil_session_crit")));
    let h = v.bool("seuil_hebdo_actif").then(|| (v.nombre("seuil_hebdo_avert"), v.nombre("seuil_hebdo_crit")));
    (s, h)
}

// ───────────────────────────── seuils par fenêtre, couleur locale ─────────────────────────────

/// Alertes de quota d'une fenêtre d'un fournisseur (volet de détail) : globales, propres, ou éteintes.
#[derive(Clone, Debug, PartialEq)]
pub enum Alerte {
    Global,
    /// (avertissement %, critique %) de part restante.
    Perso(f64, f64),
    Off,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Surcharge {
    pub id: String,
    pub fenetre: String,
    pub mode: Alerte,
}
/// « Rétablir les valeurs par défaut » des lignes visibles : retire les masquages de `id`.
pub fn raz_fenetres_masquees(liste: &mut Vec<String>, id: &str) {
    liste.retain(|e| !e.starts_with(&format!("{id}|")));
}
/// Fenêtre choisie pour `id` dans la liste « id|Libellé » ; `None` si automatique ou disparue.
pub fn metrique_index(liste: &[String], id: &str, fenetres: &[String]) -> Option<usize> {
    let choisi = liste.iter().find_map(|e| e.strip_prefix(&format!("{id}|")))?;
    fenetres.iter().position(|f| net(f) == choisi)
}
/// Pose (`Some`) ou retire (`None` = automatique) le choix d'un fournisseur.
pub fn poser_metrique(liste: &mut Vec<String>, id: &str, fenetre: Option<&str>) {
    liste.retain(|e| !e.starts_with(&format!("{id}|")));
    if let Some(f) = fenetre {
        liste.push(format!("{id}|{}", net(f)));
    }
}
fn net(s: &str) -> String {
    s.replace([',', '=', '|'], " ")
}
/// « id|Fenêtre=g » / « =o » / « =c:50:20 » → surcharges (les lignes illisibles sont ignorées).
pub fn lire_surcharges(l: &[String]) -> Vec<Surcharge> {
    l.iter()
        .filter_map(|e| {
            let (cle, val) = e.split_once('=')?;
            let (id, fenetre) = cle.split_once('|')?;
            let mode = match val {
                "g" => Alerte::Global,
                "o" => Alerte::Off,
                v => {
                    let mut it = v.strip_prefix("c:")?.split(':');
                    let (a, c) = (it.next()?.parse::<f64>().ok()?, it.next()?.parse::<f64>().ok()?);
                    if !(0.0..=100.0).contains(&a) || !(0.0..=100.0).contains(&c) || c >= a {
                        return None;
                    }
                    Alerte::Perso(a, c)
                }
            };
            Some(Surcharge { id: id.into(), fenetre: fenetre.into(), mode })
        })
        .collect()
}
/// Pose le mode d'une fenêtre dans la liste stockée (« Global » retire l'entrée).
pub fn poser_surcharge(l: &mut Vec<String>, id: &str, fenetre: &str, mode: &Alerte) {
    let cle = format!("{}|{}", net(id), net(fenetre));
    l.retain(|e| e.split_once('=').map(|x| x.0) != Some(cle.as_str()));
    match mode {
        Alerte::Global => {}
        Alerte::Off => l.push(format!("{cle}=o")),
        Alerte::Perso(a, c) => l.push(format!("{cle}=c:{}:{}", a.round(), c.round())),
    }
}
pub fn mode_fenetre(s: &[Surcharge], id: &str, fenetre: &str) -> Alerte {
    s.iter().find(|x| x.id == id && x.fenetre == fenetre).map(|x| x.mode.clone()).unwrap_or(Alerte::Global)
}
/// Seuils effectifs d'une fenêtre : le propre si personnalisé, rien si éteint, sinon le global
/// (session pour la 1re fenêtre, hebdomadaire pour les autres).
pub fn seuil_fenetre(glob: (Seuil, Seuil), s: &[Surcharge], id: &str, fenetre: &str, i: usize) -> Seuil {
    match mode_fenetre(s, id, fenetre) {
        Alerte::Off => None,
        Alerte::Perso(a, c) => Some((a, c)),
        Alerte::Global => if i == 0 { glob.0 } else { glob.1 },
    }
}
/// « #ab87ea » ou « AB87EA » → « #AB87EA » ; rien si ce n'est pas un hexadécimal à six chiffres.
pub fn normaliser_hex(s: &str) -> Option<String> {
    let h = s.trim().trim_start_matches('#');
    (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{}", h.to_uppercase()))
}
/// Couleurs locales « id=#HEX ».
pub fn lire_accents(l: &[String]) -> Vec<(String, String)> {
    l.iter().filter_map(|e| e.split_once('=')).filter_map(|(i, h)| Some((i.to_string(), normaliser_hex(h)?))).collect()
}
pub fn poser_accent(l: &mut Vec<String>, id: &str, hex: Option<&str>) {
    l.retain(|e| e.split_once('=').map(|x| x.0) != Some(id));
    if let Some(h) = hex.and_then(normaliser_hex) {
        l.push(format!("{id}={h}"));
    }
}

// ───────────────────────────── bande de la barre ─────────────────────────────

/// (identifiant, groupe, clé de texte, symbole SF)
pub const JETONS: &[(&str, &str, &str, &str)] = &[
    ("icone", "identite", k("menu_bar_layout_token_icon"), "square"),
    ("nom", "identite", k("menu_bar_layout_token_provider"), "textformat"),
    ("compte", "identite", k("menu_bar_layout_token_account"), "person.crop.circle"),
    ("session_pct", "usage", k("menu_bar_layout_token_session"), "percent"),
    ("hebdo_pct", "usage", k("menu_bar_layout_token_weekly"), "percent"),
    ("depense_pct", "usage", k("menu_bar_layout_token_spend"), "percent"),
    ("auto_pct", "usage", k("menu_bar_layout_token_auto"), "percent"),
    ("barre_usage", "usage", k("menu_bar_layout_token_bar"), "chart.bar.fill"),
    ("rythme_session", "usage", k("menu_bar_layout_token_session_pace"), "gauge.medium"),
    ("rythme_hebdo", "usage", k("menu_bar_layout_token_weekly_pace"), "gauge.medium"),
    ("rythme_auto", "usage", k("menu_bar_layout_token_auto_pace"), "gauge.medium"),
    ("remise_dans", "temps", k("menu_bar_layout_token_resets_in"), "timer"),
    ("remise_a", "temps", k("menu_bar_layout_token_reset_at"), "clock"),
    ("epuise", "temps", k("menu_bar_layout_token_runs_out"), "hourglass"),
    ("solde", "argent", k("Balance"), "creditcard"),
    ("cout_jour", "argent", k("menu_bar_layout_token_cost_today"), "dollarsign.circle"),
    ("cout_fenetre", "argent", k("menu_bar_layout_token_cost_window"), "calendar"),
    ("depense", "argent", k("Spend"), "dollarsign.circle"),
    ("depense_budget", "argent", k("menu_bar_layout_token_spend_budget"), "dollarsign.circle"),
    ("sep_point", "structure", "·", "circle.dotted"),
    ("sep_barre", "structure", "|", "circle.dotted"),
    ("sep_slash", "structure", "/", "circle.dotted"),
    ("sep_tiret", "structure", "-", "circle.dotted"),
    ("sep_puce", "structure", "•", "circle.dotted"),
    ("espace", "structure", k("menu_bar_layout_token_space"), "space"),
    ("saut", "structure", k("menu_bar_layout_token_line_break"), "return"),
];
pub const GROUPES_JETONS: &[(&str, &str)] = &[("identite", k("menu_bar_layout_group_identity")), ("usage", k("menu_bar_layout_group_usage")), ("temps", k("menu_bar_layout_group_time")), ("argent", k("menu_bar_layout_group_money")), ("structure", k("menu_bar_layout_group_structure"))];
pub const BANDE_DEFAUT: &[&str] = &["icone", "auto_pct"];

/// Bibliothèque de jetons conditionnels (réglage libre `conditionnels`).
pub fn conditionnels(v: &Valeurs) -> Vec<crate::conditions::Conditionnel> {
    crate::conditions::decoder(&v.texte("conditionnels"))
}

/// Dispositions propres à un fournisseur (réglage libre `bandes_fournisseur`) : « id<TAB>jeton,jeton » par ligne.
pub fn bandes_fournisseur(v: &Valeurs) -> Vec<(String, Vec<String>)> {
    v.texte("bandes_fournisseur")
        .lines()
        .filter_map(|l| {
            let (id, j) = l.split_once('\t')?;
            (!id.is_empty()).then(|| (id.to_string(), j.split(',').filter(|x| !x.is_empty()).map(String::from).collect()))
        })
        .collect()
}
fn encoder_bandes(l: &[(String, Vec<String>)]) -> String {
    l.iter().map(|(id, j)| format!("{id}\t{}", j.join(","))).collect::<Vec<_>>().join("\n")
}
/// Disposition affichée pour `id` : la sienne si elle existe, sinon celle de tous les fournisseurs.
pub fn bande_pour(v: &Valeurs, id: &str) -> Vec<String> {
    let lib = conditionnels(v);
    let connu = |j: &str| JETONS.iter().any(|x| x.0 == j) || j.strip_prefix("cond:").is_some_and(|n| lib.iter().any(|c| c.nom == n));
    match bandes_fournisseur(v).into_iter().find(|(i, _)| i == id) {
        Some((_, b)) => b.into_iter().filter(|j| connu(j)).collect(),
        None => bande(v),
    }
}
/// Disposition éditée dans la portée `scope` (« » = tous les fournisseurs).
pub fn bande_portee(v: &Valeurs, scope: &str) -> Vec<String> {
    if scope.is_empty() { bande(v) } else { bande_pour(v, scope) }
}
/// Écriture d'une disposition dans sa portée : (clé, valeur). Un fournisseur sans disposition propre part de celle de tous.
pub fn ecrire_bande(v: &Valeurs, scope: &str, b: &[String]) -> (&'static str, String) {
    if scope.is_empty() {
        return ("barre_bande", b.join(","));
    }
    let mut l = bandes_fournisseur(v);
    match l.iter_mut().find(|(i, _)| i == scope) {
        Some(e) => e.1 = b.to_vec(),
        None => l.push((scope.to_string(), b.to_vec())),
    }
    ("bandes_fournisseur", encoder_bandes(&l))
}
/// « Use all-providers layout » : retire la disposition propre du fournisseur.
pub fn utiliser_toutes(v: &Valeurs, scope: &str) -> String {
    let mut l = bandes_fournisseur(v);
    l.retain(|(i, _)| i != scope);
    encoder_bandes(&l)
}

pub fn bande(v: &Valeurs) -> Vec<String> {
    let l = v.liste("barre_bande");
    let lib = conditionnels(v);
    let connu = |j: &str| JETONS.iter().any(|x| x.0 == j) || j.strip_prefix("cond:").is_some_and(|n| lib.iter().any(|c| c.nom == n));
    if l.is_empty() { BANDE_DEFAUT.iter().map(|s| s.to_string()).collect() } else { l.into_iter().filter(|j| connu(j)).collect() }
}

#[derive(Clone)]
pub struct ContexteBande {
    pub utilise: bool,
    pub rythme_signe_deficit: bool,
    pub now: i64,
    pub cout_fenetre: f64,
    /// Fenêtre choisie pour ce fournisseur (Réglages › Métrique de la barre) ; `None` = automatique.
    pub metrique: Option<usize>,
    /// Étiquettes de fenêtre devant les pourcentages (« S 76 % ») et espacement serré entre valeurs.
    pub libelles: bool,
    pub serre: bool,
    pub fr: bool,
    /// Jetons conditionnels de la bibliothèque (`cond:<nom>` dans la bande).
    pub conditionnels: Vec<crate::conditions::Conditionnel>,
}
fn signe(x: f64, deficit: bool) -> String {
    let x = if deficit { x } else { -x };
    format!("{}{}%", if x >= 0.0 { "+" } else { "-" }, x.abs().round() as i64)
}
fn etiquette(cx: &ContexteBande, lettre: char, valeur: String) -> String {
    if cx.libelles { format!("{lettre} {valeur}") } else { valeur }
}
/// Texte d'un jeton pour un fournisseur ; `None` = rien à afficher (jeton ignoré).
pub fn texte_jeton(jeton: &str, p: &Fournisseur, cx: &ContexteBande) -> Option<String> {
    let fen = |i: usize| p.fenetres.get(i);
    let part = |u: f64| if cx.utilise { u } else { (100.0 - u).clamp(0.0, 100.0) };
    let pct = |u: f64| format!("{}%", part(u).round() as i64);
    let budget = p.budget.as_ref().filter(|b| b.limite > 0.0);
    let auto = || fen(cx.metrique.unwrap_or(0)).or(fen(0)).map(|w| w.utilise).or_else(|| budget.map(|b| b.utilise / b.limite * 100.0));
    let remise = |i: usize| fen(i).and_then(|w| w.remise).map(|t| t - cx.now).filter(|s| *s >= 0);
    if let Some(nom) = jeton.strip_prefix("cond:") {
        // Jeton conditionnel : la branche retenue s'écrit comme une mini-bande (sans conditionnel imbriqué).
        let c = cx.conditionnels.iter().find(|c| c.nom == nom)?;
        let branche: Vec<String> = crate::conditions::branche(c, p, cx.now, cx.metrique).iter().filter(|j| !j.starts_with("cond:")).cloned().collect();
        let t = bande_texte(&branche, p, cx).1;
        return Some(t).filter(|t| !t.is_empty());
    }
    Some(match jeton {
        "nom" => p.nom.clone(),
        "compte" => p.compte.clone()?,
        "session_pct" => etiquette(cx, 'S', pct(fen(0)?.utilise)),
        "hebdo_pct" => etiquette(cx, if cx.fr { 'H' } else { 'W' }, pct(fen(1)?.utilise)),
        "depense_pct" => pct(budget.map(|b| b.utilise / b.limite * 100.0)?),
        "auto_pct" => pct(auto()?),
        "barre_usage" => {
            let u = auto()?;
            let n = ((part(u) / 100.0) * 5.0).round() as usize;
            format!("{}{}", "▰".repeat(n.min(5)), "▱".repeat(5 - n.min(5)))
        }
        "rythme_session" => signe(fen(0)?.ecart?, cx.rythme_signe_deficit),
        "rythme_hebdo" => signe(fen(1)?.ecart?, cx.rythme_signe_deficit),
        "rythme_auto" => signe(fen(cx.metrique.unwrap_or(0)).or(fen(0))?.ecart?, cx.rythme_signe_deficit),
        "remise_dans" => crate::carte::duree(remise(0)? as f64),
        "remise_a" => crate::carte::heure_locale(fen(0)?.remise?),
        "epuise" => crate::carte::duree(fen(0)?.epuise_s?),
        "solde" => p.solde.clone()?,
        "cout_jour" => crate::carte::eur(p.aujourdhui),
        "cout_fenetre" => crate::carte::eur(cx.cout_fenetre),
        "depense" => crate::carte::eur(budget?.utilise),
        "depense_budget" => format!("{} / {}", crate::carte::eur(budget?.utilise), crate::carte::eur(budget?.limite)),
        "sep_point" => "·".into(),
        "sep_barre" => "|".into(),
        "sep_slash" => "/".into(),
        "sep_tiret" => "-".into(),
        "sep_puce" => "•".into(),
        "espace" => " ".into(),
        "saut" => "\n".into(),
        _ => return None,
    })
}
/// (l'icône est dans la bande ?, texte accolé à l'icône).
pub fn bande_texte(jetons: &[String], p: &Fournisseur, cx: &ContexteBande) -> (bool, String) {
    let icone = jetons.iter().any(|j| j == "icone");
    let mut morceaux: Vec<String> = vec![];
    for j in jetons.iter().filter(|j| *j != "icone") {
        if let Some(t) = texte_jeton(j, p, cx) {
            morceaux.push(t);
        }
    }
    // Les séparateurs et espaces s'accolent ; deux valeurs voisines sont séparées par une espace.
    let mut out = String::new();
    for (i, m) in morceaux.iter().enumerate() {
        let sep = matches!(m.as_str(), "·" | "|" | "/" | "-" | "•" | " " | "\n");
        let prec_sep = i > 0 && matches!(morceaux[i - 1].as_str(), "·" | "|" | "/" | "-" | "•" | " " | "\n");
        if i > 0 && !sep && !prec_sep {
            out.push(if cx.serre { '\u{2009}' } else { ' ' });
        }
        if sep && m != " " && m != "\n" {
            out.push(' ');
            out.push_str(m);
            out.push(' ');
        } else {
            out.push_str(m);
        }
    }
    (icone, out.trim().to_string())
}

/// Ajoute un jeton à la bande (clic sur la palette) ; au plus 12 jetons.
pub fn bande_ajouter(b: &mut Vec<String>, jeton: &str) {
    if JETONS.iter().any(|j| j.0 == jeton) && b.len() < 12 {
        b.push(jeton.to_string());
    }
}
/// Retire le jeton à l'indice `i` (clic sur un jeton posé).
pub fn bande_retirer(b: &mut Vec<String>, i: usize) {
    if i < b.len() {
        b.remove(i);
    }
}

// ───────────────────────────── fournisseurs : masque et ordre locaux ─────────────────────────────

/// Écritures réelles d'un changement de réglage `cle=valeur` : l'ordre des fournisseurs garde sa
/// version précédente (réglage libre `ordre_precedent`) pour « Undo » ; `annuler_ordre` la restaure.
pub fn ecritures(v: &Valeurs, cle: &str, valeur: &str) -> Vec<(String, String)> {
    let paire = |k: &str, x: &str| (k.to_string(), x.to_string());
    match cle {
        "ordre_local" if v.texte("ordre_local") != valeur => vec![paire("ordre_precedent", &format!("={}", v.texte("ordre_local"))), paire("ordre_local", valeur)],
        "annuler_ordre" => match v.texte("ordre_precedent").strip_prefix('=') {
            Some(prec) => vec![paire("ordre_local", prec), paire("ordre_precedent", "")],
            None => vec![],
        },
        _ => vec![paire(cle, valeur)],
    }
}
/// Entrées du menu « filtre » de la liste des fournisseurs : (titre, « clé=valeur », coché).
pub fn entrees_filtre(v: &Valeurs, l: Lang) -> Vec<(String, String, bool)> {
    let seul = v.bool("seulement_actifs");
    let mut e = vec![
        (t("Only show enabled providers", l), format!("seulement_actifs={}", if seul { "0" } else { "1" }), seul),
        (t("Restore default order", l), "ordre_local=".to_string(), false),
    ];
    if v.texte("ordre_precedent").starts_with('=') {
        e.push((t("Undo", l), "annuler_ordre=1".to_string(), false));
    }
    e
}
/// Applique l'ordre local (`ordre`, ids) puis écarte les ids masqués ; les ids hors `ordre`
/// gardent leur ordre d'origine, après ceux de la liste.
pub fn ordonner(ids: &[String], ordre: &[String], masques: &[String], seulement_visibles: bool) -> Vec<String> {
    let mut sortie: Vec<String> = ordre.iter().filter(|i| ids.contains(i)).cloned().collect();
    for i in ids {
        if !sortie.contains(i) {
            sortie.push(i.clone());
        }
    }
    if seulement_visibles {
        sortie.retain(|i| !masques.contains(i));
    }
    sortie
}
pub fn deplacer(ordre: &mut Vec<String>, id: &str, delta: i32) {
    if let Some(i) = ordre.iter().position(|x| x == id) {
        let j = (i as i32 + delta).clamp(0, ordre.len() as i32 - 1) as usize;
        let x = ordre.remove(i);
        ordre.insert(j, x);
    }
}
pub fn basculer_masque(masques: &mut Vec<String>, id: &str) {
    if let Some(i) = masques.iter().position(|x| x == id) {
        masques.remove(i);
    } else {
        masques.push(id.to_string());
    }
}
/// « jean.dupont@exemple.fr » → « j•••@e•••.fr » (réglage « Masquer les informations personnelles »).
pub fn masquer_email(s: &str) -> String {
    match s.split_once('@') {
        Some((l, d)) if !l.is_empty() && !d.is_empty() => {
            let (nom, tld) = d.rsplit_once('.').unwrap_or((d, ""));
            let init = |x: &str| x.chars().next().map(|c| c.to_string()).unwrap_or_default();
            format!("{}•••@{}•••{}", init(l), init(nom), if tld.is_empty() { String::new() } else { format!(".{tld}") })
        }
        _ => s.to_string(),
    }
}

// ───────────────────────────── identifiants de zones ─────────────────────────────

pub const L_QUITTER: u16 = 1;
pub const L_SERVEUR: u16 = 2;
pub const L_AFFICHAGE: u16 = 3;
pub const L_FOURNISSEURS: u16 = 4;
pub const L_DEPOT: u16 = 5;
pub const L_SOURCE: u16 = 6;
pub const L_ETAT: u16 = 7;
pub const L_CODEXBAR: u16 = 8;
pub const L_COPIER_JSON: u16 = 9;
pub const L_EXPORTER_JSON: u16 = 10;
pub const L_PARTAGER: u16 = 11;
pub const L_ACTUALISER: u16 = 12;
pub const L_FUSEAU_MAC: u16 = 15;
pub const L_NOTES: u16 = 16;
pub const L_JOURNAL: u16 = 13;
pub const L_ESSAI_NOTIF: u16 = 14;
pub const L_PROV_HAUT: u16 = 100; // + indice du fournisseur
pub const L_PROV_BAS: u16 = 200;
pub const L_PROV_OUVRIR: u16 = 300;
pub const B_PROV: u16 = 1000; // + indice du fournisseur : afficher / masquer dans le menu
pub const B_FEN: u16 = 4000; // + 16 × fournisseur + fenêtre : ligne d'utilisation visible
pub const L_PROV_FEN_RAZ: u16 = 400; // + indice du fournisseur
pub const B_SOURCE: u16 = 2000; // + indice : source de coût
/// Zones « jeton » : 0..JETONS.len() = palette, 100.. = jetons posés.
pub const J_POSE: u16 = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Volet {
    Reglage(u8),
    Fournisseur(u8),
}
/// (clé du titre, symbole SF, couleur de la pastille)
pub const VOLETS: [(&str, &str, (f64, f64, f64)); 7] = [
    (k("tab_general"), "gearshape.fill", (0.56, 0.56, 0.58)),
    (k("tab_usage_spend"), "chart.bar.fill", (0.20, 0.78, 0.35)),
    (k("tab_notifications"), "bell.badge.fill", (1.0, 0.27, 0.23)),
    (k("tab_menu_bar"), "menubar.rectangle", (0.04, 0.52, 1.0)),
    (k("tab_menu"), "filemenu.and.selection", (0.2, 0.7, 0.78)),
    (k("tab_advanced"), "slider.horizontal.3", (0.69, 0.32, 0.87)),
    (k("tab_about"), "terminal.fill", (0.1, 0.1, 0.1)),
];
pub const V_GENERAL: u8 = 0;
pub const V_USAGE: u8 = 1;
pub const V_NOTIFS: u8 = 2;
pub const V_BARRE: u8 = 3;
pub const V_MENU: u8 = 4;
pub const V_AVANCE: u8 = 5;

/// Un fournisseur tel que la fenêtre le montre.
#[derive(Clone, Debug, Default)]
pub struct Prov {
    pub id: String,
    pub nom: String,
    pub present: bool,
    pub masque: bool,
    pub erreur: Option<String>,
    pub plan: Option<String>,
    pub compte: Option<String>,
    pub maj: String,
    pub lignes: Vec<(String, String)>,
    /// Couleur d'accent effective (« #RRGGBB ») et si elle est propre à ce poste.
    pub accent: String,
    pub accent_perso: bool,
    /// Fenêtres de quota (libellé, mode d'alerte) ; Session et Weekly si le fournisseur n'en rapporte pas.
    pub fenetres: Vec<(String, Alerte)>,
    /// Lignes d'utilisation masquées dans le menu (libellés de fenêtres).
    pub masquees: Vec<String>,
    /// Fenêtre qui pilote le pourcentage de la barre : 0 = automatique, 1 + indice sinon.
    pub metrique: usize,
}
impl Prov {
    pub fn actif(&self) -> bool {
        self.present && !self.masque
    }
}

pub struct Ctx<'a> {
    pub lang: Lang,
    pub v: &'a Valeurs,
    pub provs: &'a [Prov],
    pub volet: Volet,
    pub recherche: &'a str,
    pub defil: f64,
    pub defil_barre: f64,
    pub demarrage: bool,
    pub relais: &'a str,
    pub version: &'a str,
    pub build: &'a str,
    pub peut_reculer: bool,
    pub peut_avancer: bool,
    /// Barre latérale affichée (bouton de l'en-tête).
    pub barre_visible: bool,
    /// Dépenses des 30 derniers jours (€ par jour, du plus ancien au plus récent).
    pub jours: &'a [f64],
    pub jeton_apercu: &'a str,
    /// Tableau de bord des dépenses (période choisie) et jour sélectionné dans le graphique (indice).
    pub tableau: Option<&'a crate::tableau::Tableau>,
    /// Objet `usage` (carte d'activité 365 jours, fuseau) ; `None` si l'API ne le sert pas encore.
    pub usage: Option<&'a crate::carte::Usage>,
    pub jour: Option<usize>,
    /// Fournisseurs à coût : (id, nom).
    pub sources: &'a [(String, String)],
    /// Capture hors écran : dessiner le texte de la recherche (en direct, c'est le champ natif).
    pub dessiner_recherche: bool,
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::carte::{Budget, Fenetre};

    #[test]
    fn surcharges_persistance_et_heritage() {
        let mut l: Vec<String> = vec![];
        poser_surcharge(&mut l, "claude", "Session", &Alerte::Perso(60.0, 25.0));
        poser_surcharge(&mut l, "claude", "Weekly", &Alerte::Off);
        poser_surcharge(&mut l, "grok", "Session, x", &Alerte::Off);
        assert_eq!(l.len(), 3);
        let s = lire_surcharges(&l);
        let glob: (Seuil, Seuil) = (Some((50.0, 20.0)), Some((40.0, 10.0)));
        assert_eq!(seuil_fenetre(glob, &s, "claude", "Session", 0), Some((60.0, 25.0)));
        assert_eq!(seuil_fenetre(glob, &s, "claude", "Weekly", 1), None, "éteint");
        assert_eq!(seuil_fenetre(glob, &s, "grok", "Session", 0), Some((50.0, 20.0)), "autre fournisseur : global");
        assert_eq!(seuil_fenetre(glob, &s, "mistral", "Monthly", 2), Some((40.0, 10.0)), "fenêtre ≥ 2 : hebdomadaire global");
        assert_eq!(seuil_fenetre((None, None), &s, "mistral", "Session", 0), None, "global éteint : hérité éteint");
        // Remettre « Global » retire l'entrée ; remplacer ne duplique pas.
        poser_surcharge(&mut l, "claude", "Session", &Alerte::Perso(70.0, 30.0));
        assert_eq!(l.iter().filter(|e| e.starts_with("claude|Session=")).count(), 1);
        poser_surcharge(&mut l, "claude", "Session", &Alerte::Global);
        assert!(!l.iter().any(|e| e.starts_with("claude|Session=")));
        // Valeurs illisibles ou incohérentes (critique ≥ avertissement) ignorées.
        assert!(lire_surcharges(&["a|b=c:20:50".to_string(), "a|b=c:x".to_string(), "a|b=zz".to_string(), "nimporte".to_string()]).is_empty());
    }

    #[test]
    fn couleur_locale_hex() {
        assert_eq!(normaliser_hex("#ab87ea").as_deref(), Some("#AB87EA"));
        assert_eq!(normaliser_hex(" AB87EA ").as_deref(), Some("#AB87EA"));
        assert_eq!(normaliser_hex("#12345"), None);
        assert_eq!(normaliser_hex("#GG0000"), None);
        let mut l = vec![];
        poser_accent(&mut l, "claude", Some("#cc7c5e"));
        poser_accent(&mut l, "grok", Some("nimporte"));
        poser_accent(&mut l, "claude", Some("#112233"));
        assert_eq!(lire_accents(&l), vec![("claude".to_string(), "#112233".to_string())]);
        poser_accent(&mut l, "claude", None);
        assert!(l.is_empty(), "retour à la couleur de l'API");
    }

    fn magasin() -> HashMap<String, String> {
        HashMap::new()
    }
    fn fourn() -> Fournisseur {
        Fournisseur {
            id: "claude".into(),
            nom: "Claude".into(),
            compte: Some("jean@exemple.fr".into()),
            fenetres: vec![
                Fenetre { libelle: "Session".into(), utilise: 24.0, remise: Some(10_000 + 5400), duree_s: None, attendu: None, ecart: Some(5.0), tient: Some(true), epuise_s: Some(7200.0) },
                Fenetre { libelle: "Weekly".into(), utilise: 60.0, remise: None, duree_s: None, attendu: None, ecart: Some(-8.0), tient: Some(true), epuise_s: None },
            ],
            budget: Some(Budget { libelle: "Mois".into(), limite: 60.0, utilise: 30.0 }),
            aujourdhui: 1.5,
            solde: Some("Solde : 5 $".into()),
            ..Default::default()
        }
    }

    #[test]
    fn chaque_reglage_a_un_defaut_valide_et_des_options_uniques() {
        let mut vus = std::collections::HashSet::new();
        for d in DEFS {
            assert!(vus.insert(d.cle), "clé en double : {}", d.cle);
            assert!(valide(d, d.defaut), "défaut invalide : {}", d.cle);
            if let Genre::Choix(o) = d.genre {
                let valeurs: std::collections::HashSet<_> = o.iter().map(|x| x.0).collect();
                assert_eq!(valeurs.len(), o.len(), "option en double : {}", d.cle);
            }
            assert!(!t(d.titre, Lang::Fr).is_empty());
        }
        assert!(DEFS.len() < B_PROV as usize, "les ids de zones ne doivent pas chevaucher");
    }

    #[test]
    fn persistance_aller_retour_et_valeurs_refusees() {
        let mut m = magasin();
        let v = Valeurs::charge(&m);
        assert_eq!(v.texte("devise"), "eur");
        assert!(!v.bool("demarrage") && v.texte("intervalle_min") == "5");
        assert!(ecrire(&mut m, "devise", "usd"));
        assert!(ecrire(&mut m, "survol_cartes", "0"));
        assert!(!ecrire(&mut m, "devise", "yen"), "valeur hors options refusée");
        assert!(!ecrire(&mut m, "langue", "klingon"));
        assert!(!ecrire(&mut m, "inconnue", "x") || def("inconnue").is_none());
        let v = Valeurs::charge(&m);
        assert_eq!(v.texte("devise"), "usd");
        assert!(!v.bool("survol_cartes"), "un défaut vrai se désactive");
        // Une valeur invalide déjà stockée retombe au défaut.
        m.insert("remplissage".into(), "n'importe quoi".into());
        assert_eq!(Valeurs::charge(&m).texte("remplissage"), "restant");
        // Anciens réglages (booléens NSUserDefaults lus en texte, entier de l'intervalle).
        let mut vieux = magasin();
        vieux.insert("rafraichir_ouverture".into(), "1".into());
        vieux.insert("intervalle_min".into(), "15".into());
        vieux.insert("icone_utilise".into(), "0".into());
        let v = Valeurs::charge(&vieux);
        assert!(v.bool("rafraichir_ouverture") && !v.bool("icone_utilise") && v.texte("intervalle_min") == "15");
    }
    #[test]
    fn basculer_inverse_et_normalise() {
        let mut m = magasin();
        assert!(basculer(&mut m, "debug"));
        assert_eq!(m["debug"], "1");
        assert!(!basculer(&mut m, "debug"));
        assert_eq!(m["debug"], "0");
        assert!(!basculer(&mut m, "survol_cartes"), "défaut vrai → faux");
    }
    #[test]
    fn langue_resolue() {
        assert_eq!(Lang::resoudre("systeme", true), Lang::Fr);
        assert_eq!(Lang::resoudre("systeme", false), Lang::En);
        assert_eq!(Lang::resoudre("en", true), Lang::En);
        assert_eq!(Lang::resoudre("fr", false), Lang::Fr);
        assert_eq!(t("tab_general", Lang::Fr), "Général");
        assert_eq!(t("tab_general", Lang::En), "General");
        assert_eq!(t("clé inexistante", Lang::Fr), "clé inexistante");
    }
    #[test]
    fn intervalle_adaptatif_manuel_et_faible_consommation() {
        assert_eq!(intervalle_effectif("manuel", "off", false, None, 0), None);
        assert_eq!(intervalle_effectif("5", "off", false, None, 0), Some(300));
        assert_eq!(intervalle_effectif("1", "off", false, None, 0), Some(60));
        assert_eq!(intervalle_effectif("adaptatif", "off", false, Some(900), 1000), Some(120), "menu ouvert récemment");
        assert_eq!(intervalle_effectif("adaptatif", "off", false, Some(0), 5000), Some(600), "menu délaissé");
        assert_eq!(intervalle_effectif("adaptatif", "off", false, None, 5000), Some(600));
        assert_eq!(intervalle_effectif("5", "on", false, None, 0), Some(1800), "faible consommation : plancher 30 min");
        assert_eq!(intervalle_effectif("5", "auto", true, None, 0), Some(1800));
        assert_eq!(intervalle_effectif("5", "auto", false, None, 0), Some(300), "auto sans économie d'énergie système");
        assert_eq!(intervalle_effectif("30", "on", false, None, 0), Some(1800));
        assert_eq!(intervalle_effectif("illisible", "off", false, None, 0), Some(300));
    }
    #[test]
    fn seuils_suivent_les_cases() {
        let mut m = magasin();
        ecrire(&mut m, "seuil_hebdo_actif", "0");
        ecrire(&mut m, "seuil_session_avert", "60");
        let (s, h) = seuils(&Valeurs::charge(&m));
        assert_eq!(s, Some((60.0, 20.0)));
        assert_eq!(h, None);
    }

    #[test]
    fn jeton_conditionnel_dans_la_bande() {
        use crate::conditions::*;
        let fen = |l: &str, u: f64| crate::carte::Fenetre { libelle: l.into(), utilise: u, remise: None, duree_s: None, attendu: None, ecart: None, tient: None, epuise_s: None };
        let p = |u: f64| Fournisseur { id: "claude".into(), nom: "Claude".into(), fenetres: vec![fen("Session", u), fen("Weekly", 10.0)], ..Default::default() };
        let c = Conditionnel { nom: "Alerte".into(), conditions: vec![Condition { lien: Lien::Et, metrique: "session".into(), sens: Sens::Utilise, cmp: Cmp::SupEgal, seuil: 80.0 }], alors: vec!["nom".into(), "session_pct".into()], sinon: vec!["hebdo_pct".into()] };
        let lib = vec![c];
        let cx = ContexteBande { utilise: true, rythme_signe_deficit: true, now: 0, cout_fenetre: 0.0, metrique: None, libelles: false, serre: false, fr: false, conditionnels: lib.clone() };
        let b = vec!["icone".to_string(), "cond:Alerte".to_string()];
        assert_eq!(bande_texte(&b, &p(90.0), &cx).1, "Claude 90%", "condition vraie : branche ALORS");
        assert_eq!(bande_texte(&b, &p(50.0), &cx).1, "10%", "condition fausse : branche SINON");
        assert_eq!(bande_texte(&["cond:Inconnu".to_string()], &p(90.0), &cx).1, "", "conditionnel absent de la bibliothèque : rien");
        // Les réglages : la bibliothèque est lue, et un jeton `cond:` n'est gardé que s'il existe.
        let m: HashMap<String, String> = [("conditionnels".to_string(), encoder(&lib)), ("barre_bande".to_string(), "icone,cond:Alerte,cond:Fantome".to_string())].into();
        let v = Valeurs::charge(&m);
        assert_eq!(conditionnels(&v), lib);
        assert_eq!(bande(&v), vec!["icone", "cond:Alerte"]);
    }
    #[test]
    fn disposition_par_fournisseur_et_saut_de_ligne() {
        let v0 = Valeurs::charge(&HashMap::<String, String>::new());
        let (cle, val) = ecrire_bande(&v0, "", &["icone".to_string(), "nom".to_string()]);
        assert_eq!(cle, "barre_bande");
        let m: HashMap<String, String> = [(cle.to_string(), val)].into();
        let v1 = Valeurs::charge(&m);
        assert_eq!(bande_pour(&v1, "claude"), vec!["icone", "nom"], "sans disposition propre : celle de tous");
        // Une disposition propre à claude ne touche ni les autres ni la globale.
        let (cle, val) = ecrire_bande(&v1, "claude", &["session_pct".to_string(), "saut".to_string(), "hebdo_pct".to_string()]);
        assert_eq!(cle, "bandes_fournisseur");
        let mut m2 = m.clone();
        m2.insert(cle.to_string(), val);
        let v2 = Valeurs::charge(&m2);
        assert_eq!(bande_pour(&v2, "claude"), vec!["session_pct", "saut", "hebdo_pct"]);
        assert_eq!(bande_pour(&v2, "grok"), vec!["icone", "nom"]);
        assert_eq!(bande_portee(&v2, ""), vec!["icone", "nom"]);
        assert_eq!(bande_portee(&v2, "claude"), vec!["session_pct", "saut", "hebdo_pct"]);
        // Deuxième fournisseur : les deux lignes coexistent.
        let (_, val) = ecrire_bande(&v2, "grok", &["nom".to_string()]);
        let mut m3 = m2.clone();
        m3.insert("bandes_fournisseur".into(), val);
        let v3 = Valeurs::charge(&m3);
        assert_eq!((bande_pour(&v3, "grok"), bande_pour(&v3, "claude").len()), (vec!["nom".to_string()], 3));
        // « Use all-providers layout » : retour à la disposition commune, l'autre fournisseur garde la sienne.
        let mut m4 = m3.clone();
        m4.insert("bandes_fournisseur".into(), utiliser_toutes(&v3, "claude"));
        let v4 = Valeurs::charge(&m4);
        assert_eq!((bande_pour(&v4, "claude"), bande_pour(&v4, "grok")), (vec!["icone".to_string(), "nom".to_string()], vec!["nom".to_string()]));
        // Saut de ligne : le titre se coupe en deux lignes, sans espace autour.
        let fen = |l: &str, u: f64| crate::carte::Fenetre { libelle: l.into(), utilise: u, remise: None, duree_s: None, attendu: None, ecart: None, tient: None, epuise_s: None };
        let p = Fournisseur { id: "claude".into(), nom: "Claude".into(), fenetres: vec![fen("Session", 24.0), fen("Weekly", 40.0)], ..Default::default() };
        let cx = ContexteBande { utilise: false, rythme_signe_deficit: true, now: 0, cout_fenetre: 0.0, metrique: None, libelles: false, serre: false, fr: false, conditionnels: vec![] };
        assert_eq!(bande_texte(&bande_pour(&v2, "claude"), &p, &cx).1, "76%\n60%");
        assert!(JETONS.iter().any(|j| j.0 == "saut"));
    }
    #[test]
    fn ordre_des_fournisseurs_restaurer_et_annuler() {
        let ids: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        let mut m: HashMap<String, String> = HashMap::new();
        let appliquer = |m: &mut HashMap<String, String>, cle: &str, val: &str| {
            let v = Valeurs::charge(m);
            for (k, x) in ecritures(&v, cle, val) {
                m.insert(k, x);
            }
        };
        let ordre = |m: &HashMap<String, String>| { let v = Valeurs::charge(m); ordonner(&ids, &v.liste("ordre_local"), &[], false) };
        let entrees = |m: &HashMap<String, String>| entrees_filtre(&Valeurs::charge(m), Lang::En).into_iter().map(|e| e.1).collect::<Vec<_>>();
        assert_eq!(entrees(&m), vec!["seulement_actifs=1", "ordre_local="], "pas d'Undo avant un changement d'ordre");
        appliquer(&mut m, "ordre_local", "c,a,b");
        assert_eq!(ordre(&m), vec!["c", "a", "b"]);
        assert!(entrees(&m).contains(&"annuler_ordre=1".to_string()), "Undo apparaît après un changement");
        appliquer(&mut m, "ordre_local", "b,c,a");
        appliquer(&mut m, "annuler_ordre", "1");
        assert_eq!(ordre(&m), vec!["c", "a", "b"], "Undo : retour à l'ordre précédent");
        assert!(!entrees(&m).contains(&"annuler_ordre=1".to_string()), "un seul niveau d'annulation");
        appliquer(&mut m, "annuler_ordre", "1");
        assert_eq!(ordre(&m), vec!["c", "a", "b"], "Undo sans historique : rien");
        // « Restore default order » = ordre vide, annulable lui aussi.
        let (_, restaurer, _) = entrees_filtre(&Valeurs::charge(&m), Lang::En).remove(1);
        let (cle, val) = restaurer.split_once('=').unwrap();
        appliquer(&mut m, cle, val);
        assert_eq!(ordre(&m), vec!["a", "b", "c"], "ordre d'origine");
        appliquer(&mut m, "annuler_ordre", "1");
        assert_eq!(ordre(&m), vec!["c", "a", "b"], "Undo après restauration");
        appliquer(&mut m, "ordre_local", "c,a,b");
        assert!(!entrees(&m).is_empty() && ecritures(&Valeurs::charge(&m), "ordre_local", "c,a,b").len() == 1, "valeur inchangée : pas d'historique parasite");
    }
    #[test]
    fn libelles_et_espacement_de_la_bande() {
        let fen = |l: &str, u: f64| crate::carte::Fenetre { libelle: l.into(), utilise: u, remise: None, duree_s: None, attendu: None, ecart: None, tient: None, epuise_s: None };
        let p = Fournisseur { id: "claude".into(), nom: "Claude".into(), fenetres: vec![fen("Session", 24.0), fen("Weekly", 40.0)], ..Default::default() };
        let jetons: Vec<String> = vec!["session_pct".into(), "hebdo_pct".into()];
        let cx = ContexteBande { utilise: false, rythme_signe_deficit: true, now: 0, cout_fenetre: 0.0, metrique: None, libelles: false, serre: false, fr: false, conditionnels: vec![] };
        assert_eq!(bande_texte(&jetons, &p, &cx).1, "76% 60%");
        assert_eq!(bande_texte(&jetons, &p, &ContexteBande { libelles: true, ..cx.clone() }).1, "S 76% W 60%", "étiquettes de fenêtre");
        assert_eq!(bande_texte(&jetons, &p, &ContexteBande { libelles: true, fr: true, ..cx.clone() }).1, "S 76% H 60%");
        assert_eq!(bande_texte(&jetons, &p, &ContexteBande { serre: true, ..cx.clone() }).1, "76%\u{2009}60%", "espacement serré");
    }
    #[test]
    fn bande_par_defaut_edition_et_texte() {
        let mut m = magasin();
        let v = Valeurs::charge(&m);
        assert_eq!(bande(&v), vec!["icone", "auto_pct"]);
        let mut b = bande(&v);
        bande_ajouter(&mut b, "sep_barre");
        bande_ajouter(&mut b, "rythme_session");
        bande_ajouter(&mut b, "n'existe pas");
        assert_eq!(b, vec!["icone", "auto_pct", "sep_barre", "rythme_session"]);
        bande_retirer(&mut b, 1);
        assert_eq!(b, vec!["icone", "sep_barre", "rythme_session"]);
        bande_retirer(&mut b, 99);
        m.insert("barre_bande".into(), b.join(","));
        assert_eq!(bande(&Valeurs::charge(&m)), b);
        for _ in 0..30 {
            bande_ajouter(&mut b, "espace");
        }
        assert_eq!(b.len(), 12);
        // Texte : « 76 % restant » + signe de rythme selon la convention choisie.
        let p = fourn();
        let cx = ContexteBande { utilise: false, rythme_signe_deficit: true, now: 10_000, cout_fenetre: 12.0, metrique: None, libelles: false, serre: false, fr: false, conditionnels: vec![] };
        let j = |l: &[&str]| bande_texte(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>(), &p, &cx);
        assert_eq!(j(&["icone", "auto_pct"]), (true, "76%".into()));
        assert_eq!(j(&["auto_pct", "sep_barre", "hebdo_pct"]), (false, "76% | 40%".into()));
        assert_eq!(j(&["rythme_session", "rythme_hebdo"]), (false, "+5% -8%".into()));
        let cx2 = ContexteBande { rythme_signe_deficit: false, ..cx.clone() };
        assert_eq!(bande_texte(&["rythme_session".to_string()], &p, &cx2).1, "-5%", "signe inversé : la réserve est +");
        let cxu = ContexteBande { utilise: true, ..cx.clone() };
        assert_eq!(bande_texte(&["session_pct".to_string()], &p, &cxu).1, "24%");
        assert_eq!(j(&["remise_dans"]).1, "1 h 30 min");
        assert_eq!(j(&["nom", "espace", "compte"]).1, "Claude jean@exemple.fr");
        assert_eq!(j(&["depense_budget"]).1, "30,00\u{a0}€ / 60,00\u{a0}€");
        assert_eq!(j(&["depense_pct"]).1, "50%");
        assert_eq!(j(&["cout_jour", "cout_fenetre"]).1, "1,50\u{a0}€ 12,00\u{a0}€");
        assert_eq!(j(&["solde"]).1, "Solde : 5 $");
        assert_eq!(j(&["barre_usage"]).1, "▰▰▰▰▱");
        assert_eq!(j(&["epuise"]).1, "2 h");
        assert_eq!(j(&["icone"]), (true, String::new()));
        assert!(!j(&["hebdo_pct", "remise_a"]).0);
        // Jeton sans donnée : ignoré, pas d'espace parasite.
        let vide = Fournisseur { nom: "X".into(), ..Default::default() };
        assert_eq!(bande_texte(&["session_pct".to_string(), "sep_point".to_string(), "nom".to_string()], &vide, &cx).1, "· X");
    }

    #[test]
    fn ordre_masque_et_deplacement() {
        let ids: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        assert_eq!(ordonner(&ids, &[], &[], true), ids);
        let ordre = vec!["c".to_string(), "a".to_string(), "zz".to_string()];
        assert_eq!(ordonner(&ids, &ordre, &[], true), vec!["c", "a", "b", "d"]);
        assert_eq!(ordonner(&ids, &ordre, &["a".to_string()], true), vec!["c", "b", "d"]);
        assert_eq!(ordonner(&ids, &ordre, &["a".to_string()], false), vec!["c", "a", "b", "d"], "sans filtre, le masqué reste");
        let mut o = ids.clone();
        deplacer(&mut o, "c", -1);
        assert_eq!(o, vec!["a", "c", "b", "d"]);
        deplacer(&mut o, "a", -1);
        assert_eq!(o[0], "a", "borne haute");
        deplacer(&mut o, "d", 5);
        assert_eq!(o[3], "d", "borne basse");
        let mut mq = vec![];
        basculer_masque(&mut mq, "b");
        assert_eq!(mq, vec!["b"]);
        basculer_masque(&mut mq, "b");
        assert!(mq.is_empty());
    }
    #[test]
    fn courriel_masque() {
        assert_eq!(masquer_email("jean.dupont@exemple.fr"), "j•••@e•••.fr");
        assert_eq!(masquer_email("pas un courriel"), "pas un courriel");
        assert_eq!(masquer_email("@x.fr"), "@x.fr");
    }
    #[test]
    fn ids_de_zones_distincts() {
        let liens = [L_QUITTER, L_SERVEUR, L_AFFICHAGE, L_FOURNISSEURS, L_DEPOT, L_SOURCE, L_ETAT, L_CODEXBAR, L_COPIER_JSON, L_EXPORTER_JSON, L_PARTAGER, L_ACTUALISER, L_JOURNAL, L_ESSAI_NOTIF, L_NOTES];
        let set: std::collections::HashSet<_> = liens.iter().collect();
        assert_eq!(set.len(), liens.len());
        assert!(liens.iter().all(|l| *l < L_PROV_HAUT));
        const { assert!(L_PROV_HAUT + 100 <= L_PROV_BAS && L_PROV_BAS + 100 <= L_PROV_OUVRIR) };
    }
}
