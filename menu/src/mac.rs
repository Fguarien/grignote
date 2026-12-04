//! Barre des menus : NSStatusItem (total du mois, rouge sur alerte) et NSMenu reconstruit à chaque
//! relevé ou changement de période. Données : `grignote-barre` embarqué (Contents/Helpers), lancé
//! hors du fil principal toutes les 60 s.
use crate::modele::{self, Entree, PERIODES};
use crate::objc::*;
use serde_json::{json, Value};
use std::ffi::c_void;
use std::sync::Mutex;

const URL_GRIGNOTE: &str = "https://example.org";
const TAB: f64 = 250.0;

struct Etat {
    donnees: Option<Value>,
    item: usize,
    ctl: usize,
    en_cours: bool,
    helper: String,
}
static ETAT: Mutex<Etat> = Mutex::new(Etat { donnees: None, item: 0, ctl: 0, en_cours: false, helper: String::new() });

fn periode() -> String {
    let d = m0(cls("NSUserDefaults"), "standardUserDefaults");
    let s = to_string(m1(d, "stringForKey:", nss("periode")));
    if PERIODES.iter().any(|p| p.0 == s) { s } else { "mois".into() }
}

fn lancer(helper: &str) -> Value {
    match std::process::Command::new(helper).output() {
        Ok(o) if o.status.success() => serde_json::from_slice(&o.stdout)
            .unwrap_or_else(|e| json!({"text": "—", "class": "erreur", "tooltip": format!("sortie illisible : {e}")})),
        Ok(o) => json!({"text": "—", "class": "erreur", "tooltip": String::from_utf8_lossy(&o.stderr).trim().to_string()}),
        Err(e) => json!({"text": "—", "class": "erreur", "tooltip": format!("{helper} : {e}")}),
    }
}

fn rafraichir() {
    let helper = {
        let mut s = ETAT.lock().unwrap();
        if s.en_cours {
            return;
        }
        s.en_cours = true;
        s.helper.clone()
    };
    std::thread::spawn(move || {
        let v = lancer(&helper);
        on_main(Box::new(move || {
            {
                let mut s = ETAT.lock().unwrap();
                s.donnees = Some(v);
                s.en_cours = false;
            }
            dessiner();
        }));
    });
}

fn couleur(nom: &str) -> Id {
    m0(cls("NSColor"), nom)
}
fn police(taille: f64, poids: f64) -> Id {
    send!(Id, cls("NSFont"), "systemFontOfSize:weight:", f64: taille, f64: poids)
}
fn police_chiffres(taille: f64, poids: f64) -> Id {
    send!(Id, cls("NSFont"), "monospacedDigitSystemFontOfSize:weight:", f64: taille, f64: poids)
}

/// Texte attribué : police, couleur, et un taquet aligné à droite à `TAB` si le texte porte un \t.
fn attr(texte: &str, font: Id, color: Id) -> Id {
    let d = alloc_init("NSMutableDictionary");
    send!((), d, "setObject:forKey:", Id: font, Id: nss("NSFont"));
    send!((), d, "setObject:forKey:", Id: color, Id: nss("NSColor"));
    if texte.contains('\t') {
        let ps = alloc_init("NSMutableParagraphStyle");
        let opts = m0(cls("NSDictionary"), "dictionary");
        let tab = send!(Id, m0(cls("NSTextTab"), "alloc"), "initWithTextAlignment:location:options:", isize: 1, f64: TAB, Id: opts);
        m1(ps, "setTabStops:", m1(cls("NSArray"), "arrayWithObject:", tab));
        send!((), d, "setObject:forKey:", Id: ps, Id: nss("NSParagraphStyle"));
    }
    send!(Id, m0(cls("NSAttributedString"), "alloc"), "initWithString:attributes:", Id: nss(texte), Id: d)
}

fn element(menu: Id, titre: Id, action: Option<&str>, tag: isize, touche: &str) -> Id {
    let ctl = ETAT.lock().unwrap().ctl as Id;
    let s = action.map(sel).unwrap_or(std::ptr::null_mut());
    let it = send!(Id, m0(cls("NSMenuItem"), "alloc"), "initWithTitle:action:keyEquivalent:", Id: nss(""), Sel: s, Id: nss(touche));
    m1(it, "setAttributedTitle:", titre);
    if action.is_some() {
        m1(it, "setTarget:", ctl);
    }
    send!((), it, "setEnabled:", bool: action.is_some());
    send!((), it, "setTag:", isize: tag);
    m1(menu, "addItem:", it);
    it
}

fn dessiner() {
    let (donnees, item) = {
        let s = ETAT.lock().unwrap();
        (s.donnees.clone(), s.item as Id)
    };
    let per = periode();
    let v = donnees.unwrap_or_else(|| json!({"text": "…", "class": "ok", "tooltip": "Relevé en cours"}));
    let m = modele::modele(&v, &per);

    let bouton = m0(item, "button");
    let img = send!(Id, cls("NSImage"), "imageWithSystemSymbolName:accessibilityDescription:", Id: nss("eurosign.circle"), Id: nss("Grignote"));
    if !img.is_null() {
        send!((), img, "setTemplate:", bool: true);
        m1(bouton, "setImage:", img);
        send!((), bouton, "setImagePosition:", isize: 2); // NSImageLeft
    }
    let couleur_titre = if m.alerte { couleur("systemRedColor") } else { couleur("labelColor") };
    m1(bouton, "setAttributedTitle:", attr(&format!(" {}", m.titre), police_chiffres(13.0, 0.0), couleur_titre));

    let menu = alloc_init("NSMenu");
    send!((), menu, "setAutoenablesItems:", bool: false);
    let sec = couleur("secondaryLabelColor");
    let rouge = couleur("systemRedColor");
    let normal = couleur("labelColor");
    let mut premiere_section = true;
    for e in &m.entrees {
        match e {
            Entree::Titre(t) => {
                element(menu, attr(t, police(13.0, 0.4), normal), None, 0, "");
            }
            Entree::Info(t) => {
                element(menu, attr(t, police(11.0, 0.0), sec), None, 0, "");
            }
            Entree::Total(t) => {
                element(menu, attr(t, police_chiffres(24.0, 0.3), normal), None, 0, "");
            }
            Entree::Alerte(t) => {
                element(menu, attr(&format!("⚠︎ {t}"), police(12.0, 0.2), rouge), None, 0, "");
            }
            Entree::Separateur => {
                if premiere_section {
                    // Avant la première catégorie : le choix de la période.
                    m1(menu, "addItem:", m0(cls("NSMenuItem"), "separatorItem"));
                    for (i, (id, lib)) in PERIODES.iter().enumerate() {
                        let it = element(menu, attr(lib, police(13.0, 0.0), normal), Some("choisir:"), i as isize, "");
                        send!((), it, "setState:", isize: if *id == per { 1 } else { 0 });
                    }
                    premiere_section = false;
                }
                m1(menu, "addItem:", m0(cls("NSMenuItem"), "separatorItem"));
            }
            Entree::Section(t) => {
                element(menu, attr(&t.to_uppercase(), police(10.0, 0.5), sec), None, 0, "");
            }
            Entree::Ligne { nom, valeur, alerte } => {
                let c = if *alerte { rouge } else { normal };
                element(menu, attr(&format!("{nom}\t{valeur}"), police_chiffres(13.0, 0.0), c), Some("rien:"), 0, "");
            }
            Entree::Jauge { barre, texte, alerte } => {
                let c = if *alerte { rouge } else { sec };
                let t = if barre.is_empty() { format!("    {texte}") } else { format!("    {barre}  {texte}") };
                element(menu, attr(&t, police(11.0, 0.0), c), None, 0, "");
            }
        }
    }
    if premiere_section {
        m1(menu, "addItem:", m0(cls("NSMenuItem"), "separatorItem"));
        for (i, (id, lib)) in PERIODES.iter().enumerate() {
            let it = element(menu, attr(lib, police(13.0, 0.0), normal), Some("choisir:"), i as isize, "");
            send!((), it, "setState:", isize: if *id == per { 1 } else { 0 });
        }
    }
    m1(menu, "addItem:", m0(cls("NSMenuItem"), "separatorItem"));
    element(menu, attr("Actualiser", police(13.0, 0.0), normal), Some("actualiser:"), 0, "r");
    element(menu, attr("Ouvrir Grignote", police(13.0, 0.0), normal), Some("ouvrir:"), 0, "o");
    element(menu, attr("Quitter Grignote Menu", police(13.0, 0.0), normal), Some("quitter:"), 0, "q");
    m1(item, "setMenu:", menu);
}

extern "C" fn tick(_: Id, _: Sel, _: Id) {
    rafraichir();
}
extern "C" fn actualiser(_: Id, _: Sel, _: Id) {
    rafraichir();
}
extern "C" fn choisir(_: Id, _: Sel, sender: Id) {
    let i = send!(isize, sender, "tag") as usize;
    if let Some((id, _)) = PERIODES.get(i) {
        let d = m0(cls("NSUserDefaults"), "standardUserDefaults");
        send!((), d, "setObject:forKey:", Id: nss(id), Id: nss("periode"));
        dessiner();
    }
}
extern "C" fn ouvrir(_: Id, _: Sel, _: Id) {
    let url = m1(cls("NSURL"), "URLWithString:", nss(URL_GRIGNOTE));
    let ws = m0(cls("NSWorkspace"), "sharedWorkspace");
    let _: bool = send!(bool, ws, "openURL:", Id: url);
}
extern "C" fn quitter(_: Id, _: Sel, _: Id) {
    let app = m0(cls("NSApplication"), "sharedApplication");
    m1(app, "terminate:", NIL);
}
extern "C" fn rien(_: Id, _: Sel, _: Id) {}

pub fn run() {
    with_pool(|| {
        let app = m0(cls("NSApplication"), "sharedApplication");
        send!(bool, app, "setActivationPolicy:", isize: 1); // Accessory : ni Dock ni menu d'app
        let t = |f: *const c_void| f;
        let classe = define_class("GrignoteMenuCtl", "NSObject", &[
            ("tick:", t(tick as *const c_void), "v@:@"),
            ("actualiser:", t(actualiser as *const c_void), "v@:@"),
            ("choisir:", t(choisir as *const c_void), "v@:@"),
            ("ouvrir:", t(ouvrir as *const c_void), "v@:@"),
            ("quitter:", t(quitter as *const c_void), "v@:@"),
            ("rien:", t(rien as *const c_void), "v@:@"),
        ]);
        let ctl = m0(m0(classe, "alloc"), "init");
        let bar = m0(cls("NSStatusBar"), "systemStatusBar");
        let item = send!(Id, bar, "statusItemWithLength:", f64: -1.0);
        let _: Id = m0(item, "retain");
        let bundle = to_string(m0(m0(cls("NSBundle"), "mainBundle"), "bundlePath"));
        let helper = std::env::var("GRIGNOTE_BARRE")
            .unwrap_or_else(|_| format!("{bundle}/Contents/Helpers/grignote-barre"));
        {
            let mut s = ETAT.lock().unwrap();
            s.item = item as usize;
            s.ctl = ctl as usize;
            s.helper = helper;
        }
        dessiner();
        rafraichir();
        send!(Id, cls("NSTimer"), "scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:",
            f64: 60.0, Id: ctl, Sel: sel("tick:"), Id: NIL, bool: true);
        send!((), app, "run");
    });
}
