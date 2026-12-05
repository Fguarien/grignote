//! Barre des menus façon CodexBar : NSStatusItem à icône de deux jauges, NSMenu dont le haut est
//! fait de vues dessinées à la main (grille d'onglets, carte du fournisseur choisi, Coût avec
//! sous-menu d'historique) suivies de lignes natives (tableau de bord, page d'état, réglages…) ;
//! fenêtre Réglages en vue dessinée à la main. Données : `GET /api/barre` de Grignote par `curl`,
//! hors du fil principal ; relais Claude (trousseau → Grignote) dans `relais.rs`.
//! Design inspiré de CodexBar (Peter Steinberger, MIT).
use crate::carte::{self, Donnees, Zone};
use crate::dessin;
use crate::objc::*;
use crate::alertes;
use crate::fenetre;
use crate::reglages::{self, Magasin, Valeurs, Volet};
use serde_json::Value;
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};


struct Etat {
    donnees: Option<Donnees>,
    erreur: Option<String>,
    item: usize,
    menu: usize,
    ctl: usize,
    fenetre: usize,
    fenetre_vue: usize,
    it_corps: usize,
    v_corps: usize,
    it_cout: usize,
    v_cout: usize,
    it_refresh: usize,
    h_corps: f64,
    sonde: usize,
    volet: Volet,
    hist: Vec<Volet>,
    hist_i: usize,
    recherche: String,
    barre_cachee: bool,
    champ_hex: usize,
    jour: Option<usize>,
    accent_id: String,
    defil: f64,
    defil_barre: f64,
    defil_max: f64,
    barre_max: f64,
    champ: usize,
    dernier_menu: i64,
    statuts: Vec<String>,
    it_statut: usize,
    dernier_statut: i64,
    dernier_releve: i64,
    en_cours: bool,
}
static ETAT: Mutex<Etat> =
    Mutex::new(Etat { donnees: None, erreur: None, item: 0, menu: 0, ctl: 0, fenetre: 0, fenetre_vue: 0, it_corps: 0, v_corps: 0, it_cout: 0, v_cout: 0, it_refresh: 0, h_corps: 0.0, sonde: 0, volet: Volet::Reglage(0), hist: Vec::new(), hist_i: 0, recherche: String::new(), barre_cachee: false, champ_hex: 0, jour: None, accent_id: String::new(), defil: 0.0, defil_barre: 0.0, defil_max: 0.0, barre_max: 0.0, champ: 0, dernier_menu: 0, statuts: Vec::new(), it_statut: 0, dernier_statut: 0, dernier_releve: 0, en_cours: false });

pub fn maintenant() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// `curl` sur l'API de Grignote (le Mac est la seule machine admise par le filtre Caddy).
pub fn telecharger() -> Result<Donnees, String> {
    let url = crate::config::serveur()?;
    let fuseau = vals().texte("fuseau_stats");
    let appel = |u: &str| std::process::Command::new("curl").args(["-sS", "-f", "-m", "20", u]).output().map_err(|e| format!("curl : {e}"));
    let mut o = appel(&crate::effets::url_barre(&url, &fuseau))?;
    if !o.status.success() && crate::effets::fuseau_choisi(&fuseau) != crate::effets::FUSEAU_DEFAUT {
        // 400 (fuseau refusé) ou panne : retour au fuseau par défaut, réglage remis à zéro.
        crate::relais::journal(&format!("fuseau {fuseau} refusé : retour à {}", crate::effets::FUSEAU_DEFAUT));
        Defauts.ecrire("fuseau_stats", "");
        o = appel(&crate::effets::url_barre(&url, ""))?;
    }
    if !o.status.success() {
        let e = String::from_utf8_lossy(&o.stderr).trim().to_string();
        return Err(if e.is_empty() { "Grignote injoignable".into() } else { e });
    }
    analyse(&o.stdout)
}

pub fn analyse(brut: &[u8]) -> Result<Donnees, String> {
    let v: Value = serde_json::from_slice(brut).map_err(|e| format!("réponse illisible : {e}"))?;
    if !v["fournisseurs"].is_array() {
        return Err("réponse sans fournisseurs".into());
    }
    Ok(carte::analyser(&v))
}

fn defaults() -> Id {
    m0(cls("NSUserDefaults"), "standardUserDefaults")
}
fn fournisseur_choisi() -> String {
    to_string(m1(defaults(), "stringForKey:", nss("fournisseur")))
}
fn actualisation() -> bool {
    ETAT.lock().unwrap().en_cours
}

fn rafraichir() {
    {
        let mut s = ETAT.lock().unwrap();
        if s.en_cours {
            return;
        }
        s.en_cours = true;
    }
    reconstruire();
    std::thread::spawn(|| {
        let r = telecharger();
        on_main(Box::new(move || {
            let ok = r.is_ok();
            match &r {
                Ok(d) => crate::relais::journal(&format!("relevé du menu : {} fournisseur(s)", d.fournisseurs.len())),
                Err(e) => crate::relais::journal(&format!("relevé du menu : échec : {e}")),
            }
            {
                let mut s = ETAT.lock().unwrap();
                match r {
                    Ok(d) => {
                        s.donnees = Some(d);
                        s.erreur = None;
                    }
                    Err(e) => s.erreur = Some(e),
                }
                s.en_cours = false;
                s.dernier_releve = maintenant();
            }
            appliquer_config(); // le taux de change vient des données
            if ok {
                let d = ETAT.lock().unwrap().donnees.clone();
                if let Some(d) = d {
                    emettre_alertes(&d);
                }
            }
            reconstruire();
        }));
    });
}

/// Ligne native du menu : titre, symbole SF, action, raccourci, grisée ou non.
fn ligne(menu: Id, titre: &str, symbole: Option<&str>, action: &str, touche: &str, active: bool) {
    let ctl = ETAT.lock().unwrap().ctl as Id;
    let it = send!(Id, m0(cls("NSMenuItem"), "alloc"), "initWithTitle:action:keyEquivalent:", Id: nss(titre), Sel: sel(action), Id: nss(touche));
    m1(it, "setTarget:", ctl);
    send!((), it, "setEnabled:", bool: active);
    if let Some(s) = symbole {
        let img = send!(Id, cls("NSImage"), "imageWithSystemSymbolName:accessibilityDescription:", Id: nss(s), Id: NIL);
        if !img.is_null() {
            m1(it, "setImage:", img);
        }
    }
    m1(menu, "addItem:", it);
}
fn separateur(menu: Id) {
    m1(menu, "addItem:", m0(cls("NSMenuItem"), "separatorItem"));
}
/// Élément de menu à vue dessinée : rend (élément, vue) pour pouvoir remplacer le contenu en place.
fn ligne_vue(menu: Id, vue: carte::Vue) -> (Id, Id) {
    let v = dessin::creer_vue_menu(vue, carte::LARGEUR);
    let it = alloc_init("NSMenuItem");
    m1(it, "setView:", v);
    m1(menu, "addItem:", it);
    (it, v)
}

/// Structure du menu, posée UNE fois : [corps = onglets + carte] [Coût + sous-menu] [pied natif].
/// Ensuite tout changement (onglet, données, préférences) remplace le contenu des vues en place :
/// pas de nouveau NSMenu, pas de fermeture-réouverture, pas de réseau (comme CodexBar).
/// Contenu d'un menu de barre : ses vues et ses lignes natives.
struct Corps {
    menu: Id,
    it_corps: Id,
    v_corps: Id,
    it_cout: Id,
    v_cout: Id,
    it_refresh: Id,
    it_statut: Id,
}

fn fabrique_menu() -> Corps {
    let menu = alloc_init("NSMenu");
    send!((), menu, "setAutoenablesItems:", bool: false);
    m1(menu, "setDelegate:", ETAT.lock().unwrap().ctl as Id);
    let (it_corps, v_corps) = ligne_vue(menu, carte::carte_vide("Relevé en cours…"));
    let (it_cout, v_cout) = ligne_vue(menu, carte::carte_vide(""));
    send!((), it_cout, "setHidden:", bool: true);
    ligne(menu, "", None, "etat:", "", true);
    let it_statut = send!(Id, menu, "itemAtIndex:", isize: menu_nombre(menu) - 1);
    send!((), it_statut, "setHidden:", bool: true);
    let l = lang();
    let actions = ["ouvrir:", "etat:", "actualiser:", "reglages:", "apropos:", "quitter:"];
    let mut k = 0;
    let mut it_refresh = NIL;
    for (g, groupe) in carte::lignes_pied(env!("CARGO_PKG_VERSION"), false).iter().enumerate() {
        if g > 0 {
            separateur(menu);
        }
        for (ic, titre, raccourci, grise) in groupe {
            let touche = raccourci.trim_start_matches('⌘').to_lowercase();
            ligne(menu, &pied(titre, l), *ic, actions[k], &touche, !grise);
            if actions[k] == "actualiser:" {
                it_refresh = send!(Id, menu, "itemAtIndex:", isize: menu_nombre(menu) - 1);
            }
            k += 1;
        }
    }
    Corps { menu, it_corps, v_corps, it_cout, v_cout, it_refresh, it_statut }
}

fn construire() {
    let item = ETAT.lock().unwrap().item as Id;
    let c = fabrique_menu();
    m1(item, "setMenu:", c.menu);
    let mut s = ETAT.lock().unwrap();
    s.menu = c.menu as usize;
    s.it_corps = c.it_corps as usize;
    s.v_corps = c.v_corps as usize;
    s.it_cout = c.it_cout as usize;
    s.v_cout = c.v_cout as usize;
    s.it_refresh = c.it_refresh as usize;
    s.it_statut = c.it_statut as usize;
}

/// Titre d'une ligne du pied de menu dans la langue choisie (le français est celui de `carte`).
fn pied(titre: &str, l: reglages::Lang) -> String {
    if l == reglages::Lang::Fr {
        return titre.to_string();
    }
    match titre {
        "Tableau de bord" => "Dashboard".into(),
        "Page d'état" => "Status page".into(),
        "Actualiser" => "Refresh".into(),
        "Réglages…" => "Settings…".into(),
        "Quitter" => "Quit".into(),
        t if t.starts_with("À propos de") => t.replacen("À propos de", "About", 1),
        t => t.to_string(),
    }
}

fn menu_nombre(menu: Id) -> isize {
    send!(isize, menu, "numberOfItems")
}

/// Recalcule le contenu des vues à partir des données en mémoire et le remplace en place.
fn maj_vues() {
    let t0 = std::time::Instant::now();
    let (donnees, erreur, item, it_corps, v_corps, it_cout, v_cout, it_refresh, h_avant) = {
        let s = ETAT.lock().unwrap();
        (s.donnees.clone(), s.erreur.clone(), s.item as Id, s.it_corps as Id, s.v_corps as Id, s.it_cout as Id, s.v_cout as Id, s.it_refresh as Id, s.h_corps)
    };
    let now = maintenant();
    let v = vals();
    let cfg = carte::config();
    let en_cours = actualisation();
    let mut icone = carte::icone_barre(None, None, true);
    let mut bulle = "Grignote".to_string();
    let mut tint: Option<carte::Coul> = None;
    let mut bande_barre: Option<(bool, String, Option<bool>)> = None;
    let (vue, fiche_cout, h) = match &donnees {
        Some(d) => {
            let vis = carte::visibles(d);
            let choisi = fournisseur_choisi();
            // 0 = Aperçu (par défaut, comme CodexBar), i + 1 = fournisseur i.
            let sel = vis.iter().position(|p| p.id == choisi).map(|i| i + 1).unwrap_or(0);
            let source = if v.texte("source_icone") == "selection" { vis.iter().find(|p| p.id == choisi).copied().or_else(|| carte::pour_icone(&vis)) } else { carte::pour_icone(&vis) };
            if let Some(p) = source {
                let fens: Vec<String> = p.fenetres.iter().map(|w| w.libelle.clone()).collect();
                let (h, b) = carte::voies_avec(p, reglages::metrique_index(&v.liste("metrique_fenetre"), &p.id, &fens));
                let utilise = v.bool("icone_utilise");
                let inv = |x: Option<f64>| if utilise { x.map(|v| 100.0 - v) } else { x };
                icone = carte::icone_barre(inv(h), inv(b), d.fraiche);
                tint = Some(carte::teinte(p));
                bulle = format!("Grignote — {} : {} restant", p.nom, h.map(carte::pct).unwrap_or_default());
            }
            bande_barre = bande_pour(d, &v);
            let _ = &cfg;
            let (vue, fiche) = carte::contenu(&vis, d, sel, now, en_cours);
            let h = vue.h;
            let cout = fiche.map(|p| (carte::cout_avec(p, Some(d)), carte::historique(Some(p), d)));
            (vue, cout, h)
        }
        None => {
            let vue = carte::carte_vide(erreur.as_deref().unwrap_or("Relevé en cours…"));
            let h = vue.h;
            (vue, None, h)
        }
    };
    dessin::remplacer(v_corps, vue);
    if (h - h_avant).abs() > 0.01 {
        m1(it_corps, "setView:", v_corps); // le menu relit la hauteur de la vue
    }
    let (cout_visible, cout_sous_menu) = crate::effets::plan_cout(cfg.cout, cfg.cout_sous_menu, fiche_cout.is_some());
    match fiche_cout.filter(|_| cout_visible) {
        Some((c, histo)) => {
            dessin::remplacer(v_cout, c);
            send!((), it_cout, "setHidden:", bool: false);
            if cout_sous_menu {
                let sous = alloc_init("NSMenu");
                ligne_vue(sous, histo);
                m1(it_cout, "setSubmenu:", sous);
            } else {
                m1(it_cout, "setSubmenu:", NIL);
            }
        }
        None => send!((), it_cout, "setHidden:", bool: true),
    }
    if !it_refresh.is_null() {
        send!((), it_refresh, "setEnabled:", bool: !en_cours);
    }
    let statuts = ETAT.lock().unwrap().statuts.clone();
    let it_statut = ETAT.lock().unwrap().it_statut as Id;
    if !it_statut.is_null() {
        send!((), it_statut, "setHidden:", bool: statuts.is_empty());
        if !statuts.is_empty() {
            m1(it_statut, "setTitle:", nss(&format!("⚠ {}", statuts.join(" · "))));
            bulle = format!("{bulle}\n⚠ {}", statuts.join("\n⚠ "));
        }
    }
    habiller_bouton(item, icone, tint, &bulle, bande_barre.as_ref(), &v);
    synchroniser_items(donnees.as_ref(), &v, now, en_cours);
    ETAT.lock().unwrap().h_corps = h;
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    if ms > 8.0 || std::env::var("GRIGNOTE_AUTOTEST").is_ok() {
        crate::relais::journal(&format!("maj_vues : {ms:.1} ms (lent)"));
    }
}

/// Une icône de barre par fournisseur (mode « Fusionner les icônes » désactivé).
struct Extra {
    id: String,
    item: usize,
    it_corps: usize,
    v_corps: usize,
    it_cout: usize,
    v_cout: usize,
}
static EXTRAS: Mutex<Vec<Extra>> = Mutex::new(Vec::new());

/// Ajuste les NSStatusItem au plan (`effets::plan_items`) : l'icône unique quand les icônes sont
/// fusionnées, sinon une icône par fournisseur activé, chacune avec son menu (la carte du fournisseur,
/// sans sélecteur) ; puis rafraîchit leur contenu.
fn synchroniser_items(d: Option<&carte::Donnees>, v: &Valeurs, now: i64, en_cours: bool) {
    let Some(d) = d else { return };
    let vis = carte::visibles(d);
    let actifs: Vec<String> = vis.iter().map(|p| p.id.clone()).collect();
    let plan = crate::effets::plan_items(v.bool("fusionner_icones"), &actifs);
    let fusion = plan.len() == 1 && plan[0].is_none();
    {
        static DERNIER: Mutex<String> = Mutex::new(String::new());
        let decrit = format!("{} item(s) : {}", plan.len(), plan.iter().map(|x| x.clone().unwrap_or_else(|| "fusionnée".into())).collect::<Vec<_>>().join(","));
        let mut d = DERNIER.lock().unwrap();
        if *d != decrit {
            crate::relais::journal(&format!("icônes de barre : plan {decrit}"));
            *d = decrit;
        }
    }
    let principal = ETAT.lock().unwrap().item as Id;
    send!((), principal, "setVisible:", bool: fusion);
    let mut extras = EXTRAS.lock().unwrap();
    extras.retain(|e| {
        let garde = plan.iter().any(|x| x.as_deref() == Some(e.id.as_str()));
        if !garde {
            let bar = m0(cls("NSStatusBar"), "systemStatusBar");
            m1(bar, "removeStatusItem:", e.item as Id);
        }
        garde
    });
    for id in plan.iter().flatten() {
        if extras.iter().any(|e| &e.id == id) {
            continue;
        }
        let bar = m0(cls("NSStatusBar"), "systemStatusBar");
        let item = send!(Id, bar, "statusItemWithLength:", f64: -1.0);
        let _: Id = m0(item, "retain");
        let c = fabrique_menu();
        m1(item, "setMenu:", c.menu);
        crate::relais::journal(&format!("icône de barre : NSStatusItem créé pour {id}"));
        extras.push(Extra { id: id.clone(), item: item as usize, it_corps: c.it_corps as usize, v_corps: c.v_corps as usize, it_cout: c.it_cout as usize, v_cout: c.v_cout as usize });
    }
    let cfg = carte::config();
    for e in extras.iter() {
        let Some(p) = vis.iter().find(|p| p.id == e.id).copied() else { continue };
        let vue = carte::carte(p, d, now, en_cours);
        dessin::remplacer(e.v_corps as Id, vue);
        m1(e.it_corps as Id, "setView:", e.v_corps as Id);
        let (visible, sous_menu) = crate::effets::plan_cout(cfg.cout, cfg.cout_sous_menu, true);
        if visible {
            dessin::remplacer(e.v_cout as Id, carte::cout_avec(p, Some(d)));
            send!((), e.it_cout as Id, "setHidden:", bool: false);
            if sous_menu {
                let sous = alloc_init("NSMenu");
                ligne_vue(sous, carte::historique(Some(p), d));
                m1(e.it_cout as Id, "setSubmenu:", sous);
            } else {
                m1(e.it_cout as Id, "setSubmenu:", NIL);
            }
        } else {
            send!((), e.it_cout as Id, "setHidden:", bool: true);
        }
        let fens: Vec<String> = p.fenetres.iter().map(|w| w.libelle.clone()).collect();
        let (h, b) = carte::voies_avec(p, reglages::metrique_index(&v.liste("metrique_fenetre"), &p.id, &fens));
        let inv = |x: Option<f64>| if v.bool("icone_utilise") { x.map(|y| 100.0 - y) } else { x };
        let icone = carte::icone_barre(inv(h), inv(b), d.fraiche);
        let bande = bande_de(p, v);
        let bulle = format!("Grignote — {} : {} restant", p.nom, h.map(carte::pct).unwrap_or_default());
        habiller_bouton(e.item as Id, icone, Some(carte::teinte(p)), &bulle, Some(&bande), v);
    }
}

/// Icône, titre et bulle du bouton d'un NSStatusItem (le même rendu pour l'icône unique et pour
/// chaque icône par fournisseur).
fn habiller_bouton(item: Id, icone: carte::Vue, tint: Option<carte::Coul>, bulle: &str, bande_barre: Option<&(bool, String, Option<bool>)>, v: &Valeurs) {
    let bouton = m0(item, "button");
    let plan_b = crate::effets::plan_barre(v, bande_barre, tint.is_some());
    let nom_apparence = to_string(m0(m0(bouton, "effectiveAppearance"), "name"));
    let barre_sombre = Some(nom_apparence.contains("Dark"));
    let icone = carte::icone_teinte(icone, if plan_b.colore { tint } else { None }, plan_b.contraste, barre_sombre);
    let colore = plan_b.colore && tint.is_some();
    m1(bouton, "setImage:", if colore { dessin::icone_barre_couleur(&icone) } else { dessin::icone_barre(&icone) });
    // Style « Icône et pourcentage » : la bande de jetons s'écrit à côté (ou à la place) de l'icône.
    let (position, titre, couleur_rythme) = (plan_b.position, plan_b.titre.clone(), plan_b.couleur_rythme);
    send!((), bouton, "setImagePosition:", isize: position);
    if titre.is_empty() {
        m1(bouton, "setTitle:", nss(""));
    } else {
        // Titre en NSAttributedString : corps (Taille), chiffres à chasse fixe, couleur de rythme.
        let attrs = alloc_init("NSMutableDictionary");
        let police = if plan_b.chiffres_mono {
            send!(Id, cls("NSFont"), "monospacedDigitSystemFontOfSize:weight:", f64: plan_b.taille, f64: 0.0)
        } else {
            send!(Id, cls("NSFont"), "systemFontOfSize:", f64: plan_b.taille)
        };
        send!((), attrs, "setObject:forKey:", Id: police, Id: nss("NSFont"));
        if let Some(deficit) = couleur_rythme {
            let couleur = m0(cls("NSColor"), if deficit { "systemRedColor" } else { "systemGreenColor" });
            send!((), attrs, "setObject:forKey:", Id: couleur, Id: nss("NSColor"));
        }
        let at = send!(Id, m0(cls("NSAttributedString"), "alloc"), "initWithString:attributes:", Id: nss(&titre), Id: attrs);
        m1(bouton, "setAttributedTitle:", at);
    }
    m1(bouton, "setToolTip:", nss(bulle));
}

fn reconstruire() {
    if ETAT.lock().unwrap().menu == 0 {
        construire();
    }
    maj_vues();
}

// ───────────────────────────── réglages (NSUserDefaults) ─────────────────────────────

/// NSUserDefaults en magasin clé/valeur texte (les anciens réglages booléens s'y lisent « 1 »/« 0 »).
struct Defauts;
impl Magasin for Defauts {
    fn lire(&self, cle: &str) -> Option<String> {
        let d = defaults();
        if m1(d, "objectForKey:", nss(cle)).is_null() {
            return None;
        }
        Some(to_string(m1(d, "stringForKey:", nss(cle))))
    }
    fn ecrire(&mut self, cle: &str, valeur: &str) {
        send!((), defaults(), "setObject:forKey:", Id: nss(valeur), Id: nss(cle));
    }
}
fn vals() -> Valeurs {
    Valeurs::charge(&Defauts)
}
fn systeme_fr() -> bool {
    let langs = m0(cls("NSLocale"), "preferredLanguages");
    if send!(usize, langs, "count") == 0 {
        return false;
    }
    to_string(send!(Id, langs, "objectAtIndex:", usize: 0)).starts_with("fr")
}
fn lang() -> reglages::Lang {
    vals().langue(systeme_fr())
}
fn systeme_faible_conso() -> bool {
    send!(bool, m0(cls("NSProcessInfo"), "processInfo"), "isLowPowerModeEnabled")
}

/// Instantané des réglages qui changent le contenu du menu (lu par `carte`).
fn appliquer_config() {
    let v = vals();
    let taux = ETAT.lock().unwrap().donnees.as_ref().map(|d| d.usd_par_eur).filter(|t| *t > 0.0).unwrap_or(1.0);
    carte::poser_config(carte::config_depuis(&v, taux, send!(isize, m0(cls("NSTimeZone"), "localTimeZone"), "secondsFromGMT") as i64));
}

// ───────────────────────────── fenêtre Réglages ─────────────────────────────

fn provs() -> Vec<reglages::Prov> {
    let d = ETAT.lock().unwrap().donnees.clone();
    carte::provs_reglages(d.as_ref(), &carte::config(), maintenant())
}

/// Construit le contexte courant et rend la fenêtre.
fn rendre_reglages(dessiner_recherche: bool) -> fenetre::Rendu {
    let v = vals();
    let ps = provs();
    let (volet, rech, defil, defil_barre, reculer, avancer, bvis, jour) = {
        let s = ETAT.lock().unwrap();
        (s.volet, s.recherche.clone(), s.defil, s.defil_barre, s.hist_i > 0, s.hist_i + 1 < s.hist.len(), !s.barre_cachee, s.jour)
    };
    let tableau = ETAT.lock().unwrap().donnees.as_ref().and_then(|d| crate::tableau::tableau(d, &v.texte("depenses_periode"), &v.liste("cout_exclus")));
    let donnees_usage = ETAT.lock().unwrap().donnees.as_ref().and_then(|d| d.usage.clone());
    let brut = crate::relais::DERNIER.lock().unwrap().clone();
    let relais = if brut.is_empty() { brut } else { crate::erreurs::nettoyer(&brut, v.langue(systeme_fr()) == reglages::Lang::Fr) };
    let (jours, sources, jeton) = {
        let s = ETAT.lock().unwrap();
        let exclus = v.liste("cout_exclus");
        match &s.donnees {
            Some(d) => {
                let sources: Vec<(String, String)> = carte::tous(d).iter().filter(|p| p.aujourdhui + p.j30 > 0.0).map(|p| (p.id.clone(), p.nom.clone())).collect();
                (carte::jours_depenses(d, &exclus), sources, apercu_bande(d, &v))
            }
            None => (vec![], vec![], String::new()),
        }
    };
    let cx = reglages::Ctx {
        lang: v.langue(systeme_fr()),
        v: &v,
        provs: &ps,
        volet,
        recherche: &rech,
        defil,
        defil_barre,
        demarrage: crate::bundle::demarrage_actif(),
        relais: &relais,
        version: env!("CARGO_PKG_VERSION"),
        build: env!("CARGO_PKG_VERSION"),
        peut_reculer: reculer,
        peut_avancer: avancer,
        barre_visible: bvis,
        tableau: tableau.as_ref(),
        usage: donnees_usage.as_ref(),
        jour,
        jours: &jours,
        jeton_apercu: &jeton,
        sources: &sources,
        dessiner_recherche,
    };
    let r = fenetre::rendre(&cx);
    let mut s = ETAT.lock().unwrap();
    s.defil_max = r.defil_max;
    s.barre_max = r.barre_max;
    r
}

/// Texte de la bande pour le fournisseur choisi (aperçu des Réglages, texte de la barre).
fn bande_pour(d: &carte::Donnees, v: &Valeurs) -> Option<(bool, String, Option<bool>)> {
    let vis = carte::visibles(d);
    let choisi = fournisseur_choisi();
    let source = if v.texte("source_icone") == "selection" { vis.iter().find(|p| p.id == choisi).copied().or_else(|| carte::pour_icone(&vis)) } else { carte::pour_icone(&vis) };
    let voulu = v.texte("barre_fournisseur");
    let p = vis.iter().find(|p| p.id == voulu).copied().or(source)?;
    Some(bande_de(p, v))
}

/// Bande de la barre d'un fournisseur donné : (icône dans la bande ?, texte, déficit ?).
fn bande_de(p: &carte::Fournisseur, v: &Valeurs) -> (bool, String, Option<bool>) {
    let cx = reglages::ContexteBande { utilise: v.bool("icone_utilise"), rythme_signe_deficit: v.texte("signe_rythme") == "deficit", now: maintenant(), cout_fenetre: p.j30, libelles: v.bool("barre_libelles"), serre: v.texte("barre_espace") == "serre", fr: v.langue(systeme_fr()) == reglages::Lang::Fr, conditionnels: reglages::conditionnels(v), metrique: reglages::metrique_index(&v.liste("metrique_fenetre"), &p.id, &p.fenetres.iter().map(|w| w.libelle.clone()).collect::<Vec<_>>()) };
    let (icone, texte) = reglages::bande_texte(&reglages::bande_pour(v, &p.id), p, &cx);
    let deficit = p.fenetres.first().and_then(|w| w.ecart).map(|e| e > 0.0);
    (icone, texte, deficit)
}
fn apercu_bande(d: &carte::Donnees, v: &Valeurs) -> String {
    bande_pour(d, v).map(|(icone, t, _)| format!("{}{}", if icone { "◼ " } else { "" }, t)).unwrap_or_default()
}

/// Ouvre (ou ramène) la fenêtre Réglages.
fn ouvrir_reglages() {
    let app = m0(cls("NSApplication"), "sharedApplication");
    send!((), app, "activateIgnoringOtherApps:", bool: true);
    let existante = ETAT.lock().unwrap().fenetre as Id;
    if !existante.is_null() {
        redessiner_reglages();
        send!((), existante, "makeKeyAndOrderFront:", Id: NIL);
        return;
    }
    {
        let mut s = ETAT.lock().unwrap();
        if s.hist.is_empty() {
            s.hist.push(Volet::Reglage(0));
        }
    }
    let vue = dessin::creer_vue(rendre_reglages(false).vue, reglages::LARGEUR, Some(carte::c(carte::Base::Fenetre)));
    let f = send!(Id, m0(cls("NSWindow"), "alloc"), "initWithContentRect:styleMask:backing:defer:",
        NSRect: rect(0.0, 0.0, reglages::LARGEUR, reglages::HAUTEUR), usize: 7, usize: 2, bool: false);
    send!((), f, "setReleasedWhenClosed:", bool: false);
    m1(f, "setTitle:", nss(&reglages::t("Settings", lang())));
    m1(f, "setContentView:", vue);
    // Champ de recherche natif, transparent, posé sur la zone dessinée.
    let ctl = ETAT.lock().unwrap().ctl as Id;
    let champ = send!(Id, m0(cls("NSTextField"), "alloc"), "initWithFrame:", NSRect: rect(fenetre::RECH.x + 28.0, fenetre::RECH.y + 3.0, fenetre::RECH.w - 34.0, 20.0));
    send!((), champ, "setBordered:", bool: false);
    send!((), champ, "setDrawsBackground:", bool: false);
    send!((), champ, "setFocusRingType:", isize: 1);
    m1(champ, "setFont:", send!(Id, cls("NSFont"), "systemFontOfSize:", f64: 13.0));
    m1(champ, "setDelegate:", ctl);
    m1(vue, "addSubview:", champ);
    // Champ hexadécimal de la couleur d'accent (volet fournisseur), posé par `placer_champ_hex`.
    let hex = send!(Id, m0(cls("NSTextField"), "alloc"), "initWithFrame:", NSRect: rect(0.0, 0.0, 80.0, 20.0));
    send!((), hex, "setBordered:", bool: false);
    send!((), hex, "setDrawsBackground:", bool: false);
    send!((), hex, "setFocusRingType:", isize: 1);
    m1(hex, "setFont:", send!(Id, cls("NSFont"), "monospacedSystemFontOfSize:weight:", f64: 13.0, f64: 0.0));
    m1(hex, "setDelegate:", ctl);
    send!((), hex, "setHidden:", bool: true);
    m1(vue, "addSubview:", hex);
    ETAT.lock().unwrap().champ_hex = hex as usize;
    m0(f, "center");
    send!((), f, "makeKeyAndOrderFront:", Id: NIL);
    let mut s = ETAT.lock().unwrap();
    s.fenetre = f as usize;
    s.fenetre_vue = vue as usize;
    s.champ = champ as usize;
    send!((), champ, "setHidden:", bool: s.barre_cachee);
}

fn tableau_courant() -> Option<crate::tableau::Tableau> {
    let v = vals();
    ETAT.lock().unwrap().donnees.as_ref().and_then(|d| crate::tableau::tableau(d, &v.texte("depenses_periode"), &v.liste("cout_exclus")))
}

fn redessiner_reglages() {
    let v = ETAT.lock().unwrap().fenetre_vue as Id;
    if !v.is_null() {
        let r = rendre_reglages(false);
        dessin::remplacer(v, r.vue);
        placer_champ_hex(r.champ_hex);
    }
}

/// Champ hexadécimal natif de la couleur d'accent : posé sur son cadre dessiné, caché hors du volet fournisseur.
fn placer_champ_hex(cadre: Option<carte::R>) {
    let (champ, volet) = {
        let s = ETAT.lock().unwrap();
        (s.champ_hex as Id, s.volet)
    };
    if champ.is_null() {
        return;
    }
    let (Some(q), Volet::Fournisseur(i)) = (cadre, volet) else {
        send!((), champ, "setHidden:", bool: true);
        return;
    };
    send!((), champ, "setFrame:", NSRect: rect(q.x + 6.0, q.y + 3.0, q.w - 12.0, 20.0));
    send!((), champ, "setHidden:", bool: false);
    if m0(champ, "currentEditor").is_null() {
        if let Some(p) = provs().get(i as usize) {
            send!((), champ, "setStringValue:", Id: nss(&p.accent));
        }
    }
}

/// Fin de saisie du champ hexadécimal : valide, applique, sinon rétablit la valeur affichée.
extern "C" fn fin_edition(_: Id, _: Sel, notif: Id) {
    let champ = m0(notif, "object");
    if champ as usize != ETAT.lock().unwrap().champ_hex {
        return;
    }
    let texte = to_string(m0(champ, "stringValue"));
    let Volet::Fournisseur(i) = ETAT.lock().unwrap().volet else { return };
    let Some(p) = provs().get(i as usize).map(|p| p.id.clone()) else { return };
    match reglages::normaliser_hex(&texte) {
        Some(h) => poser_accent(&p, Some(&h)),
        None => redessiner_reglages(),
    }
}
fn poser_accent(id: &str, hex: Option<&str>) {
    let mut l = vals().liste("accents_locaux");
    reglages::poser_accent(&mut l, id, hex);
    liste_ecrire("accents_locaux", &l);
}
/// Pastille : ouvre le sélecteur de couleur du système, qui renvoie par `couleurChoisie:`.
fn ouvrir_selecteur(id: &str, hex: &str) {
    let ctl = ETAT.lock().unwrap().ctl as Id;
    ETAT.lock().unwrap().accent_id = id.to_string();
    let panel = m0(cls("NSColorPanel"), "sharedColorPanel");
    if let Some(k) = carte::hex_coul(hex) {
        if let carte::Base::Rgb(r, g, b) = k.base {
            let col = send!(Id, cls("NSColor"), "colorWithSRGBRed:green:blue:alpha:", f64: r, f64: g, f64: b, f64: 1.0);
            m1(panel, "setColor:", col);
        }
    }
    m1(panel, "setTarget:", ctl);
    let _ = send!(Id, panel, "setAction:", Sel: sel("couleurChoisie:"));
    send!((), panel, "setContinuous:", bool: true);
    send!((), panel, "setShowsAlpha:", bool: false);
    send!((), panel, "makeKeyAndOrderFront:", Id: NIL);
}
extern "C" fn couleur_choisie(_: Id, _: Sel, sender: Id) {
    let col = m0(sender, "color");
    let srgb = m1(col, "colorUsingColorSpace:", m0(cls("NSColorSpace"), "sRGBColorSpace"));
    if srgb.is_null() {
        return;
    }
    let (r, g, b) = (send!(f64, srgb, "redComponent"), send!(f64, srgb, "greenComponent"), send!(f64, srgb, "blueComponent"));
    let hex = carte::hex_de(carte::c(carte::Base::Rgb(r, g, b)));
    let id = ETAT.lock().unwrap().accent_id.clone();
    if !id.is_empty() {
        poser_accent(&id, Some(&hex));
    }
}
/// `p:fenêtre:0|1:valeur` : seuil propre d'une fenêtre (menu local des valeurs).
fn poser_alerte_val(arg: &str) {
    let parts: Vec<&str> = arg.split(':').collect();
    let [p, w, quel, val] = parts[..] else { return };
    let (Ok(p), Ok(w), Ok(quel), Ok(val)) = (p.parse::<usize>(), w.parse::<usize>(), quel.parse::<u8>(), val.parse::<f64>()) else { return };
    let ps = provs();
    let Some(prov) = ps.get(p) else { return };
    let Some((nom, mode)) = prov.fenetres.get(w) else { return };
    let (mut a, mut k) = if let reglages::Alerte::Perso(a, k) = mode { (*a, *k) } else { (50.0, 20.0) };
    if quel == 0 {
        a = val;
        if k >= a {
            k = (a - 5.0).max(5.0);
        }
    } else {
        k = val;
        if k >= a {
            a = (k + 5.0).min(95.0);
        }
    }
    let mut l = vals().liste("alertes_fenetres");
    reglages::poser_surcharge(&mut l, &prov.id, nom, &reglages::Alerte::Perso(a, k));
    liste_ecrire("alertes_fenetres", &l);
}

/// Choix du volet (historique : retour / avance), défilement remis en haut.
fn choisir_volet(volet: Volet) {
    let mut s = ETAT.lock().unwrap();
    if s.volet == volet {
        return;
    }
    let i = s.hist_i;
    s.hist.truncate(i + 1);
    s.hist.push(volet);
    s.hist_i = s.hist.len() - 1;
    s.volet = volet;
    s.defil = 0.0;
}
fn naviguer(delta: i8) {
    let mut s = ETAT.lock().unwrap();
    let n = s.hist_i as i64 + delta as i64;
    if n >= 0 && (n as usize) < s.hist.len() {
        s.hist_i = n as usize;
        s.volet = s.hist[n as usize];
        s.defil = 0.0;
    }
}

fn defiler(x: f64, dy: f64) {
    {
        let mut s = ETAT.lock().unwrap();
        if x < reglages::BARRE && !s.barre_cachee {
            s.defil_barre = (s.defil_barre + dy).clamp(0.0, s.barre_max);
        } else {
            s.defil = (s.defil + dy).clamp(0.0, s.defil_max);
        }
    }
    redessiner_reglages();
}

extern "C" fn recherche_changee(_: Id, _: Sel, notif: Id) {
    let champ = m0(notif, "object");
    if champ as usize == ETAT.lock().unwrap().champ_hex {
        return;
    }
    let texte = to_string(m0(champ, "stringValue"));
    {
        let mut s = ETAT.lock().unwrap();
        s.recherche = texte;
        s.defil_barre = 0.0;
    }
    redessiner_reglages();
}

/// Écrit une valeur d'état hors catalogue (liste, tri…) ou du catalogue ; effets compris.
fn poser(cle: &str, valeur: &str) {
    if cle == "jour_choisi" {
        ETAT.lock().unwrap().jour = valeur.parse().ok();
        redessiner_reglages();
        return;
    }
    if cle == "alerte_val" {
        poser_alerte_val(valeur);
        return;
    }
    if matches!(cle, "ordre_local" | "annuler_ordre") {
        for (k, x) in reglages::ecritures(&vals(), cle, valeur) {
            Defauts.ecrire(&k, &x);
        }
        apres_changement("ordre_local");
        return;
    }
    const LIBRES: [&str; 16] = ["barre_fournisseur", "tri_alpha", "seulement_actifs", "ordre_local", "masques_locaux", "barre_bande", "cout_exclus", "alertes_fenetres", "accents_locaux", "fenetres_masquees", "metrique_fenetre", "conditionnels", "cond_edition", "bandes_fournisseur", "ordre_precedent", "fuseau_stats"];
    if LIBRES.contains(&cle) {
        Defauts.ecrire(cle, valeur);
    } else if !reglages::ecrire(&mut Defauts, cle, valeur) {
        crate::relais::journal(&format!("réglage refusé : {cle}={valeur}"));
        return;
    }
    apres_changement(cle);
}
fn liste_ecrire(cle: &str, l: &[String]) {
    poser(cle, &l.join(","));
}

/// Effets d'un changement : instantané `carte`, menu reconstruit, fenêtre redessinée.
fn apres_changement(cle: &str) {
    appliquer_config();
    if cle == "langue" {
        ETAT.lock().unwrap().menu = 0; // pied de menu à retraduire : nouveau NSMenu
    }
    if cle == "depenses_periode" {
        ETAT.lock().unwrap().jour = None;
    }
    if cle == "statut_fournisseurs" {
        statut_maj();
    }
    if cle == "fuseau_stats" {
        rafraichir();
    }
    on_main(Box::new(|| {
        reconstruire();
        redessiner_reglages();
    }));
}

/// Menu local d'un réglage (NSMenu à la position de la ligne) ; le choix revient par `choisirOption:`.
fn menu_local(vue: Id, zone: carte::R, items: &[(String, String, bool)]) {
    let ctl = ETAT.lock().unwrap().ctl as Id;
    let menu = alloc_init("NSMenu");
    send!((), menu, "setAutoenablesItems:", bool: false);
    let mut courant = NIL;
    for (titre, objet, actuel) in items {
        let it = send!(Id, m0(cls("NSMenuItem"), "alloc"), "initWithTitle:action:keyEquivalent:", Id: nss(titre), Sel: sel("choisirOption:"), Id: nss(""));
        m1(it, "setTarget:", ctl);
        m1(it, "setRepresentedObject:", nss(objet));
        send!((), it, "setState:", isize: if *actuel { 1 } else { 0 });
        m1(menu, "addItem:", it);
        if *actuel {
            courant = it;
        }
    }
    let pt = NSPoint { x: zone.x + zone.w - 190.0, y: zone.y + zone.h * 0.5 };
    let _: bool = send!(bool, menu, "popUpMenuPositioningItem:atLocation:inView:", Id: courant, NSPoint: pt, Id: vue);
}
extern "C" fn choisir_option(_: Id, _: Sel, sender: Id) {
    let objet = to_string(m0(sender, "representedObject"));
    if let Some((cle, val)) = objet.split_once('=') {
        poser(cle, val);
    }
}

fn clic_choix(id: u16, zone: carte::R, vue: Id) {
    let v = vals();
    if id == fenetre::CH_FOURNISSEUR {
        let actuel = v.texte("barre_fournisseur");
        let mut items = vec![(reglages::t("All providers", lang()), "barre_fournisseur=".to_string(), actuel.is_empty())];
        for p in provs().iter().filter(|p| p.actif()) {
            items.push((p.nom.clone(), format!("barre_fournisseur={}", p.id), p.id == actuel));
        }
        menu_local(vue, zone, &items);
        return;
    }
    let Some(d) = reglages::DEFS.get(id as usize) else { return };
    if let reglages::Genre::Choix(o) = d.genre {
        let l = lang();
        let actuel = v.texte(d.cle);
        let items: Vec<(String, String, bool)> = o.iter().map(|(val, k)| (reglages::t(k, l), format!("{}={}", d.cle, val), *val == actuel)).collect();
        menu_local(vue, zone, &items);
    }
}

/// Notification système (`osascript`), hors du fil principal.
fn notifier(n: &alertes::Notif, son: bool, alerte: bool) {
    let scripts = crate::effets::scripts_notification(n, son, alerte);
    std::thread::spawn(move || {
        for s in scripts {
            let _ = std::process::Command::new("osascript").args(["-e", &s]).output();
        }
    });
}
/// Notifications du tour : état précédent dans NSUserDefaults (`alertes_etat`).
fn emettre_alertes(d: &carte::Donnees) {
    let v = vals();
    let mut etat = alertes::deserialiser(&Defauts.lire("alertes_etat").unwrap_or_default());
    let evts = alertes::evenements(d, &v, &reglages::lire_surcharges(&v.liste("alertes_fenetres")), maintenant(), &mut etat, v.langue(systeme_fr()));
    Defauts.ecrire("alertes_etat", &alertes::serialiser(&etat));
    for n in &evts {
        notifier(n, v.bool("notif_son"), v.bool("notif_texte"));
        crate::relais::journal(&format!("notification : {} — {}", n.titre, n.texte));
    }
}

fn copier_texte(t: &str) {
    let pb = m0(cls("NSPasteboard"), "generalPasteboard");
    m0(pb, "clearContents");
    let _: bool = send!(bool, pb, "setString:forType:", Id: nss(t), Id: nss("public.utf8-plain-text"));
}
fn json_depenses() -> Option<String> {
    let v = vals();
    let s = ETAT.lock().unwrap();
    s.donnees.as_ref().map(|d| carte::export_json(d, &v.liste("cout_exclus"), &carte::config()))
}
fn exporter_json() {
    let Some(j) = json_depenses() else { return };
    let Ok(home) = std::env::var("HOME") else { return };
    let (a, m, jr) = date_du_jour();
    let chemin = format!("{home}/Downloads/grignote-depenses-{a:04}-{m:02}-{jr:02}.json");
    if std::fs::write(&chemin, j).is_ok() {
        let _ = std::process::Command::new("open").args(["-R", &chemin]).output();
        crate::relais::journal(&format!("export JSON : {chemin}"));
    }
}
fn date_du_jour() -> (i64, i64, i64) {
    let z = (maintenant() + carte::config().decalage).div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let jour = doy - (153 * mp + 2) / 5 + 1;
    let mois = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + if mois <= 2 { 1 } else { 0 }, mois, jour)
}

// ───────────────────────────── état des fournisseurs ─────────────────────────────

fn statut_maj() {
    if !vals().bool("statut_fournisseurs") {
        {
            let mut s = ETAT.lock().unwrap();
            s.statuts.clear();
        }
        return;
    }
    std::thread::spawn(|| {
        let r = crate::statut::releve();
        let lignes = crate::statut::incidents(&r);
        on_main(Box::new(move || {
            ETAT.lock().unwrap().statuts = lignes;
            maj_vues();
        }));
    });
}

// ───────────────────────────── clics de la fenêtre Réglages ─────────────────────────────

fn ids_ordonnes() -> Vec<String> {
    let ps = provs();
    let ids: Vec<String> = ps.iter().map(|p| p.id.clone()).collect();
    reglages::ordonner(&ids, &vals().liste("ordre_local"), &[], false)
}

fn clic_reglages(z: Zone, zone: carte::R, vue: Id) {
    let v = vals();
    match z {
        Zone::Volet(i) => choisir_volet(Volet::Reglage(i)),
        Zone::Prov(i) => choisir_volet(Volet::Fournisseur(i)),
        Zone::Nav(d) => naviguer(d),
        Zone::Choix(id) => {
            clic_choix(id, zone, vue);
            return;
        }
        Zone::Option(i, k) => {
            if let Some(d) = reglages::DEFS.get(i as usize) {
                if let reglages::Genre::Choix(o) = d.genre {
                    if let Some((val, _)) = o.get(k as usize) {
                        poser(d.cle, val);
                        return;
                    }
                }
            }
        }
        Zone::Bascule(id) => {
            let id = id as usize;
            if id >= reglages::B_FEN as usize {
                let k = id - reglages::B_FEN as usize;
                let ps = provs();
                if let Some((prov, (nom, _))) = ps.get(k / 16).and_then(|x| x.fenetres.get(k % 16).map(|f| (x, f))) {
                    let mut l = v.liste("fenetres_masquees");
                    reglages::basculer_masque(&mut l, &format!("{}|{}", prov.id, nom));
                    liste_ecrire("fenetres_masquees", &l);
                }
                return;
            }
            if id >= reglages::B_SOURCE as usize {
                let sources: Vec<String> = ETAT.lock().unwrap().donnees.as_ref().map(|d| carte::tous(d).iter().filter(|p| p.aujourdhui + p.j30 > 0.0).map(|p| p.id.clone()).collect()).unwrap_or_default();
                if let Some(pid) = sources.get(id - reglages::B_SOURCE as usize) {
                    let mut l = v.liste("cout_exclus");
                    reglages::basculer_masque(&mut l, pid);
                    liste_ecrire("cout_exclus", &l);
                    return;
                }
            } else if id >= reglages::B_PROV as usize {
                if let Some(p) = provs().get(id - reglages::B_PROV as usize) {
                    let mut l = v.liste("masques_locaux");
                    reglages::basculer_masque(&mut l, &p.id);
                    liste_ecrire("masques_locaux", &l);
                    return;
                }
            } else if let Some(d) = reglages::DEFS.get(id) {
                if d.cle == "demarrage" {
                    let voulu = !crate::bundle::demarrage_actif();
                    match crate::bundle::poser_demarrage(voulu) {
                        Ok(etat) => crate::relais::journal(&format!("lancer à l'ouverture de session : {}", if etat { "activé" } else { "désactivé" })),
                        Err(e) => crate::relais::journal(&format!("lancer à l'ouverture de session : échec ({e})")),
                    }
                } else {
                    reglages::basculer(&mut Defauts, d.cle);
                }
                apres_changement(d.cle);
                return;
            }
        }
        Zone::Jeton(n) => {
            let scope = v.texte("barre_fournisseur");
            let mut bande = reglages::bande_portee(&v, &scope);
            if n >= reglages::J_POSE {
                reglages::bande_retirer(&mut bande, (n - reglages::J_POSE) as usize);
            } else if let Some(j) = reglages::JETONS.get(n as usize) {
                reglages::bande_ajouter(&mut bande, j.0);
            }
            let (cle, val) = reglages::ecrire_bande(&v, &scope, &bande);
            poser(cle, &val);
            return;
        }
        Zone::Cond(action, i) => {
            let lib = reglages::conditionnels(&v);
            let edition = crate::conditions::Edition::depuis_texte(&v.texte("cond_edition"));
            let scope = v.texte("barre_fournisseur");
            let bande = reglages::bande_portee(&v, &scope);
            let jetons: Vec<&str> = reglages::JETONS.iter().map(|j| j.0).collect();
            let sortie = crate::conditions::clic(action, i as usize, edition.clone(), &lib, &bande, &jetons);
            if let Some(c) = &sortie.conditionnels {
                poser("conditionnels", c);
            }
            if let Some(b) = &sortie.bande {
                let (cle, val) = reglages::ecrire_bande(&v, &scope, b);
                poser(cle, &val);
            }
            if let Some(e) = &sortie.edition {
                poser("cond_edition", e);
            }
            if let (Some(d), Some(mut e)) = (sortie.dialogue, edition) {
                // Boîte de saisie (osascript) hors du fil principal ; la réponse revient par `poser`.
                std::thread::spawn(move || {
                    let (invite, defaut) = match &d {
                        crate::conditions::Dialogue::Nom(n) => (reglages::t("menu_bar_layout_conditional_name", reglages::Lang::En), n.clone()),
                        crate::conditions::Dialogue::Seuil(_, x) => ("%".to_string(), format!("{x}")),
                    };
                    let out = std::process::Command::new("/usr/bin/osascript").args(["-e", &crate::conditions::script_dialogue(&invite, &defaut)]).output();
                    if let Some(o) = out.ok().filter(|o| o.status.success()) {
                        crate::conditions::saisie(&d, &String::from_utf8_lossy(&o.stdout), &mut e);
                        crate::objc::on_main(Box::new(move || poser("cond_edition", &e.vers_texte())));
                    }
                });
            }
            return;
        }
        Zone::BandeToutes => {
            let scope = v.texte("barre_fournisseur");
            poser("bandes_fournisseur", &reglages::utiliser_toutes(&v, &scope));
            return;
        }
        Zone::BarreLaterale => {
            let cachee = {
                let mut s = ETAT.lock().unwrap();
                s.barre_cachee = !s.barre_cachee;
                s.barre_cachee
            };
            let champ = ETAT.lock().unwrap().champ as Id;
            if !champ.is_null() {
                send!((), champ, "setHidden:", bool: cachee);
            }
            redessiner_reglages();
            return;
        }
        Zone::Metrique(p, k) => {
            let ps = provs();
            if let Some(prov) = ps.get(p as usize) {
                let mut l = v.liste("metrique_fenetre");
                let nom = (k > 0).then(|| prov.fenetres.get(k as usize - 1).map(|f| f.0.clone())).flatten();
                reglages::poser_metrique(&mut l, &prov.id, nom.as_deref());
                liste_ecrire("metrique_fenetre", &l);
            }
            return;
        }
        Zone::Alerte(p, w, mode) => {
            let ps = provs();
            if let Some((prov, (nom, _))) = ps.get(p as usize).and_then(|x| x.fenetres.get(w as usize).map(|f| (x, f))) {
                let (ga, gh) = reglages::seuils(&v);
                let init = reglages::seuil_fenetre((ga, gh), &[], &prov.id, nom, w as usize).unwrap_or((50.0, 20.0));
                let m = match mode {
                    0 => reglages::Alerte::Global,
                    1 => reglages::Alerte::Perso(init.0, init.1),
                    _ => reglages::Alerte::Off,
                };
                let mut l = v.liste("alertes_fenetres");
                reglages::poser_surcharge(&mut l, &prov.id, nom, &m);
                liste_ecrire("alertes_fenetres", &l);
            }
            return;
        }
        Zone::AlerteVal(p, w, quel) => {
            let ps = provs();
            if let Some(reglages::Alerte::Perso(a, k)) = ps.get(p as usize).and_then(|x| x.fenetres.get(w as usize)).map(|f| f.1.clone()) {
                let actuel = if quel == 0 { a } else { k };
                let items: Vec<(String, String, bool)> = (1..=19).map(|n| n as f64 * 5.0).map(|n| (format!("{n} %"), format!("alerte_val={p}:{w}:{quel}:{n}"), (n - actuel).abs() < 0.5)).collect();
                menu_local(vue, carte::r(zone.x - 100.0, zone.y, zone.w, zone.h), &items);
            }
            return;
        }
        Zone::Accent(p) => {
            if let Some(prov) = provs().get(p as usize) {
                ouvrir_selecteur(&prov.id, &prov.accent);
            }
            return;
        }
        Zone::AccentRaz(p) => {
            if let Some(prov) = provs().get(p as usize) {
                poser_accent(&prov.id.clone(), None);
            }
            return;
        }
        Zone::Jour(i) => {
            let n = tableau_courant().map(|t| t.jours.len()).unwrap_or(0);
            let cur = ETAT.lock().unwrap().jour;
            ETAT.lock().unwrap().jour = crate::effets::reduire_jour(cur, n, crate::effets::EvJour::Choisir(i as usize));
            redessiner_reglages();
            return;
        }
        Zone::JourNav(d) => {
            let t = tableau_courant();
            if let Some(t) = t {
                let cur = ETAT.lock().unwrap().jour;
                ETAT.lock().unwrap().jour = crate::effets::reduire_jour(cur, t.jours.len(), crate::effets::EvJour::Voisin(d as i64));
                redessiner_reglages();
            }
            return;
        }
        Zone::JourRaz => {
            let n = tableau_courant().map(|t| t.jours.len()).unwrap_or(0);
            let cur = ETAT.lock().unwrap().jour;
            ETAT.lock().unwrap().jour = crate::effets::reduire_jour(cur, n, crate::effets::EvJour::Effacer);
            redessiner_reglages();
            return;
        }
        Zone::JourMenu => {
            if let Some(t) = tableau_courant() {
                let fr = lang() == reglages::Lang::Fr;
                let n = t.jours.len();
                let cur = ETAT.lock().unwrap().jour.unwrap_or(n.saturating_sub(1));
                let items: Vec<(String, String, bool)> = t.jours.iter().enumerate().rev().map(|(i, j)| (crate::tableau::date_courte(&j.jour, fr), format!("jour_choisi={i}"), i == cur)).collect();
                menu_local(vue, carte::r(zone.x - 40.0, zone.y, zone.w, zone.h), &items);
            }
            return;
        }
        Zone::Fuseau => {
            let actuel = crate::effets::fuseau_choisi(&v.texte("fuseau_stats"));
            let items: Vec<(String, String, bool)> = crate::effets::FUSEAUX.iter().map(|z| (z.to_string(), format!("fuseau_stats={z}"), *z == actuel)).collect();
            menu_local(vue, carte::r(zone.x - 40.0, zone.y, zone.w, zone.h), &items);
            return;
        }
        Zone::Tri => {
            poser("tri_alpha", if v.bool("tri_alpha") { "0" } else { "1" });
            return;
        }
        Zone::Filtre => {
            let l = lang();
            let items = reglages::entrees_filtre(&v, l);
            menu_local(vue, carte::r(zone.x - 160.0, zone.y, zone.w, zone.h), &items);
            return;
        }
        Zone::Lien(id) => {
            let i = id as usize;
            match id {
                x if crate::effets::action_lien(x) == Some(crate::effets::ActionLien::Quitter) => quitter_app(),
                reglages::L_SERVEUR => ouvrir_opt(crate::config::sur_serveur("/#/parametres")),
                reglages::L_AFFICHAGE => ouvrir_opt(crate::config::sur_serveur("/#/parametres/affichage")),
                reglages::L_FOURNISSEURS => ouvrir_opt(crate::config::sur_serveur("/#/parametres/fournisseurs")),
                reglages::L_DEPOT => ouvrir_opt(crate::config::obtenir("serveur_url")),
                reglages::L_SOURCE => ouvrir_opt(crate::config::obtenir("depot_url")),
                reglages::L_ETAT => ouvrir_opt(crate::config::obtenir("etat_url")),
                reglages::L_CODEXBAR => ouvrir_url("https://github.com/Fguarien/CodexBar"),
                reglages::L_NOTES => ouvrir_opt(crate::config::obtenir("notes_url")),
                x if crate::effets::action_lien(x) == Some(crate::effets::ActionLien::Actualiser) => rafraichir(),
                reglages::L_COPIER_JSON => {
                    if let Some(j) = json_depenses() {
                        copier_texte(&j);
                    }
                }
                reglages::L_EXPORTER_JSON => exporter_json(),
                reglages::L_PARTAGER => partager(NIL, std::ptr::null_mut(), NIL),
                reglages::L_JOURNAL => {
                    if let Ok(h) = std::env::var("HOME") {
                        let _ = std::process::Command::new("open").arg(format!("{h}/Library/Logs/grignote-menu.log")).output();
                    }
                }
                reglages::L_FUSEAU_MAC => {
                    let cible = std::fs::read_link("/etc/localtime").map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                    match crate::effets::fuseau_systeme(&cible) {
                        Some(z) => poser("fuseau_stats", &z),
                        None => crate::relais::journal(&format!("fuseau du Mac non pris en charge par l'API : {cible}")),
                    }
                }
                reglages::L_ESSAI_NOTIF => {
                    let l = lang();
                    notifier(&alertes::Notif { titre: "Grignote Menu".into(), texte: reglages::t("notif_test_body", l) }, v.bool("notif_son"), v.bool("notif_texte"));
                }
                x if (reglages::L_PROV_HAUT..reglages::L_PROV_HAUT + 100).contains(&x) || (reglages::L_PROV_BAS..reglages::L_PROV_BAS + 100).contains(&x) => {
                    let (delta, base) = if i >= reglages::L_PROV_BAS as usize { (1, reglages::L_PROV_BAS) } else { (-1, reglages::L_PROV_HAUT) };
                    if let Some(p) = provs().get((x - base) as usize) {
                        let mut ordre = ids_ordonnes();
                        reglages::deplacer(&mut ordre, &p.id, delta);
                        liste_ecrire("ordre_local", &ordre);
                        return;
                    }
                }
                x if (reglages::L_PROV_FEN_RAZ..reglages::L_PROV_FEN_RAZ + 100).contains(&x) => {
                    if let Some(prov) = provs().get((x - reglages::L_PROV_FEN_RAZ) as usize) {
                        let mut l = vals().liste("fenetres_masquees");
                        reglages::raz_fenetres_masquees(&mut l, &prov.id);
                        liste_ecrire("fenetres_masquees", &l);
                    }
                }
                x if (reglages::L_PROV_OUVRIR..reglages::L_PROV_OUVRIR + 100).contains(&x) => ouvrir_opt(crate::config::sur_serveur("/#/parametres/fournisseurs")),
                _ => ouvrir_opt(crate::config::obtenir("serveur_url")),
            }
        }
        _ => {}
    }
    on_main(Box::new(redessiner_reglages));
}

fn clic_zone(z: Zone) {
    clic_zone_v(z, carte::r(0.0, 0.0, 0.0, 0.0), NIL);
}
fn clic_zone_v(z: Zone, zone: carte::R, vue: Id) {
    match z {
        Zone::Fournisseur(i) => {
            let id = {
                let s = ETAT.lock().unwrap();
                s.donnees.as_ref().and_then(|d| carte::visibles(d).get(i).map(|p| p.id.clone()))
            };
            if let Some(id) = id {
                *dessin::CLIC_T.lock().unwrap() = Some(std::time::Instant::now());
                send!((), defaults(), "setObject:forKey:", Id: nss(&id), Id: nss("fournisseur"));
                maj_vues(); // en place : le menu reste ouvert, aucune reconstruction
            }
        }
        Zone::Apercu => {
            *dessin::CLIC_T.lock().unwrap() = Some(std::time::Instant::now());
            send!((), defaults(), "setObject:forKey:", Id: nss("apercu"), Id: nss("fournisseur"));
            maj_vues();
        }
        Zone::Changelog => ouvrir_url(carte::URL_CHANGELOG),
        Zone::Partager => {
            partager(NIL, std::ptr::null_mut(), NIL);
            let m = ETAT.lock().unwrap().menu as Id;
            if !m.is_null() {
                m0(m, "cancelTracking");
            }
        }
        Zone::Tableau => {
            ouvrir_opt(crate::config::obtenir("serveur_url"));
            let m = ETAT.lock().unwrap().menu as Id;
            if !m.is_null() {
                m0(m, "cancelTracking");
            }
        }
        autre => clic_reglages(autre, zone, vue),
    }
}

fn ouvrir_opt(u: Option<String>) {
    if let Some(u) = u {
        ouvrir_url(&u);
    }
}
/// Charge la configuration de déploiement (variables d'environnement, puis préférences de l'app).
pub fn charger_config() {
    crate::config::charger(&Defauts);
}
fn ouvrir_url(u: &str) {
    let url = m1(cls("NSURL"), "URLWithString:", nss(u));
    let ws = m0(cls("NSWorkspace"), "sharedWorkspace");
    let _: bool = send!(bool, ws, "openURL:", Id: url);
}

fn quitter_app() {
    let app = m0(cls("NSApplication"), "sharedApplication");
    m1(app, "terminate:", NIL);
}

extern "C" fn tick(_: Id, _: Sel, _: Id) {
    // Le minuteur bat chaque minute ; l'intervalle choisi (Réglages › Général) décide du relevé.
    let (dernier, fini, dmenu, dstatut) = {
        let s = ETAT.lock().unwrap();
        (s.dernier_releve, !s.en_cours, s.dernier_menu, s.dernier_statut)
    };
    let v = vals();
    let now = maintenant();
    if v.bool("statut_fournisseurs") && now - dstatut >= 600 {
        ETAT.lock().unwrap().dernier_statut = now;
        statut_maj();
    }
    if let Some(n) = crate::effets::surprise(v.bool("surprise_me"), now / 60) {
        let bouton = m0(ETAT.lock().unwrap().item as Id, "button");
        let bouton_adr = bouton as usize;
        std::thread::spawn(move || {
            for _ in 0..n {
                crate::objc::on_main(Box::new(move || send!((), bouton_adr as Id, "setAlphaValue:", f64: 0.2)));
                std::thread::sleep(std::time::Duration::from_millis(180));
                crate::objc::on_main(Box::new(move || send!((), bouton_adr as Id, "setAlphaValue:", f64: 1.0)));
                std::thread::sleep(std::time::Duration::from_millis(220));
            }
        });
    }
    let iv = reglages::intervalle_effectif(&v.texte("intervalle_min"), &v.texte("faible_conso"), systeme_faible_conso(), (dmenu > 0).then_some(dmenu), now);
    if let Some(iv) = iv {
        if fini && now - dernier >= iv - 5 {
            rafraichir();
        }
    }
}
extern "C" fn actualiser(_: Id, _: Sel, _: Id) {
    rafraichir();
}
extern "C" fn ouvrir(_: Id, _: Sel, _: Id) {
    ouvrir_opt(crate::config::obtenir("serveur_url"));
}
extern "C" fn etat(_: Id, _: Sel, _: Id) {
    ouvrir_opt(crate::config::obtenir("etat_url"));
}
extern "C" fn reglages_action(_: Id, _: Sel, _: Id) {
    ouvrir_reglages();
}
extern "C" fn sonde_souris(_: Id, _: Sel, _: Id) {
    let v = ETAT.lock().unwrap().v_corps as Id;
    if !v.is_null() {
        dessin::survol_ecran(v);
    }
}
extern "C" fn menu_ferme(_: Id, _: Sel, _: Id) {
    let t = std::mem::take(&mut ETAT.lock().unwrap().sonde);
    if t != 0 {
        m0(t as Id, "invalidate");
    }
    crate::relais::journal("menu fermé : sonde arrêtée");
}
extern "C" fn menu_va_s_ouvrir(_: Id, _: Sel, _: Id) {
    // Sonde de repli : minuterie en modes COMMUNS (le menu suit en mode de suivi d'événements,
    // où une minuterie du mode par défaut ne tourne pas).
    let ctl = ETAT.lock().unwrap().ctl as Id;
    let t = send!(Id, cls("NSTimer"), "timerWithTimeInterval:target:selector:userInfo:repeats:", f64: 0.03, Id: ctl, Sel: sel("sondeSouris:"), Id: NIL, bool: true);
    let boucle = m0(cls("NSRunLoop"), "currentRunLoop");
    send!((), boucle, "addTimer:forMode:", Id: t, Id: nss("kCFRunLoopCommonModes"));
    let ancien = std::mem::replace(&mut ETAT.lock().unwrap().sonde, t as usize);
    if ancien != 0 {
        m0(ancien as Id, "invalidate");
    }
    crate::relais::journal("menu ouvert : sonde souris armée");
    let v = vals();
    ETAT.lock().unwrap().dernier_menu = maintenant();
    let plan = crate::effets::plan_ouverture(&v);
    if plan.apercu {
        send!((), defaults(), "setObject:forKey:", Id: nss("apercu"), Id: nss("fournisseur"));
    }
    if plan.rafraichir {
        rafraichir();
    }
}
extern "C" fn partager(_: Id, _: Sel, _: Id) {
    let texte = {
        let s = ETAT.lock().unwrap();
        s.donnees.as_ref().map(|d| carte::texte_synthese(&carte::synthese(d)).join("\n")).unwrap_or_default()
    };
    let pb = m0(cls("NSPasteboard"), "generalPasteboard");
    m0(pb, "clearContents");
    let _: bool = send!(bool, pb, "setString:forType:", Id: nss(&texte), Id: nss("public.utf8-plain-text"));
}
extern "C" fn apropos(_: Id, _: Sel, _: Id) {
    let app = m0(cls("NSApplication"), "sharedApplication");
    send!((), app, "activateIgnoringOtherApps:", bool: true);
    let opts = alloc_init("NSMutableDictionary");
    send!((), opts, "setObject:forKey:", Id: nss("Grignote Menu"), Id: nss("ApplicationName"));
    send!((), opts, "setObject:forKey:", Id: nss(env!("CARGO_PKG_VERSION")), Id: nss("ApplicationVersion"));
    let credits = send!(Id, m0(cls("NSAttributedString"), "alloc"), "initWithString:",
        Id: nss("Dépenses et quotas du parc, relevés par Grignote."));
    send!((), opts, "setObject:forKey:", Id: credits, Id: nss("Credits"));
    m1(app, "orderFrontStandardAboutPanelWithOptions:", opts);
}
extern "C" fn quitter(_: Id, _: Sel, _: Id) {
    quitter_app();
}

/// Autre instance déjà lancée (même exécutable, autre pid) ?
fn autre_instance() -> bool {
    let moi = std::process::id().to_string();
    let Ok(exe) = std::env::current_exe() else { return false };
    let o = std::process::Command::new("pgrep").args(["-f", &exe.to_string_lossy()]).output();
    o.map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().any(|p| p != moi)).unwrap_or(false)
}

pub fn run() {
    // Garde d'instance unique : deux icônes de barre si deux instances tournent.
    if autre_instance() {
        crate::relais::journal("instance déjà lancée : on quitte");
        eprintln!("grignote-menu : une autre instance tourne déjà");
        return;
    }
    with_pool(|| {
        let app = m0(cls("NSApplication"), "sharedApplication");
        send!(bool, app, "setActivationPolicy:", isize: 1); // Accessory : ni Dock ni menu d'app
        let t = |f: *const c_void| f;
        let classe = define_class("GrignoteMenuCtl", "NSObject", &[
            ("tick:", t(tick as *const c_void), "v@:@"),
            ("actualiser:", t(actualiser as *const c_void), "v@:@"),
            ("ouvrir:", t(ouvrir as *const c_void), "v@:@"),
            ("etat:", t(etat as *const c_void), "v@:@"),
            ("partager:", t(partager as *const c_void), "v@:@"),
            ("reglages:", t(reglages_action as *const c_void), "v@:@"),
            ("apropos:", t(apropos as *const c_void), "v@:@"),
            ("quitter:", t(quitter as *const c_void), "v@:@"),
            ("menuWillOpen:", t(menu_va_s_ouvrir as *const c_void), "v@:@"),
            ("menuDidClose:", t(menu_ferme as *const c_void), "v@:@"),
            ("sondeSouris:", t(sonde_souris as *const c_void), "v@:@"),
            ("choisirOption:", t(choisir_option as *const c_void), "v@:@"),
            ("controlTextDidChange:", t(recherche_changee as *const c_void), "v@:@"),
            ("controlTextDidEndEditing:", t(fin_edition as *const c_void), "v@:@"),
            ("couleurChoisie:", t(couleur_choisie as *const c_void), "v@:@"),
        ]);
        let ctl = m0(m0(classe, "alloc"), "init");
        let bar = m0(cls("NSStatusBar"), "systemStatusBar");
        let item = send!(Id, bar, "statusItemWithLength:", f64: -1.0);
        let _: Id = m0(item, "retain");
        crate::relais::journal("icône de barre : 1 NSStatusItem créé (seul appel à statusItemWithLength)");
        {
            let mut s = ETAT.lock().unwrap();
            s.item = item as usize;
            s.ctl = ctl as usize;
        }
        appliquer_config();
        *dessin::CLIC.lock().unwrap() = Some(clic_zone_v);
        *dessin::DEFIL.lock().unwrap() = Some(defiler);
        crate::relais::lancer_fil();
        reconstruire();
        rafraichir();
        if std::env::var("GRIGNOTE_AUTOTEST").as_deref() == Ok("reglages") {
            // Essai des Réglages : chaque réglage est actionné par son vrai chemin de clic, l'effet est
            // relu, puis la valeur d'origine est rétablie. Résultat dans le journal, puis on quitte.
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_secs(12));
                on_main(Box::new(|| {
                    autotest_reglages();
                    quitter_app();
                }));
            });
        } else if std::env::var("GRIGNOTE_AUTOTEST").is_ok() {
            // Auto-test : fait défiler tous les onglets en place et journalise le coût de chaque bascule.
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_secs(15));
                for i in (0..20).chain(0..20) {
                    on_main(Box::new(move || clic_zone(Zone::Fournisseur(i % 18))));
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
                on_main(Box::new(|| clic_zone(Zone::Apercu)));
                // Ouvre le menu par programme puis le referme : vérifie les rappels d'ouverture et la
                // sonde en modes communs (journal), sans souris.
                std::thread::sleep(std::time::Duration::from_secs(1));
                on_main(Box::new(|| {
                    let b = m0(ETAT.lock().unwrap().item as Id, "button");
                    m1(b, "performClick:", NIL);
                }));
                std::thread::sleep(std::time::Duration::from_secs(3));
                on_main(Box::new(|| {
                    let mn = ETAT.lock().unwrap().menu as Id;
                    m0(mn, "cancelTracking");
                }));
                crate::relais::journal("autotest : terminé");
            });
        }
        send!(Id, cls("NSTimer"), "scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:",
            f64: 60.0, Id: ctl, Sel: sel("tick:"), Id: NIL, bool: true);
        send!((), app, "run");
    });
}

fn retirer(cle: &str) {
    send!((), defaults(), "removeObjectForKey:", Id: nss(cle));
}
/// Essai de bout en bout des Réglages (`GRIGNOTE_AUTOTEST=reglages`) : mêmes chemins que la souris.
fn autotest_reglages() {
    let j = |nom: &str, ok: bool, detail: String| crate::relais::journal(&format!("autotest réglages : {nom} : {} {detail}", if ok { "OK" } else { "ÉCHEC" }));
    let z0 = carte::r(0.0, 0.0, 0.0, 0.0);
    let cle_def = |c: &str| Defauts.lire(c);
    let sauve: Vec<(&str, Option<String>)> = ["devise", "langue", "intervalle_min", "barre_style", "barre_bande", "masques_locaux", "ordre_local", "faible_conso", "remplissage", "survol_cartes", "cout_suivi", "masquer_infos"].iter().map(|c| (*c, cle_def(c))).collect();
    // Lancer à l'ouverture de session : vrai fichier (GRIGNOTE_AGENT_PLIST), bascule par clic.
    let avant = crate::bundle::demarrage_actif();
    clic_zone_v(Zone::Bascule(reglages::id_de("demarrage")), z0, NIL);
    let apres = crate::bundle::demarrage_actif();
    let plist = crate::bundle::chemin_agent().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    j("lancer à l'ouverture : bascule 1", apres != avant && plist.contains(if apres { "<key>RunAtLoad</key><true/>" } else { "<key>RunAtLoad</key><false/>" }), format!("{avant} -> {apres}"));
    clic_zone_v(Zone::Bascule(reglages::id_de("demarrage")), z0, NIL);
    j("lancer à l'ouverture : bascule 2 (retour)", crate::bundle::demarrage_actif() == avant, format!("{}", crate::bundle::demarrage_actif()));
    // Icône colorée sur barre sombre teintée (violet) : piste et contour lisibles, comme le gabarit de CodexBar.
    {
        let violet = (0.57, 0.43, 0.80);
        let vide = carte::icone_barre(None, None, true);
        let tint = Some(carte::c(carte::Base::Rgb(0.45, 0.30, 0.75)));
        let (ancien, s_a) = dessin::contraste_icone(&carte::icone_teinte(vide.clone(), tint, false, None), violet);
        let (nouveau, s_n) = dessin::contraste_icone(&carte::icone_teinte(vide.clone(), tint, false, Some(true)), violet);
        let (codexbar, s_c) = dessin::contraste_icone(&carte::icone_teinte(vide, Some(carte::c(carte::Base::Blanc)), false, Some(true)), violet);
        let gabarit = send!(bool, dessin::icone_barre(&carte::icone_barre(Some(50.0), Some(50.0), true)), "isTemplate");
        j("icône colorée sur barre sombre violette : contraste ≥ CodexBar, gabarit", nouveau >= codexbar * 0.99 && nouveau > ancien * 1.5 && gabarit, format!("avant {ancien:.4} ({s_a:+.4}), après {nouveau:.4} ({s_n:+.4}), CodexBar {codexbar:.4} ({s_c:+.4}), gabarit {gabarit}"));
    }
    // Vue de menu à calque vibrant : libellés dans une sous-vue `allowsVibrancy`, pastille hors vibrancy,
    // calque transparent aux clics.
    {
        let d = ETAT.lock().unwrap().donnees.clone();
        if let Some(d) = d {
            let vis = carte::visibles(&d);
            let vue = dessin::creer_vue_menu(carte::commutateur(&vis, 1), carte::LARGEUR);
            let sous = m0(vue, "subviews");
            let n = send!(usize, sous, "count");
            let calque = if n == 1 { send!(Id, sous, "objectAtIndex:", usize: 0) } else { NIL };
            let vibrant = !calque.is_null() && send!(bool, calque, "allowsVibrancy");
            let base_vibrante = send!(bool, vue, "allowsVibrancy");
            let atteint = if calque.is_null() { NIL } else { send!(Id, calque, "hitTest:", NSPoint: NSPoint { x: 10.0, y: 10.0 }) };
            let touche = !atteint.is_null();
            j("vue de menu : calque vibrant, base hors vibrancy, calque transparent aux clics", vibrant && !base_vibrante && !touche, format!("sous-vues {n}, calque vibrant {vibrant}, base vibrante {base_vibrante}, calque cliquable {touche}"));
        }
    }
    // Fusionner les icônes : le clic sur la case écrit la préférence ET applique le plan à chaud.
    let fus0 = cle_def("fusionner_icones");
    clic_zone_v(Zone::Bascule(reglages::id_de("fusionner_icones")), z0, NIL);
    let non_fusionne = !vals().bool("fusionner_icones");
    maj_vues(); // apres_changement reconstruit en différé ; ici on force pour lire l'effet
    let n_extras = EXTRAS.lock().unwrap().len();
    let visibles = ETAT.lock().unwrap().donnees.as_ref().map(|d| carte::visibles(d).len()).unwrap_or(0);
    let principal = ETAT.lock().unwrap().item as Id;
    let visible_principal = send!(bool, principal, "isVisible");
    clic_zone_v(Zone::Bascule(reglages::id_de("fusionner_icones")), z0, NIL);
    maj_vues();
    let retour = vals().bool("fusionner_icones") && EXTRAS.lock().unwrap().is_empty();
    j("fusionner les icônes : clic = préférence + items", non_fusionne && n_extras == visibles && visibles > 1 && retour, format!("décoché : {n_extras} items pour {visibles} fournisseurs (icône principale visible : {visible_principal}) ; recoché : {retour}"));
    match fus0 {
        Some(x) => Defauts.ecrire("fusionner_icones", &x),
        None => Defauts.ecrire("fusionner_icones", "1"),
    }
    // Devise.
    poser("devise", "usd");
    let usd = carte::eur(1.0);
    poser("devise", "eur");
    j("devise USD puis EUR", usd.ends_with('$') && carte::eur(1.0).ends_with('€'), format!("{usd} / {}", carte::eur(1.0)));
    // Langue : fenêtre et pied de menu.
    poser("langue", "en");
    let (l_en, pied_en) = (lang(), pied("Réglages…", lang()));
    poser("langue", "fr");
    j("langue EN puis FR", l_en == reglages::Lang::En && pied_en == "Settings…" && lang() == reglages::Lang::Fr && reglages::t("tab_general", lang()) == "Général", pied_en.to_string());
    // Intervalle et faible consommation.
    poser("intervalle_min", "manuel");
    let manuel = reglages::intervalle_effectif(&vals().texte("intervalle_min"), "off", false, None, 0);
    poser("intervalle_min", "15");
    poser("faible_conso", "on");
    let faible = reglages::intervalle_effectif(&vals().texte("intervalle_min"), &vals().texte("faible_conso"), false, None, 0);
    j("intervalle manuel / 15 min + faible conso", manuel.is_none() && faible == Some(1800), format!("{manuel:?} {faible:?}"));
    // Style « Icône et pourcentage » : le titre du bouton porte la bande.
    poser("barre_style", "icone_pct");
    poser("barre_bande", "icone,auto_pct,sep_barre,nom");
    maj_vues();
    let item = ETAT.lock().unwrap().item as Id;
    let titre = to_string(m0(m0(item, "button"), "title"));
    poser("barre_style", "barres");
    maj_vues();
    let titre2 = to_string(m0(m0(item, "button"), "title"));
    j("barre : bande de jetons dans le titre", titre.contains('%') && titre.contains('|') && titre2.is_empty(), format!("{titre:?} puis {titre2:?}"));
    // Masquage local d'un fournisseur par la fenêtre.
    ouvrir_reglages();
    let n0 = ETAT.lock().unwrap().donnees.as_ref().map(|d| carte::visibles(d).len()).unwrap_or(0);
    clic_zone_v(Zone::Bascule(reglages::B_PROV), z0, NIL);
    let n1 = ETAT.lock().unwrap().donnees.as_ref().map(|d| carte::visibles(d).len()).unwrap_or(0);
    clic_zone_v(Zone::Bascule(reglages::B_PROV), z0, NIL);
    let n2 = ETAT.lock().unwrap().donnees.as_ref().map(|d| carte::visibles(d).len()).unwrap_or(0);
    j("fournisseur masqué puis rétabli", n0 > 0 && n1 + 1 == n0 && n2 == n0, format!("{n0} -> {n1} -> {n2}"));
    // Ordre local : descendre le premier.
    let premier = ETAT.lock().unwrap().donnees.as_ref().and_then(|d| carte::visibles(d).first().map(|p| p.id.clone())).unwrap_or_default();
    clic_zone_v(Zone::Lien(reglages::L_PROV_BAS), z0, NIL);
    let apres_ordre = ETAT.lock().unwrap().donnees.as_ref().and_then(|d| carte::visibles(d).first().map(|p| p.id.clone())).unwrap_or_default();
    j("ordre : le premier descend", premier != apres_ordre, format!("{premier} -> {apres_ordre}"));
    // Navigation, défilement, recherche.
    choisir_volet(Volet::Reglage(3));
    choisir_volet(Volet::Reglage(4));
    naviguer(-1);
    let v_retour = ETAT.lock().unwrap().volet;
    let max = rendre_reglages(false).defil_max;
    defiler(500.0, 300.0);
    let d1 = ETAT.lock().unwrap().defil;
    j("navigation arrière + défilement", v_retour == Volet::Reglage(3) && d1 > 0.0 && d1 <= max, format!("{v_retour:?} défil {d1:.0}/{max:.0}"));
    ETAT.lock().unwrap().recherche = "notif".into();
    let (volets, _) = fenetre::filtrer(&reglages::Ctx { lang: lang(), v: &vals(), provs: &provs(), volet: Volet::Reglage(0), recherche: "notif", defil: 0.0, defil_barre: 0.0, demarrage: false, relais: "", version: "", build: "", peut_reculer: false, peut_avancer: false, barre_visible: true, tableau: None, usage: None, jour: None, jours: &[], jeton_apercu: "", sources: &[], dessiner_recherche: false });
    ETAT.lock().unwrap().recherche.clear();
    j("recherche filtre les volets", volets == vec![2], format!("{volets:?}"));
    // Remplissage utilisé, survol, masquage des infos : effet sur le contenu du menu.
    poser("remplissage", "utilise");
    let carte_utilise = ETAT.lock().unwrap().donnees.as_ref().and_then(|d| carte::visibles(d).iter().find(|p| !p.fenetres.is_empty()).map(|p| carte::carte(p, d, maintenant(), false)));
    let a_utilise = carte_utilise.map(|v| v.ops.iter().any(|o| matches!(o, carte::Op::Texte { t, .. } if t.ends_with("utilisé")))).unwrap_or(false);
    poser("survol_cartes", "0");
    let survol_off = !carte::SURVOL.load(std::sync::atomic::Ordering::Relaxed);
    j("remplissage utilisé + survol coupé", a_utilise && survol_off, format!("{a_utilise} {survol_off}"));
    // Notification d'essai (réelle, sans son).
    notifier(&alertes::Notif { titre: "Grignote Menu".into(), texte: "autotest des Réglages".into() }, false, false);
    j("notification d'essai envoyée", true, String::new());
    // Remise en l'état d'origine.
    for (c, v) in sauve {
        match v {
            Some(v) => Defauts.ecrire(c, &v),
            None => retirer(c),
        }
    }
    for c in ["tri_alpha", "seulement_actifs", "alertes_etat"] {
        retirer(c);
    }
    appliquer_config();
    crate::relais::journal("autotest réglages : terminé");
}

/// `capture <dossier> [--json <fichier>]` : dessine le menu hors écran (clair et sombre) pour
/// l'Aperçu et chaque fournisseur, le sous-menu d'historique, les volets de Réglages et l'icône de
/// barre, en PNG. Pas besoin d'écran ni d'autorisation d'enregistrement : c'est le rendu d'une
/// NSView dans un bitmap.
pub fn capture(args: &[String]) -> Result<(), String> {
    let dossier = args.iter().find(|a| !a.starts_with("--") && args.iter().position(|b| b == "--json").map(|i| args.get(i + 1) != Some(a)).unwrap_or(true));
    let Some(dossier) = dossier else { return Err("usage : capture <dossier> [--json <fichier>]".into()) };
    std::fs::create_dir_all(dossier).map_err(|e| e.to_string())?;
    let d = match args.iter().position(|a| a == "--json").and_then(|i| args.get(i + 1)) {
        Some(f) => analyse(&std::fs::read(f).map_err(|e| format!("{f} : {e}"))?)?,
        None => telecharger()?,
    };
    with_pool(|| {
        let app = m0(cls("NSApplication"), "sharedApplication");
        send!(bool, app, "setActivationPolicy:", isize: 1);
        let now = d.maj.unwrap_or_else(maintenant) + 5;
        let vis = carte::visibles(&d);
        let fond = |sombre: bool| if sombre { carte::c(carte::Base::Rgb(0.17, 0.17, 0.20)) } else { carte::c(carte::Base::Rgb(0.86, 0.87, 0.97)) };
        let nom = |sombre: bool| if sombre { "sombre" } else { "clair" };
        for i in 0..=vis.len() {
            let id = if i == 0 { "apercu" } else { vis[i - 1].id.as_str() };
            for sombre in [false, true] {
                let mut v = vec![carte::commutateur(&vis, i)];
                let fiche = if i == 0 {
                    v.push(carte::apercu(&d));
                    v.push(carte::partage_apercu());
                    carte::plus_depensier(&vis)
                } else {
                    Some(vis[i - 1])
                };
                if let Some(p) = fiche {
                    v.push(carte::carte(p, &d, now, false));
                    v.push(carte::cout_avec(p, Some(&d)));
                }
                v.push(carte::actions_apercu(env!("CARGO_PKG_VERSION"), false));
                let vue = dessin::empiler(v, carte::LARGEUR, fond(sombre));
                let f = format!("{dossier}/menu-{id}-{}.png", nom(sombre));
                dessin::png(vue, sombre, &f)?;
                println!("{f}");
            }
        }
        // Grille seule avec sélection (Aperçu) et survol forcé sur la cellule voisine : les deux
        // plaques doivent avoir exactement le même rectangle.
        for sombre in [false, true] {
            let vue = dessin::empiler(vec![carte::commutateur(&vis, 0)], carte::LARGEUR, fond(sombre));
            let enfant = send!(Id, m0(vue, "subviews"), "objectAtIndex:", usize: 0);
            dessin::forcer_survol(enfant, 1);
            let f = format!("{dossier}/survol-{}.png", nom(sombre));
            dessin::png(vue, sombre, &f)?;
            println!("{f}");
        }
        // Sous-menu d'historique (Aperçu et fournisseur le plus dépensier).
        for sombre in [false, true] {
            let p = carte::plus_depensier(&vis);
            let vue = dessin::empiler(vec![carte::historique(p, &d)], carte::LARGEUR, fond(sombre));
            let f = format!("{dossier}/historique-{}.png", nom(sombre));
            dessin::png(vue, sombre, &f)?;
            println!("{f}");
        }
        // Fenêtre Réglages : un PNG par volet, par fournisseur choisi et pour une recherche.
        let ctx_png = |volet: Volet, recherche: &str, defil: f64| -> carte::Vue {
            let v = Valeurs::default();
            let mut m = std::collections::HashMap::new();
            reglages::ecrire(&mut m, "barre_style", "icone_pct");
            let v = { let _ = v; Valeurs::charge(&m) };
            let cfg_cap = carte::Config { accents: vec![("claude".into(), "#AB87EA".into())], surcharges: vec![reglages::Surcharge { id: "claude".into(), fenetre: "Weekly".into(), mode: reglages::Alerte::Perso(60.0, 25.0) }], ..carte::Config::default() };
            let ps = carte::provs_reglages(Some(&d), &cfg_cap, now);
            let sources: Vec<(String, String)> = carte::tous(&d).iter().filter(|p| p.aujourdhui + p.j30 > 0.0).map(|p| (p.id.clone(), p.nom.clone())).collect();
            let jours = carte::jours_depenses(&d, &[]);
            let tab = crate::tableau::tableau(&d, "30j", &[]);
            let cx = reglages::Ctx { lang: reglages::Lang::Fr, v: &v, provs: &ps, volet, recherche, defil, defil_barre: 0.0, demarrage: true, relais: "claude, grok : relevé il y a 2 min", version: env!("CARGO_PKG_VERSION"), build: env!("CARGO_PKG_VERSION"), peut_reculer: true, peut_avancer: false, barre_visible: true, tableau: tab.as_ref(), usage: None, jour: None, jours: &jours, jeton_apercu: "◼ 24%", sources: &sources, dessiner_recherche: true };
            fenetre::rendre(&cx).vue
        };
        let mut cas: Vec<(String, Volet, &str, f64)> = (0..reglages::VOLETS.len()).map(|i| (format!("reglages-{i}"), Volet::Reglage(i as u8), "", 0.0)).collect();
        cas.push(("reglages-3-bas".to_string(), Volet::Reglage(3), "", 600.0));
        cas.push(("reglages-fournisseur".into(), Volet::Fournisseur(0), "", 0.0));
        cas.push(("reglages-1-milieu".into(), Volet::Reglage(1), "", 760.0));
        cas.push(("reglages-1-bas".into(), Volet::Reglage(1), "", 1500.0));
        cas.push(("reglages-1-fin".into(), Volet::Reglage(1), "", 3000.0));
        cas.push(("reglages-fournisseur-bas".into(), Volet::Fournisseur(3), "", 2000.0));
        cas.push(("reglages-recherche".into(), Volet::Reglage(0), "cl", 0.0));
        for (nom_cas, volet, rech, defil) in cas {
            for sombre in [false, true] {
                let v = ctx_png(volet, rech, defil);
                let vue = dessin::empiler(vec![v], reglages::LARGEUR, carte::c(carte::Base::Fenetre));
                let f = format!("{dossier}/{nom_cas}-{}.png", nom(sombre));
                dessin::png(vue, sombre, &f)?;
                println!("{f}");
            }
        }
        let (h, b) = vis.first().and_then(|_| carte::pour_icone(&vis)).map(carte::voies).unwrap_or((None, None));
        for sombre in [false, true] {
            let f = format!("{dossier}/icone-{}.png", nom(sombre));
            dessin::png_icone(&carte::icone_barre(h, b, d.fraiche), sombre, &f)?;
            println!("{f}");
        }
        Ok(())
    })
}
