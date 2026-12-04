//! Barre des menus façon CodexBar : NSStatusItem à icône de deux jauges, NSMenu dont le haut est
//! fait de vues dessinées à la main (onglets de fournisseurs, carte du fournisseur choisi) suivies
//! de lignes natives (tableau de bord, page d'état, réglages…). Données : `GET /api/barre` de
//! Grignote par `curl`, hors du fil principal, toutes les 60 s.
//! Design inspiré de CodexBar (Peter Steinberger, MIT).
use crate::carte::{self, Donnees, Zone};
use crate::dessin;
use crate::objc::*;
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
    en_cours: bool,
}
static ETAT: Mutex<Etat> = Mutex::new(Etat { donnees: None, erreur: None, item: 0, menu: 0, ctl: 0, en_cours: false });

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

fn rafraichir() {
    {
        let mut s = ETAT.lock().unwrap();
        if s.en_cours {
            return;
        }
        s.en_cours = true;
    }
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
            }
            reconstruire();
        }));
    });
}

/// Ligne native du menu : titre, symbole SF, action, raccourci.
fn ligne(menu: Id, titre: &str, symbole: Option<&str>, action: &str, touche: &str) {
    let ctl = ETAT.lock().unwrap().ctl as Id;
    let it = send!(Id, m0(cls("NSMenuItem"), "alloc"), "initWithTitle:action:keyEquivalent:", Id: nss(titre), Sel: sel(action), Id: nss(touche));
    m1(it, "setTarget:", ctl);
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
fn ligne_vue(menu: Id, vue: carte::Vue) {
    let v = dessin::creer_vue(vue, carte::LARGEUR, None);
    let it = alloc_init("NSMenuItem");
    m1(it, "setView:", v);
    m1(menu, "addItem:", it);
}

fn reconstruire() {
    let (donnees, erreur, item) = {
        let s = ETAT.lock().unwrap();
        (s.donnees.clone(), s.erreur.clone(), s.item as Id)
    };
    let menu = alloc_init("NSMenu");
    send!((), menu, "setAutoenablesItems:", bool: false);
    ETAT.lock().unwrap().menu = menu as usize;
    let now = maintenant();
    let mut icone = carte::icone_barre(None, None, true);
    let mut bulle = "Grignote".to_string();
    match &donnees {
        Some(d) => {
            let vis = carte::visibles(d);
            let choisi = fournisseur_choisi();
            let sel = vis.iter().position(|p| p.id == choisi).or_else(|| vis.iter().position(|p| p.id == "claude")).unwrap_or(0);
            if let Some(p) = carte::pour_icone(&vis) {
                let (h, b) = carte::voies(p);
                icone = carte::icone_barre(h, b, d.fraiche);
                bulle = format!("Grignote — {} : {} restant", p.nom, h.map(carte::pct).unwrap_or_default());
            }
            if vis.is_empty() {
                ligne_vue(menu, carte::carte_vide("Aucun fournisseur actif"));
            } else {
                if vis.len() > 1 {
                    ligne_vue(menu, carte::commutateur(&vis, sel));
                }
                ligne_vue(menu, carte::carte(vis[sel], d, now));
            }
        }
        None => ligne_vue(menu, carte::carte_vide(erreur.as_deref().unwrap_or("Relevé en cours…"))),
    }
    ligne(menu, "Tableau de bord", Some("chart.bar"), "ouvrir:", "");
    ligne(menu, "Page d'état", Some("waveform.path.ecg"), "etat:", "");
    ligne(menu, "Actualiser", Some("arrow.clockwise"), "actualiser:", "r");
    separateur(menu);
    ligne(menu, "Réglages…", None, "ouvrir:", ",");
    ligne(menu, "À propos de Grignote Menu", None, "apropos:", "");
    ligne(menu, "Quitter", None, "quitter:", "q");

    let bouton = m0(item, "button");
    m1(bouton, "setImage:", dessin::icone_barre(&icone));
    send!((), bouton, "setImagePosition:", isize: 1); // NSImageOnly
    m1(bouton, "setToolTip:", nss(&bulle));
    m1(item, "setMenu:", menu);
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
        Zone::Tableau => {
            ouvrir_url(URL_GRIGNOTE);
            let m = ETAT.lock().unwrap().menu as Id;
            if !m.is_null() {
                m0(m, "cancelTracking");
            }
        }
    }
}

fn ouvrir_url(u: &str) {
    let url = m1(cls("NSURL"), "URLWithString:", nss(u));
    let ws = m0(cls("NSWorkspace"), "sharedWorkspace");
    let _: bool = send!(bool, ws, "openURL:", Id: url);
}

extern "C" fn tick(_: Id, _: Sel, _: Id) {
    rafraichir();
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
    let app = m0(cls("NSApplication"), "sharedApplication");
    m1(app, "terminate:", NIL);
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
            ("apropos:", t(apropos as *const c_void), "v@:@"),
            ("quitter:", t(quitter as *const c_void), "v@:@"),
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
        reconstruire();
        rafraichir();
        send!(Id, cls("NSTimer"), "scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:",
            f64: 60.0, Id: ctl, Sel: sel("tick:"), Id: NIL, bool: true);
        send!((), app, "run");
    });
}

/// `capture <dossier> [--json <fichier>]` : dessine le menu hors écran (clair et sombre) pour
/// chaque fournisseur visible, plus l'icône de barre, et écrit des PNG. Pas besoin d'écran ni
/// d'autorisation d'enregistrement : c'est le rendu d'une NSView dans un bitmap.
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
        for (i, p) in vis.iter().enumerate() {
            for sombre in [false, true] {
                let fond = if sombre { carte::c(carte::Base::Rgb(0.17, 0.17, 0.20)) } else { carte::c(carte::Base::Rgb(0.86, 0.87, 0.97)) };
                let mut v = vec![];
                if vis.len() > 1 {
                    v.push(carte::commutateur(&vis, i));
                }
                v.push(carte::carte(p, &d, now));
                v.push(carte::actions_apercu());
                let vue = dessin::empiler(v, carte::LARGEUR, fond);
                let f = format!("{dossier}/menu-{}-{}.png", p.id, if sombre { "sombre" } else { "clair" });
                dessin::png(vue, sombre, &f)?;
                println!("{f}");
            }
        }
        let (h, b) = vis.first().and_then(|_| carte::pour_icone(&vis)).map(carte::voies).unwrap_or((None, None));
        for sombre in [false, true] {
            let f = format!("{dossier}/icone-{}.png", if sombre { "sombre" } else { "clair" });
            dessin::png_icone(&carte::icone_barre(h, b, d.fraiche), sombre, &f)?;
            println!("{f}");
        }
        Ok(())
    })
}
