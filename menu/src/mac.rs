//! Barre des menus façon CodexBar : NSStatusItem à icône de deux jauges, NSMenu dont le haut est
//! fait de vues dessinées à la main (grille d'onglets, carte du fournisseur choisi, Coût avec
//! sous-menu d'historique) suivies de lignes natives (tableau de bord, page d'état, réglages…) ;
//! fenêtre Réglages en vue dessinée à la main. Données : `GET /api/barre` de Grignote par `curl`,
//! hors du fil principal ; relais Claude (trousseau → Grignote) dans `relais.rs`.
//! Design inspiré de CodexBar (Peter Steinberger, MIT).
use crate::carte::{self, Donnees, Zone};
use crate::dessin;
use crate::objc::*;
use crate::reglages::{self, Prefs};
use serde_json::Value;
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const URL_GRIGNOTE: &str = "https://example.org";
const URL_ETAT: &str = "https://example.org";

struct Etat {
    donnees: Option<Donnees>,
    erreur: Option<String>,
    item: usize,
    menu: usize,
    ctl: usize,
    fenetre: usize,
    fenetre_vue: usize,
    volet: usize,
    dernier_releve: i64,
    en_cours: bool,
}
static ETAT: Mutex<Etat> =
    Mutex::new(Etat { donnees: None, erreur: None, item: 0, menu: 0, ctl: 0, fenetre: 0, fenetre_vue: 0, volet: 0, dernier_releve: 0, en_cours: false });

pub fn maintenant() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// `curl` sur l'API de Grignote (le Mac est la seule machine admise par le filtre Caddy).
pub fn telecharger() -> Result<Donnees, String> {
    let url = std::env::var("GRIGNOTE_URL").unwrap_or_else(|_| URL_GRIGNOTE.into());
    let o = std::process::Command::new("curl")
        .args(["-sS", "-f", "-m", "20", &format!("{url}/api/barre")])
        .output()
        .map_err(|e| format!("curl : {e}"))?;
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

fn prefs() -> Prefs {
    let d = defaults();
    let b = |k: &str| send!(bool, d, "boolForKey:", Id: nss(k));
    let n = send!(isize, d, "integerForKey:", Id: nss("intervalle_min")) as u32;
    Prefs { ouverture: b("rafraichir_ouverture"), utilise: b("icone_utilise"), intervalle_min: if reglages::INTERVALLES.contains(&n) { n } else { 5 }, apercu: b("rouvrir_apercu") }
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
fn ligne_vue(menu: Id, vue: carte::Vue) -> Id {
    let v = dessin::creer_vue(vue, carte::LARGEUR, None);
    let it = alloc_init("NSMenuItem");
    m1(it, "setView:", v);
    m1(menu, "addItem:", it);
    it
}
/// Élément « Coût » : chevron + sous-menu d'historique (CodexBar : `CostHistoryChartMenuView`).
fn ligne_cout(menu: Id, p: &carte::Fournisseur, d: &Donnees) {
    let it = ligne_vue(menu, carte::cout(p));
    let sous = alloc_init("NSMenu");
    ligne_vue(sous, carte::historique(Some(p), d));
    m1(it, "setSubmenu:", sous);
}

fn reconstruire() {
    let (donnees, erreur, item) = {
        let s = ETAT.lock().unwrap();
        (s.donnees.clone(), s.erreur.clone(), s.item as Id)
    };
    let menu = alloc_init("NSMenu");
    send!((), menu, "setAutoenablesItems:", bool: false);
    m1(menu, "setDelegate:", ETAT.lock().unwrap().ctl as Id);
    ETAT.lock().unwrap().menu = menu as usize;
    let now = maintenant();
    let pr = prefs();
    let mut icone = carte::icone_barre(None, None, true);
    let mut bulle = "Grignote".to_string();
    let en_cours = actualisation();
    match &donnees {
        Some(d) => {
            let vis = carte::visibles(d);
            let choisi = fournisseur_choisi();
            // 0 = Aperçu (par défaut, comme CodexBar), i + 1 = fournisseur i.
            let sel = vis.iter().position(|p| p.id == choisi).map(|i| i + 1).unwrap_or(0);
            if let Some(p) = carte::pour_icone(&vis) {
                let (h, b) = carte::voies(p);
                let inv = |x: Option<f64>| if pr.utilise { x.map(|v| 100.0 - v) } else { x };
                icone = carte::icone_barre(inv(h), inv(b), d.fraiche);
                bulle = format!("Grignote — {} : {} restant", p.nom, h.map(carte::pct).unwrap_or_default());
            }
            ligne_vue(menu, carte::commutateur(&vis, sel));
            let fiche = if sel == 0 {
                ligne_vue(menu, carte::apercu(d));
                ligne(menu, "Partager l'instantané d'usage…", Some("square.and.arrow.up"), "partager:", "", true);
                separateur(menu);
                carte::plus_depensier(&vis)
            } else {
                Some(vis[sel - 1])
            };
            if let Some(p) = fiche {
                ligne_vue(menu, carte::carte(p, d, now, en_cours));
                ligne_cout(menu, p, d);
            }
        }
        None => {
            ligne_vue(menu, carte::carte_vide(erreur.as_deref().unwrap_or("Relevé en cours…")));
        }
    }
    let actions = ["ouvrir:", "etat:", "actualiser:", "reglages:", "apropos:", "quitter:"];
    let mut k = 0;
    for (g, groupe) in carte::lignes_pied(env!("CARGO_PKG_VERSION"), en_cours).iter().enumerate() {
        if g > 0 {
            separateur(menu);
        }
        for (ic, titre, raccourci, grise) in groupe {
            let touche = raccourci.trim_start_matches('⌘').to_lowercase();
            ligne(menu, titre, *ic, actions[k], &touche, !grise);
            k += 1;
        }
    }

    let bouton = m0(item, "button");
    m1(bouton, "setImage:", dessin::icone_barre(&icone));
    send!((), bouton, "setImagePosition:", isize: 1); // NSImageOnly
    m1(bouton, "setToolTip:", nss(&bulle));
    m1(item, "setMenu:", menu);
}

fn fournisseurs_fenetre() -> Vec<(String, String, bool)> {
    let s = ETAT.lock().unwrap();
    s.donnees
        .as_ref()
        .map(|d| carte::visibles(d).iter().map(|p| (p.id.clone(), p.nom.clone(), p.erreur.is_none())).collect())
        .unwrap_or_default()
}

fn vue_reglages() -> carte::Vue {
    let (volet, _) = {
        let s = ETAT.lock().unwrap();
        (s.volet, 0)
    };
    let relais = crate::relais::DERNIER.lock().unwrap().clone();
    reglages::vue(volet, &prefs(), &fournisseurs_fenetre(), &relais, env!("CARGO_PKG_VERSION"))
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
    let vue = dessin::creer_vue(vue_reglages(), reglages::LARGEUR, Some(carte::c(carte::Base::Fenetre)));
    let f = send!(Id, m0(cls("NSWindow"), "alloc"), "initWithContentRect:styleMask:backing:defer:",
        NSRect: rect(0.0, 0.0, reglages::LARGEUR, reglages::HAUTEUR), usize: 7, usize: 2, bool: false);
    send!((), f, "setReleasedWhenClosed:", bool: false);
    m1(f, "setTitle:", nss("Réglages"));
    m1(f, "setContentView:", vue);
    m0(f, "center");
    send!((), f, "makeKeyAndOrderFront:", Id: NIL);
    let mut s = ETAT.lock().unwrap();
    s.fenetre = f as usize;
    s.fenetre_vue = vue as usize;
}

fn redessiner_reglages() {
    let v = ETAT.lock().unwrap().fenetre_vue as Id;
    if !v.is_null() {
        dessin::remplacer(v, vue_reglages());
    }
}

fn basculer(cle: &str) {
    let d = defaults();
    let actuel = send!(bool, d, "boolForKey:", Id: nss(cle));
    send!((), d, "setBool:forKey:", bool: !actuel, Id: nss(cle));
}

fn clic_zone(z: Zone) {
    match z {
        Zone::Fournisseur(i) => {
            let id = {
                let s = ETAT.lock().unwrap();
                s.donnees.as_ref().and_then(|d| carte::visibles(d).get(i).map(|p| p.id.clone()))
            };
            if let Some(id) = id {
                send!((), defaults(), "setObject:forKey:", Id: nss(&id), Id: nss("fournisseur"));
                // Reconstruction différée : la vue qui reçoit le clic ne doit pas disparaître pendant son mouseDown.
                on_main(Box::new(reconstruire));
            }
        }
        Zone::Apercu => {
            send!((), defaults(), "setObject:forKey:", Id: nss("apercu"), Id: nss("fournisseur"));
            on_main(Box::new(reconstruire));
        }
        Zone::Tableau => {
            ouvrir_url(URL_GRIGNOTE);
            let m = ETAT.lock().unwrap().menu as Id;
            if !m.is_null() {
                m0(m, "cancelTracking");
            }
        }
        Zone::Volet(i) => {
            ETAT.lock().unwrap().volet = i as usize;
            on_main(Box::new(redessiner_reglages));
        }
        Zone::Bascule(id) => {
            match id {
                reglages::B_OUVERTURE => basculer("rafraichir_ouverture"),
                reglages::B_UTILISE => basculer("icone_utilise"),
                reglages::B_APERCU => basculer("rouvrir_apercu"),
                reglages::B_INTERVALLE => {
                    let n = reglages::intervalle_suivant(prefs().intervalle_min);
                    send!((), defaults(), "setInteger:forKey:", isize: n as isize, Id: nss("intervalle_min"));
                }
                _ => {}
            }
            on_main(Box::new(|| {
                redessiner_reglages();
                reconstruire();
            }));
        }
        Zone::Lien(id) => match id {
            reglages::L_QUITTER => quitter_app(),
            reglages::L_SERVEUR => ouvrir_url(&format!("{URL_GRIGNOTE}/#/parametres")),
            reglages::L_AFFICHAGE => ouvrir_url(&format!("{URL_GRIGNOTE}/#/parametres/affichage")),
            reglages::L_FOURNISSEURS => ouvrir_url(&format!("{URL_GRIGNOTE}/#/parametres/fournisseurs")),
            _ => ouvrir_url(URL_GRIGNOTE),
        },
    }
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
    // Le minuteur bat chaque minute ; l'intervalle choisi (1, 5, 15 min) décide du relevé.
    let (dernier, fini) = {
        let s = ETAT.lock().unwrap();
        (s.dernier_releve, !s.en_cours)
    };
    if fini && maintenant() - dernier >= prefs().intervalle_min as i64 * 60 - 5 {
        rafraichir();
    }
}
extern "C" fn actualiser(_: Id, _: Sel, _: Id) {
    rafraichir();
}
extern "C" fn ouvrir(_: Id, _: Sel, _: Id) {
    ouvrir_url(URL_GRIGNOTE);
}
extern "C" fn etat(_: Id, _: Sel, _: Id) {
    ouvrir_url(URL_ETAT);
}
extern "C" fn reglages_action(_: Id, _: Sel, _: Id) {
    ouvrir_reglages();
}
extern "C" fn menu_va_s_ouvrir(_: Id, _: Sel, _: Id) {
    let p = prefs();
    if p.apercu {
        send!((), defaults(), "setObject:forKey:", Id: nss("apercu"), Id: nss("fournisseur"));
    }
    if p.ouverture {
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
        Id: nss("Dépenses et quotas du parc, relevés par Grignote.\nDesign inspiré de CodexBar (Peter Steinberger, MIT)."));
    send!((), opts, "setObject:forKey:", Id: credits, Id: nss("Credits"));
    m1(app, "orderFrontStandardAboutPanelWithOptions:", opts);
}
extern "C" fn quitter(_: Id, _: Sel, _: Id) {
    quitter_app();
}

pub fn run() {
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
        ]);
        let ctl = m0(m0(classe, "alloc"), "init");
        let bar = m0(cls("NSStatusBar"), "systemStatusBar");
        let item = send!(Id, bar, "statusItemWithLength:", f64: -1.0);
        let _: Id = m0(item, "retain");
        {
            let mut s = ETAT.lock().unwrap();
            s.item = item as usize;
            s.ctl = ctl as usize;
        }
        *dessin::CLIC.lock().unwrap() = Some(clic_zone);
        crate::relais::lancer_fil();
        reconstruire();
        rafraichir();
        send!(Id, cls("NSTimer"), "scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:",
            f64: 60.0, Id: ctl, Sel: sel("tick:"), Id: NIL, bool: true);
        send!((), app, "run");
    });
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
                    v.push(carte::cout(p));
                }
                v.push(carte::actions_apercu(env!("CARGO_PKG_VERSION"), false));
                let vue = dessin::empiler(v, carte::LARGEUR, fond(sombre));
                let f = format!("{dossier}/menu-{id}-{}.png", nom(sombre));
                dessin::png(vue, sombre, &f)?;
                println!("{f}");
            }
        }
        // Sous-menu d'historique (Aperçu et fournisseur le plus dépensier).
        for sombre in [false, true] {
            let p = carte::plus_depensier(&vis);
            let vue = dessin::empiler(vec![carte::historique(p, &d)], carte::LARGEUR, fond(sombre));
            let f = format!("{dossier}/historique-{}.png", nom(sombre));
            dessin::png(vue, sombre, &f)?;
            println!("{f}");
        }
        // Fenêtre Réglages : un PNG par volet.
        let fs: Vec<(String, String, bool)> = vis.iter().map(|p| (p.id.clone(), p.nom.clone(), p.erreur.is_none())).collect();
        for volet in 0..reglages::VOLETS.len() {
            for sombre in [false, true] {
                let v = reglages::vue(volet, &Prefs::default(), &fs, "tour sauté — trousseau illisible", env!("CARGO_PKG_VERSION"));
                let vue = dessin::empiler(vec![v], reglages::LARGEUR, carte::c(carte::Base::Fenetre));
                let f = format!("{dossier}/reglages-{volet}-{}.png", nom(sombre));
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
