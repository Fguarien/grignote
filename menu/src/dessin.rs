//! Interprète AppKit des ordres de dessin de `carte.rs` : une classe de vue (`GMVue`, NSView
//! dessinée à la main comme les vues de menu de CodexBar), le rendu hors écran en PNG
//! (`capture`) et l'icône de barre. Design inspiré de CodexBar (Peter Steinberger, MIT).
use crate::carte::{self, Align, Base, Coul, Op, Vue, Zone, R};
use crate::objc::*;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;

/// Ce que porte une vue : ses ordres, ses zones, un fond de capture, un rappel de clic.
struct Contenu {
    vue: Vue,
    fond: Option<Coul>,
    /// Zone survolée (surlignage immédiat, comme CodexBar).
    survol: Option<crate::carte::R>,
    /// Vue de menu à deux couches : ce calque-ci ne dessine que les aplats d'accent (la pastille bleue,
    /// hors vibrancy) ; le reste est dessiné par un sous-vue vibrante (`GMCalque`).
    calque: bool,
}

/// Instant du dernier clic d'onglet : le dessin qui suit en journalise le délai.
pub static CLIC_T: Mutex<Option<std::time::Instant>> = Mutex::new(None);
static VUES: Mutex<Option<HashMap<usize, Contenu>>> = Mutex::new(None);
/// Rappel de clic sur une zone (posé par mac.rs).
pub type RappelClic = fn(Zone, crate::carte::R, Id);
pub static CLIC: Mutex<Option<RappelClic>> = Mutex::new(None);
/// Défilement (molette) : (x dans la vue, déplacement du contenu vers le bas en pt).
pub type RappelDefil = fn(f64, f64);
pub static DEFIL: Mutex<Option<RappelDefil>> = Mutex::new(None);

static ICONES: [(&str, &[u8]); 19] = [
    ("claude", include_bytes!("../assets/ProviderIcon-claude.svg")),
    ("claudeplatform", include_bytes!("../assets/ProviderIcon-claudeplatform.svg")),
    ("grok", include_bytes!("../assets/ProviderIcon-grok.svg")),
    ("gemini", include_bytes!("../assets/ProviderIcon-gemini.svg")),
    ("openrouter", include_bytes!("../assets/ProviderIcon-openrouter.svg")),
    ("kimi", include_bytes!("../assets/ProviderIcon-kimi.svg")),
    ("deepseek", include_bytes!("../assets/ProviderIcon-deepseek.svg")),
    ("mistral", include_bytes!("../assets/ProviderIcon-mistral.svg")),
    ("xai", include_bytes!("../assets/ProviderIcon-xai.svg")),
    ("elevenlabs", include_bytes!("../assets/ProviderIcon-elevenlabs.svg")),
    ("huggingface", include_bytes!("../assets/ProviderIcon-huggingface.svg")),
    ("hetzner", include_bytes!("../assets/ProviderIcon-hetzner.svg")),
    ("ovh", include_bytes!("../assets/ProviderIcon-ovh.svg")),
    ("infomaniak", include_bytes!("../assets/ProviderIcon-infomaniak.svg")),
    ("zai", include_bytes!("../assets/ProviderIcon-zai.svg")),
    ("litellm", include_bytes!("../assets/ProviderIcon-litellm.svg")),
    ("perplexity", include_bytes!("../assets/ProviderIcon-perplexity.svg")),
    ("opencode", include_bytes!("../assets/ProviderIcon-opencode.svg")),
    ("typesafe", include_bytes!("../assets/ProviderIcon-typesafe.svg")),
];

fn nsrect(x: R) -> NSRect {
    rect(x.x, x.y, x.w, x.h)
}

fn couleur(c: Coul) -> Id {
    let base = match c.base {
        Base::Label => m0(cls("NSColor"), "labelColor"),
        Base::Secondaire => m0(cls("NSColor"), "secondaryLabelColor"),
        Base::Tertiaire => m0(cls("NSColor"), "tertiaryLabelColor"),
        Base::Accent => m0(cls("NSColor"), "controlAccentColor"),
        Base::Blanc => m0(cls("NSColor"), "whiteColor"),
        Base::Noir => m0(cls("NSColor"), "blackColor"),
        Base::Separateur => m0(cls("NSColor"), "separatorColor"),
        Base::Fenetre => m0(cls("NSColor"), "windowBackgroundColor"),
        Base::Rouge => m0(cls("NSColor"), "systemRedColor"),
        Base::Rgb(r, g, b) => send!(Id, cls("NSColor"), "colorWithSRGBRed:green:blue:alpha:", f64: r, f64: g, f64: b, f64: 1.0),
    };
    if (c.a - 1.0).abs() < 1e-9 { base } else { send!(Id, base, "colorWithAlphaComponent:", f64: c.a) }
}

fn attributs(taille: f64, poids: f64, coul: Coul) -> Id {
    let police = send!(Id, cls("NSFont"), "systemFontOfSize:weight:", f64: taille, f64: poids);
    let d = alloc_init("NSMutableDictionary");
    send!((), d, "setObject:forKey:", Id: police, Id: nss("NSFont"));
    send!((), d, "setObject:forKey:", Id: couleur(coul), Id: nss("NSColor"));
    d
}

fn taille_texte(t: &str, attrs: Id) -> NSSize {
    send!(NSSize, nss(t), "sizeWithAttributes:", Id: attrs)
}

fn image_svg(nom: &str) -> Id {
    let Some((_, octets)) = ICONES.iter().find(|(n, _)| *n == nom) else { return NIL };
    let data = send!(Id, cls("NSData"), "dataWithBytes:length:", *const c_void: octets.as_ptr() as *const c_void, usize: octets.len());
    send!(Id, m0(cls("NSImage"), "alloc"), "initWithData:", Id: data)
}

fn image_sf(symbole: &str) -> Id {
    send!(Id, cls("NSImage"), "imageWithSystemSymbolName:accessibilityDescription:", Id: nss(symbole), Id: NIL)
}

/// Icône teintée (les SVG/symboles sont des gabarits : on les peint avec `coul` via SourceIn).
fn dessiner_icone(r: R, nom: &str, coul: Coul, retourne: bool, h: f64) {
    let cle_src = format!("{nom}|{:.2}x{:.2}|{:?}|{:.3}|{}", r.w, r.h, coul.base, coul.a, est_sombre());
    let cache = TEINTEES.lock().unwrap().as_ref().and_then(|m| m.get(&cle_src).copied());
    let (tmp, w, hh) = match cache {
        Some(p) => {
            let t = send!(NSSize, p as Id, "size");
            (p as Id, t.w, t.h)
        }
        None => {
            let img = match nom.strip_prefix("sf:") {
                Some(s) => image_sf(s),
                None => image_svg(nom),
            };
            if img.is_null() {
                return;
            }
            // Proportions conservées, centrées dans `r`.
            let t = send!(NSSize, img, "size");
            let (iw, ih) = if t.w > 0.0 && t.h > 0.0 { (t.w, t.h) } else { (r.w, r.h) };
            let k = (r.w / iw).min(r.h / ih);
            let (w, hh) = (iw * k, ih * k);
            // Image temporaire à la taille de destination, teintée.
            let tmp = send!(Id, m0(cls("NSImage"), "alloc"), "initWithSize:", NSSize: NSSize { w, h: hh });
            m0(tmp, "lockFocus");
            let plein = rect(0.0, 0.0, w, hh);
            send!((), img, "drawInRect:fromRect:operation:fraction:", NSRect: plein, NSRect: NSRect::default(), isize: 2, f64: 1.0);
            m0(couleur(coul), "set");
            remplir(plein, 3); // NSCompositingOperationSourceIn
            m0(tmp, "unlockFocus");
            TEINTEES.lock().unwrap().get_or_insert_with(HashMap::new).insert(cle_src, tmp as usize);
            (tmp, w, hh)
        }
    };
    let dest = R { x: r.x + (r.w - w) / 2.0, y: r.y + (r.h - hh) / 2.0, w, h: hh };
    let d = if retourne { dest } else { R { y: h - dest.y - dest.h, ..dest } };
    send!((), tmp, "drawInRect:fromRect:operation:fraction:respectFlipped:hints:",
        NSRect: nsrect(d), NSRect: NSRect::default(), isize: 2, f64: 1.0, bool: true, Id: NIL);
}
#[link(name = "AppKit", kind = "framework")]
extern "C" {
    fn NSRectFillUsingOperation(r: NSRect, op: usize);
}

fn remplir(r: NSRect, op: usize) {
    unsafe { NSRectFillUsingOperation(r, op) }
}

fn capsule(r: R) -> Id {
    let rayon = r.h / 2.0;
    send!(Id, cls("NSBezierPath"), "bezierPathWithRoundedRect:xRadius:yRadius:", NSRect: nsrect(r), f64: rayon, f64: rayon)
}

/// Dessine `ops` dans le contexte courant. `retourne` : vue à l'origine en haut (y vers le bas) ;
/// sinon (icône dans un bitmap) l'origine est en bas et `h` sert à retourner les ordonnées.
pub fn dessiner_ops(ops: &[Op], retourne: bool, h: f64) {
    let y_de = |r: R| if retourne { r } else { R { y: h - r.y - r.h, ..r } };
    for op in ops {
        match op {
            Op::Texte { x, y, t, taille, poids, coul, align } => {
                let a = attributs(*taille, *poids, *coul);
                let s = taille_texte(t, a);
                let px = match align {
                    Align::G => *x,
                    Align::C => *x - s.w / 2.0,
                    Align::D => *x - s.w,
                };
                let pt = NSPoint { x: px, y: y - s.h / 2.0 };
                send!((), nss(t), "drawAtPoint:withAttributes:", NSPoint: pt, Id: a);
            }
            Op::Rect { r, rayon, coul } => {
                let p = send!(Id, cls("NSBezierPath"), "bezierPathWithRoundedRect:xRadius:yRadius:", NSRect: nsrect(y_de(*r)), f64: *rayon, f64: *rayon);
                m0(couleur(*coul), "setFill");
                m0(p, "fill");
            }
            Op::Jauge { r, piste, plein, frac, contour, marques } => {
                let r = y_de(*r);
                let p = capsule(r);
                m0(couleur(*piste), "setFill");
                m0(p, "fill");
                if let Some(cc) = contour {
                    let e = 0.5;
                    let pc = send!(Id, cls("NSBezierPath"), "bezierPathWithRoundedRect:xRadius:yRadius:",
                        NSRect: rect(r.x + e, r.y + e, r.w - 2.0 * e, r.h - 2.0 * e), f64: r.h / 2.0 - e, f64: r.h / 2.0 - e);
                    send!((), pc, "setLineWidth:", f64: 1.0);
                    m0(couleur(*cc), "setStroke");
                    m0(pc, "stroke");
                }
                if *frac > 0.0 || !marques.is_empty() {
                    let g = m0(cls("NSGraphicsContext"), "currentContext");
                    m0(g, "saveGraphicsState");
                    m0(p, "addClip");
                    m0(couleur(*plein), "setFill");
                    remplir(rect(r.x, r.y, r.w * frac.clamp(0.0, 1.0), r.h), 2);
                    // Marqueur de rythme (CodexBar) : 5 pt percés dans la barre (DestinationOut), puis
                    // un trait vert de 1 pt au centre.
                    for m in marques {
                        let x = r.x + r.w * m.clamp(0.0, 1.0);
                        m0(couleur(carte::ca(Base::Blanc, 0.9)), "setFill");
                        remplir(rect(x - 2.5, r.y, 5.0, r.h), 8);
                        m0(couleur(carte::c(Base::Rgb(0.20, 0.78, 0.35))), "setFill");
                        remplir(rect(x - 0.5, r.y, 1.0, r.h), 2);
                    }
                    m0(g, "restoreGraphicsState");
                }
            }
            Op::Icone { r, nom, coul } => dessiner_icone(*r, nom, *coul, retourne, h),
            Op::Ligne { x1, x2, y, coul } => {
                m0(couleur(*coul), "setFill");
                remplir(rect(*x1, if retourne { y - 0.5 } else { h - y - 0.5 }, x2 - x1, 1.0), 2);
            }
        }
    }
}

extern "C" fn est_retournee(_: Id, _: Sel) -> bool {
    true
}

extern "C" fn oui(_: Id, _: Sel) -> bool {
    true
}

/// Aplat d'accent (pastille de sélection) : reste hors vibrancy, comme chez CodexBar.
fn est_accent(o: &Op) -> bool {
    matches!(o, Op::Rect { coul, .. } if coul.base == crate::carte::Base::Accent)
}

extern "C" fn rien_a_toucher(_: Id, _: Sel, _: NSPoint) -> Id {
    NIL
}

/// Sous-vue vibrante d'une vue de menu : dessine tout sauf la pastille d'accent. `allowsVibrancy` = YES,
/// comme les NSImageView / NSTextField réels de CodexBar : `secondaryLabelColor` y est mélangé au fond
/// flouté du menu au lieu d'être posé à plat (donc plus clair, comme chez CodexBar). Transparente aux clics.
extern "C" fn dessiner_calque(this: Id, _: Sel, _dirty: NSRect) {
    let parent = m0(this, "superview");
    let vue = {
        let g = VUES.lock().unwrap();
        match g.as_ref().and_then(|m| m.get(&(parent as usize))) {
            Some(c) => c.vue.clone(),
            None => return,
        }
    };
    let reste: Vec<Op> = vue.ops.iter().filter(|o| !est_accent(o)).cloned().collect();
    dessiner_ops(&reste, true, vue.h);
}

extern "C" fn dessiner_vue(this: Id, _: Sel, _dirty: NSRect) {
    let (vue, fond, survol, calque) = {
        let g = VUES.lock().unwrap();
        match g.as_ref().and_then(|m| m.get(&(this as usize))) {
            Some(c) => (c.vue.clone(), c.fond, c.survol, c.calque),
            None => return,
        }
    };
    if let Some(f) = fond {
        m0(couleur(f), "setFill");
        let b = get_rect(this, "bounds");
        remplir(b, 2);
    }
    if let Some(z) = survol {
        // CodexBar (StatusItemController+SwitcherViews.swift, hoverPlateColor) : rayon 6, noir à 9,5 %
        // en clair, labelColor à 6 % en sombre ; la cellule sélectionnée (fond bleu) passe par-dessus.
        let sombre = est_sombre();
        let coul = if sombre { crate::carte::ca(crate::carte::Base::Label, 0.06) } else { crate::carte::ca(crate::carte::Base::Rgb(0.0, 0.0, 0.0), 0.095) };
        dessiner_ops(&[Op::Rect { r: z, rayon: crate::carte::PLAQUE_RAYON, coul }], true, vue.h);
    }
    if calque {
        let accent: Vec<Op> = vue.ops.iter().filter(|o| est_accent(o)).cloned().collect();
        dessiner_ops(&accent, true, vue.h);
    } else {
        dessiner_ops(&vue.ops, true, vue.h);
    }
    if let Some(t) = CLIC_T.lock().unwrap().take() {
        crate::relais::journal(&format!("onglet : clic -> dessin en {:.1} ms", t.elapsed().as_secs_f64() * 1000.0));
    }
}

fn est_sombre() -> bool {
    let ap = m0(cls("NSAppearance"), "currentDrawingAppearance");
    !ap.is_null() && to_string(m0(ap, "name")).contains("Dark")
}

/// Images teintées déjà calculées (icône, taille, couleur, apparence) : le dessin d'une bascule ne
/// décode plus de SVG ni ne recrée d'image.
static TEINTEES: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);

/// (Re)pose la zone de suivi de la souris : ActiveAlways + InVisibleRect + MouseMoved +
/// MouseEnteredAndExited (0x283). Rappelée par `updateTrackingAreas` et `viewDidMoveToWindow` :
/// la fenêtre d'un menu n'existe qu'à l'ouverture, une zone posée avant n'y serait pas rattachée.
fn poser_zone_suivi(v: Id) {
    let survolable = VUES.lock().unwrap().as_ref().and_then(|m| m.get(&(v as usize))).map(|c| c.vue.zones.iter().any(|(_, z)| zone_survolable(z))).unwrap_or(false);
    if !survolable {
        return;
    }
    let anciennes = m0(v, "trackingAreas");
    let n = send!(usize, anciennes, "count");
    for i in (0..n).rev() {
        let a = send!(Id, anciennes, "objectAtIndex:", usize: i);
        m1(v, "removeTrackingArea:", a);
    }
    let zone = send!(Id, m0(cls("NSTrackingArea"), "alloc"), "initWithRect:options:owner:userInfo:", NSRect: rect(0.0, 0.0, 0.0, 0.0), usize: 0x283, Id: v, Id: NIL);
    m1(v, "addTrackingArea:", zone);
}

extern "C" fn mise_a_jour_suivi(this: Id, _: Sel) {
    poser_zone_suivi(this);
}

extern "C" fn dans_fenetre(this: Id, _: Sel) {
    let w = m0(this, "window");
    if !w.is_null() {
        send!((), w, "setAcceptsMouseMovedEvents:", bool: true);
    }
    poser_zone_suivi(this);
    crate::relais::journal(&format!("vue rattachée à une fenêtre (zone de suivi posée, fenêtre : {})", if w.is_null() { "aucune" } else { "oui" }));
}

/// Sondage de la souris (repli) : position écran → cellule, pour les menus qui ne livrent pas mouseMoved.
pub fn survol_ecran(v: Id) {
    let w = m0(v, "window");
    if w.is_null() {
        return;
    }
    let s = send!(NSPoint, cls("NSEvent"), "mouseLocation");
    let f = get_rect(w, "frame");
    let fen = NSPoint { x: s.x - f.x, y: s.y - f.y };
    let p = send!(NSPoint, v, "convertPoint:fromView:", NSPoint: fen, Id: NIL);
    let z = {
        let g = VUES.lock().unwrap();
        g.as_ref().and_then(|m| m.get(&(v as usize))).and_then(|c| c.vue.zones.iter().find(|(r, z)| zone_survolable(z) && r.contient(p.x, p.y)).map(|(r, z)| rect_survol(*r, z)))
    };
    if !PREMIER_SONDAGE.swap(true, std::sync::atomic::Ordering::Relaxed) {
        crate::relais::journal("premier sondage de la souris (repli) : actif");
    }
    regler_survol(v, z);
}
static PREMIER_SONDAGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PREMIER_EVENEMENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Rectangle de survol d'une zone : la plaque des cellules d'onglet (même rectangle que la
/// sélection), la zone entière pour les lignes.
fn rect_survol(r: crate::carte::R, z: &Zone) -> crate::carte::R {
    if matches!(z, Zone::Fournisseur(_) | Zone::Apercu) { crate::carte::rect_plaque(r) } else { r }
}

fn zone_survolable(z: &Zone) -> bool {
    crate::effets::survolable(crate::carte::SURVOL.load(std::sync::atomic::Ordering::Relaxed), z)
}

fn pointe(this: Id, ev: Id) -> Option<crate::carte::R> {
    let g = VUES.lock().unwrap();
    let c = g.as_ref()?.get(&(this as usize))?;
    let loc = send!(NSPoint, ev, "locationInWindow");
    let p = send!(NSPoint, this, "convertPoint:fromView:", NSPoint: loc, Id: NIL);
    c.vue.zones.iter().find(|(r, z)| zone_survolable(z) && r.contient(p.x, p.y)).map(|(r, z)| rect_survol(*r, z))
}

fn regler_survol(this: Id, z: Option<crate::carte::R>) {
    let ancien = {
        let mut g = VUES.lock().unwrap();
        match g.as_mut().and_then(|m| m.get_mut(&(this as usize))) {
            Some(c) if c.survol != z => Some(std::mem::replace(&mut c.survol, z)),
            _ => None,
        }
    };
    crate::relais::journal(&match z {
        Some(q) => format!("survol : cellule x={:.0} y={:.0}", q.x, q.y),
        None => "survol : aucune cellule".to_string(),
    });
    // Seules les deux cellules concernées sont redessinées (l'ancienne et la nouvelle).
    if let Some(ancien) = ancien {
        for q in [ancien, z].into_iter().flatten() {
            send!((), this, "setNeedsDisplayInRect:", NSRect: rect(q.x - 1.0, q.y - 1.0, q.w + 2.0, q.h + 2.0));
        }
    }
}

extern "C" fn souris_bouge(this: Id, _: Sel, ev: Id) {
    if !PREMIER_EVENEMENT.swap(true, std::sync::atomic::Ordering::Relaxed) {
        crate::relais::journal("premier mouseEntered/mouseMoved reçu : la zone de suivi fonctionne");
    }
    regler_survol(this, pointe(this, ev));
}

extern "C" fn souris_sort(this: Id, _: Sel, _: Id) {
    crate::relais::journal("mouseExited");
    regler_survol(this, None);
}

extern "C" fn clic(this: Id, _: Sel, ev: Id) {
    let zones = {
        let g = VUES.lock().unwrap();
        g.as_ref().and_then(|m| m.get(&(this as usize))).map(|c| c.vue.zones.clone()).unwrap_or_default()
    };
    if zones.is_empty() {
        return;
    }
    let loc = send!(NSPoint, ev, "locationInWindow");
    let p = send!(NSPoint, this, "convertPoint:fromView:", NSPoint: loc, Id: NIL);
    if let Some((q, z)) = zones.iter().find(|(r, _)| r.contient(p.x, p.y)) {
        let f = *CLIC.lock().unwrap();
        if let Some(f) = f {
            f(*z, *q, this);
        }
    }
}

extern "C" fn defiler(this: Id, _: Sel, ev: Id) {
    let loc = send!(NSPoint, ev, "locationInWindow");
    let p = send!(NSPoint, this, "convertPoint:fromView:", NSPoint: loc, Id: NIL);
    let dy = send!(f64, ev, "scrollingDeltaY");
    let dy = if send!(bool, ev, "hasPreciseScrollingDeltas") { dy } else { dy * 10.0 };
    let f = *DEFIL.lock().unwrap();
    if let Some(f) = f {
        f(p.x, -dy);
    }
}

extern "C" fn premier_clic(_: Id, _: Sel, _: Id) -> bool {
    true
}

fn classe() -> Id {
    define_class("GMVue", "NSView", &[
        ("isFlipped", est_retournee as *const c_void, "c@:"),
        ("drawRect:", dessiner_vue as *const c_void, "v@:{CGRect={CGPoint=dd}{CGSize=dd}}"),
        ("mouseDown:", clic as *const c_void, "v@:@"),
        ("scrollWheel:", defiler as *const c_void, "v@:@"),
        ("mouseMoved:", souris_bouge as *const c_void, "v@:@"),
        ("mouseEntered:", souris_bouge as *const c_void, "v@:@"),
        ("mouseExited:", souris_sort as *const c_void, "v@:@"),
        ("updateTrackingAreas", mise_a_jour_suivi as *const c_void, "v@:"),
        ("viewDidMoveToWindow", dans_fenetre as *const c_void, "v@:"),
        ("acceptsFirstMouse:", premier_clic as *const c_void, "c@:@"),
    ])
}

/// Crée une vue (retenue) qui dessinera `vue` ; `fond` : fond opaque (capture seulement).
pub fn creer_vue(vue: Vue, largeur: f64, fond: Option<Coul>) -> Id {
    let h = vue.h;
    let v = send!(Id, m0(classe(), "alloc"), "initWithFrame:", NSRect: rect(0.0, 0.0, largeur, h));
    VUES.lock().unwrap().get_or_insert_with(HashMap::new).insert(v as usize, Contenu { vue, fond, survol: None, calque: false });
    poser_zone_suivi(v);
    v
}

fn classe_calque() -> Id {
    define_class("GMCalque", "NSView", &[
        ("isFlipped", est_retournee as *const c_void, "c@:"),
        ("allowsVibrancy", oui as *const c_void, "c@:"),
        ("drawRect:", dessiner_calque as *const c_void, "v@:{CGRect={CGPoint=dd}{CGSize=dd}}"),
        ("hitTest:", rien_a_toucher as *const c_void, "@@:{CGPoint=dd}"),
    ])
}

/// Vue d'un NSMenuItem : comme `creer_vue`, plus un calque vibrant par-dessus (cf. `GMCalque`).
pub fn creer_vue_menu(vue: Vue, largeur: f64) -> Id {
    let h = vue.h;
    let v = creer_vue(vue, largeur, None);
    if let Some(c) = VUES.lock().unwrap().as_mut().and_then(|m| m.get_mut(&(v as usize))) {
        c.calque = true;
    }
    let calque = send!(Id, m0(classe_calque(), "alloc"), "initWithFrame:", NSRect: rect(0.0, 0.0, largeur, h));
    send!((), calque, "setAutoresizingMask:", usize: 18); // largeur et hauteur suivent la vue
    m1(v, "addSubview:", calque);
    v
}

/// Remplace le contenu d'une vue existante (fenêtre Réglages) et la redessine.
pub fn remplacer(v: Id, vue: Vue) {
    let h = vue.h;
    if let Some(c) = VUES.lock().unwrap().get_or_insert_with(HashMap::new).get_mut(&(v as usize)) {
        c.vue = vue;
    }
    // Hauteur changée : on redimensionne la vue en place (le menu reste ouvert).
    let f = get_rect(v, "frame");
    if (f.h - h).abs() > 0.01 {
        send!((), v, "setFrame:", NSRect: rect(f.x, f.y, f.w, h));
    }
    send!((), v, "setNeedsDisplay:", bool: true);
    let sous = m0(v, "subviews");
    if send!(usize, sous, "count") > 0 {
        let calque = send!(Id, sous, "objectAtIndex:", usize: 0);
        send!((), calque, "setNeedsDisplay:", bool: true);
    }
}

/// Capture : force le survol de la zone `i` de la vue `v` (comme si la souris y était).
pub fn forcer_survol(v: Id, indice_zone: usize) {
    let z = {
        let g = VUES.lock().unwrap();
        g.as_ref().and_then(|m| m.get(&(v as usize))).and_then(|c| c.vue.zones.get(indice_zone).map(|(r, z)| rect_survol(*r, z)))
    };
    if let Some(c) = VUES.lock().unwrap().as_mut().and_then(|m| m.get_mut(&(v as usize))) {
        c.survol = z;
    }
}

/// Vue parente (capture) : empile des vues enfants de haut en bas.
pub fn empiler(enfants: Vec<Vue>, largeur: f64, fond: Coul) -> Id {
    let total: f64 = enfants.iter().map(|v| v.h).sum();
    let parent = creer_vue(Vue { h: total, ..Default::default() }, largeur, Some(fond));
    let mut y = 0.0;
    for e in enfants {
        let h = e.h;
        let v = creer_vue(e, largeur, None);
        send!((), v, "setFrameOrigin:", NSPoint: NSPoint { x: 0.0, y });
        m1(parent, "addSubview:", v);
        y += h;
    }
    parent
}

/// Rendu hors écran d'une vue en PNG (2×), dans l'apparence demandée.
pub fn png(vue: Id, sombre: bool, chemin: &str) -> Result<(), String> {
    *TEINTEES.lock().unwrap() = None; // la teinte dépend de l'apparence : pas de cache entre clair et sombre
    let nom = if sombre { "NSAppearanceNameDarkAqua" } else { "NSAppearanceNameAqua" };
    let app = send!(Id, cls("NSAppearance"), "appearanceNamed:", Id: nss(nom));
    m1(vue, "setAppearance:", app);
    let b = get_rect(vue, "bounds");
    let (pw, ph) = ((b.w * 2.0) as isize, (b.h * 2.0) as isize);
    let rep = send!(Id, m0(cls("NSBitmapImageRep"), "alloc"),
        "initWithBitmapDataPlanes:pixelsWide:pixelsHigh:bitsPerSample:samplesPerPixel:hasAlpha:isPlanar:colorSpaceName:bytesPerRow:bitsPerPixel:",
        *mut c_void: std::ptr::null_mut(), isize: pw, isize: ph, isize: 8, isize: 4, bool: true, bool: false,
        Id: nss("NSCalibratedRGBColorSpace"), isize: 0, isize: 0);
    if rep.is_null() {
        return Err("NSBitmapImageRep".into());
    }
    send!((), rep, "setSize:", NSSize: NSSize { w: b.w, h: b.h });
    send!((), vue, "cacheDisplayInRect:toBitmapImageRep:", NSRect: b, Id: rep);
    ecrire_png(rep, chemin)
}

fn ecrire_png(rep: Id, chemin: &str) -> Result<(), String> {
    let data = send!(Id, rep, "representationUsingType:properties:", isize: 4, Id: m0(cls("NSDictionary"), "dictionary"));
    if data.is_null() {
        return Err("PNG vide".into());
    }
    let ok = send!(bool, data, "writeToFile:atomically:", Id: nss(chemin), bool: true);
    if ok { Ok(()) } else { Err(format!("écriture impossible : {chemin}")) }
}

/// Image 18 × 18 pt (36 × 36 px) de l'icône de barre, en gabarit (template) pour la barre des menus.
pub fn icone_barre(vue: &Vue) -> Id {
    let (rep, img) = bitmap_dessin(vue, 18.0, 18.0, 2.0, None);
    let _ = rep;
    send!((), img, "setTemplate:", bool: true);
    img
}

/// Icône de barre en couleur (hors gabarit) : « Couleur par fournisseur ».
pub fn icone_barre_couleur(vue: &Vue) -> Id {
    let (_rep, img) = bitmap_dessin(vue, 18.0, 18.0, 2.0, None);
    send!((), img, "setTemplate:", bool: false);
    img
}

/// Dessine `vue` (origine en haut) dans un bitmap `l × h` pt à l'échelle `k`, fond facultatif.
fn bitmap_dessin(vue: &Vue, l: f64, h: f64, k: f64, fond: Option<Coul>) -> (Id, Id) {
    let rep = send!(Id, m0(cls("NSBitmapImageRep"), "alloc"),
        "initWithBitmapDataPlanes:pixelsWide:pixelsHigh:bitsPerSample:samplesPerPixel:hasAlpha:isPlanar:colorSpaceName:bytesPerRow:bitsPerPixel:",
        *mut c_void: std::ptr::null_mut(), isize: (l * k) as isize, isize: (h * k) as isize, isize: 8, isize: 4, bool: true, bool: false,
        Id: nss("NSCalibratedRGBColorSpace"), isize: 0, isize: 0);
    send!((), rep, "setSize:", NSSize: NSSize { w: l, h });
    let ctx = m1(cls("NSGraphicsContext"), "graphicsContextWithBitmapImageRep:", rep);
    let cg = cls("NSGraphicsContext");
    m0(cg, "saveGraphicsState");
    m1(cg, "setCurrentContext:", ctx);
    if let Some(f) = fond {
        m0(couleur(f), "setFill");
        remplir(rect(0.0, 0.0, l, h), 2);
    }
    dessiner_ops(&vue.ops, false, h);
    m0(ctx, "flushGraphics");
    m0(cg, "restoreGraphicsState");
    let img = send!(Id, m0(cls("NSImage"), "alloc"), "initWithSize:", NSSize: NSSize { w: l, h });
    m1(img, "addRepresentation:", rep);
    (rep, img)
}

/// Contraste moyen d'une icône de barre sur un fond uni : écart de luminance, moyenné sur les pixels, entre
/// l'image avec les barres et la même image sans barres (rendu hors écran à 4×). Rend (écart absolu moyen,
/// écart signé moyen : positif = les barres éclaircissent le fond).
pub fn contraste_icone(vue: &Vue, fond: (f64, f64, f64)) -> (f64, f64) {
    let pixels = |v: &Vue| -> Option<(usize, Vec<f64>)> {
        let (rep, _) = bitmap_dessin(v, 18.0, 18.0, 4.0, Some(carte::c(Base::Rgb(fond.0, fond.1, fond.2))));
        let (w, h) = (send!(isize, rep, "pixelsWide") as usize, send!(isize, rep, "pixelsHigh") as usize);
        let pas = send!(isize, rep, "bytesPerRow") as usize;
        let octets = send!(isize, rep, "samplesPerPixel") as usize;
        let data = send!(*const u8, rep, "bitmapData");
        if data.is_null() || octets < 3 {
            return None;
        }
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                // SAFETY : (x, y) reste dans le bitmap de `w × h` pixels, `pas` octets par ligne.
                let p = unsafe { std::slice::from_raw_parts(data.add(y * pas + x * octets), octets) };
                out.push(0.2126 * p[0] as f64 / 255.0 + 0.7152 * p[1] as f64 / 255.0 + 0.0722 * p[2] as f64 / 255.0);
            }
        }
        Some((w * h, out))
    };
    let (Some((n, a)), Some((_, b))) = (pixels(vue), pixels(&Vue { h: vue.h, ops: vec![], zones: vec![] })) else { return (0.0, 0.0) };
    let (mut abs, mut signe) = (0.0, 0.0);
    for (x, y) in a.iter().zip(&b) {
        abs += (x - y).abs();
        signe += x - y;
    }
    (abs / n as f64, signe / n as f64)
}

/// PNG de l'icône (agrandie ×8 sur fond clair/sombre) pour contrôle visuel.
pub fn png_icone(vue: &Vue, sombre: bool, chemin: &str) -> Result<(), String> {
    let (fond, encre) = if sombre { ((0.16, 0.16, 0.18), 1.0) } else { ((0.93, 0.93, 0.95), 0.0) };
    // L'icône est dessinée en noir (gabarit) : sur fond sombre, on la repeint en blanc.
    let mut v = vue.clone();
    if encre > 0.5 {
        for o in &mut v.ops {
            if let Op::Jauge { piste, plein, contour, .. } = o {
                piste.base = Base::Blanc;
                plein.base = Base::Blanc;
                if let Some(c) = contour {
                    c.base = Base::Blanc;
                }
            }
        }
    }
    let (rep, _) = bitmap_dessin(&v, 18.0, 18.0, 8.0, Some(carte::c(Base::Rgb(fond.0, fond.1, fond.2))));
    ecrire_png(rep, chemin)
}
