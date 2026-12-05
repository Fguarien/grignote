//! grignote — tableau de bord des dépenses et quotas LLM.
//!
//! Lit `vue.json` (écrit par un collecteur, schéma dans docs/vue-schema.md) et sert
//! une page : séparations (4 par défaut, éditables), utilisé / restant / limite sur la même carte,
//! périodes Récent / 7 j / 30 j / mois, fiche détail au clic, onglet Paramètres (comptes, séparations,
//! conservation, alertes). Seule écriture : le fichier de paramètres (src/parametres.rs). Pas de base.
//!
//! Connexion OIDC (`oidc_gate.rs` : PKCE, groupe exigé, porte de secours) ou, pour l'essai en local,
//! `GRIGNOTE_AUTH=none` ; thème Auto/Clair/Sombre, FR/EN.
//! Serveur HTTP/1.1 écrit à la main (src/http.rs), un fil par connexion.

mod b64;
mod codexbar;
mod fuseau;
mod usage;
mod http;
mod oidc_gate;
mod parametres;
mod icones_codexbar;
mod poste;
mod scrypt;

use oidc_gate::{App, Decision};
use serde_json::json;
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;

struct Etat {
    /// `None` : `GRIGNOTE_AUTH=none` (essai local, liaison loopback seulement).
    porte: Option<oidc_gate::Porte>,
    vue: std::path::PathBuf,
    /// Fichier des paramètres (volume `/params`, seul volume inscriptible).
    params: std::path::PathBuf,
    /// Sérialise lecture-modification-écriture : deux enregistrements simultanés ne se mélangent pas.
    verrou: std::sync::Mutex<()>,
    /// Dépôt du relais du poste (`/params/poste.json` : `data` est monté en lecture seule).
    poste: std::path::PathBuf,
    /// Historique serveur des fenêtres du poste (JSONL, `/params/poste-historique.jsonl`).
    poste_hist: std::path::PathBuf,
    /// Jeton porteur du relais (vide = relais fermé, 503).
    jeton_poste: String,
}

/// Chemins servis sans session : Safari va chercher l'icône d'écran d'accueil HORS de la
/// session de navigation ; derrière la porte il recevrait une 302 et poserait une tuile vide.
/// `/api/barre` et `/api/alertes` ne sont PAS publics par défaut : `OIDC_PUBLIC_PATHS=/api/barre,/api/alertes`
/// les ouvre, à ne faire que derrière un filtre réseau (reverse proxy, LAN de confiance).
const PUBLICS: [&str; 7] = ["/healthz", "/api/poste/releve", "/apple-touch-icon.png", "/apple-touch-icon-precomposed.png",
    "/icon-512.png", "/manifest.webmanifest", "/favicon.ico"];

const PERIME_S: u64 = 2 * 3600; // relevé toutes les 30 min : au-delà de 2 h, bandeau « données périmées »

const ICONES: &[(&str, &[u8])] = &[
    ("hetzner", include_bytes!("../static/icons/hetzner.svg")),
    ("ovh", include_bytes!("../static/icons/ovh.svg")),
    ("infomaniak", include_bytes!("../static/icons/infomaniak.svg")),
    ("claude", include_bytes!("../static/icons/claude.svg")),
    ("grok", include_bytes!("../static/icons/grok.svg")),
    ("gemini", include_bytes!("../static/icons/gemini.svg")),
    ("openrouter", include_bytes!("../static/icons/openrouter.svg")),
    ("moonshot", include_bytes!("../static/icons/moonshot.svg")),
    ("deepseek", include_bytes!("../static/icons/deepseek.svg")),
    ("mistral", include_bytes!("../static/icons/mistral.svg")),
    ("xai", include_bytes!("../static/icons/xai.svg")),
    ("claudeplatform", include_bytes!("../static/icons/claudeplatform.svg")),
    ("elevenlabs", include_bytes!("../static/icons/elevenlabs.svg")),
    ("huggingface", include_bytes!("../static/icons/huggingface.svg")),
    ("overview", include_bytes!("../static/icons/overview.svg")),
    ("zai", include_bytes!("../static/icons/zai.svg")),
    ("kimi", include_bytes!("../static/icons/kimi.svg")),
    ("perplexity", include_bytes!("../static/icons/perplexity.svg")),
    ("litellm", include_bytes!("../static/icons/litellm.svg")),
    ("typesafe", include_bytes!("../static/icons/typesafe.svg")),
];

fn statique(chemin: &str) -> Option<(&'static str, &'static [u8])> {
    let svg = "image/svg+xml";
    if let Some(id) = chemin.strip_prefix("/icons/").and_then(|c| c.strip_suffix(".svg")) {
        return ICONES.iter().chain(icones_codexbar::ICONES_CODEXBAR.iter()).find(|(n, _)| *n == id).map(|(_, b)| (svg, *b));
    }
    Some(match chemin {
        "/" | "/index.html" => ("text/html; charset=utf-8", include_bytes!("../static/index.html")),
        "/static/catalogue-codexbar.json" => ("application/json; charset=utf-8", include_bytes!("../static/catalogue-codexbar.json")),
        "/static/app.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/app.js")),
        "/static/grignote.css" => ("text/css; charset=utf-8", include_bytes!("../static/grignote.css")),
        "/static/theme.css" => ("text/css; charset=utf-8", include_bytes!("../static/theme.css")),
        "/static/dict-codexbar.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/dict-codexbar.js")),
        "/static/usage.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/usage.js")),
        "/static/parametres.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/parametres.js")),
        "/static/theme.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/theme.js")),
        "/static/i18n.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/i18n.js")),
        "/static/session.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/session.js")),
        "/favicon.ico" => (svg, include_bytes!("../static/favicon.svg")),
        // Écran d'accueil iOS : PNG à une vraie URL, servi sans session (docs…).
        "/apple-touch-icon.png" | "/apple-touch-icon-precomposed.png" => ("image/png", include_bytes!("../static/apple-touch-icon.png")),
        "/icon-512.png" => ("image/png", include_bytes!("../static/icon-512.png")),
        "/manifest.webmanifest" => ("application/manifest+json", include_bytes!("../static/manifest.webmanifest")),
        _ => return None,
    })
}

/// Vue effective : paramètres appliqués, relais du poste fusionné (s'il est frais), rythme calculé.
fn vue_effective(etat: &Etat, v: &serde_json::Value, fuseau: &str) -> serde_json::Value {
    // Le relais se fusionne AVANT les paramètres : une carte qu'il crée est ensuite classée, nommée,
    // masquée ou supprimée comme toutes les autres.
    let now = maintenant();
    let mut brute = v.clone();
    if let Some(p) = poste::lire(&etat.poste) {
        poste::fusionner(&mut brute, &p, now);
    }
    let mut eff = parametres::appliquer(&brute, &lire_params(etat).0);
    codexbar::enrichir_tz(&mut eff, now, fuseau);
    let visibles: Vec<String> = eff["categories"].as_array().into_iter().flatten().flat_map(|c| c["fournisseurs"].as_array().into_iter().flatten())
        .filter_map(|f| f["id"].as_str().map(String::from)).collect();
    if let Some(u) = eff.get_mut("usage") {
        usage::fusionner_fenetres_poste(u, &poste::historique_lire(&etat.poste_hist), &visibles, now, fuseau);
        usage::fusionner_live(u, &lire_live(etat), &visibles, now);
    }
    codexbar::normaliser_erreurs(&mut eff);
    eff
}

/// `live.json` écrit chaque minute par the collector (jetons/minute, LiteLLM) à côté de `vue.json`.
fn lire_live(etat: &Etat) -> serde_json::Value {
    etat.vue.parent().map(|d| d.join("live.json")).and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(serde_json::Value::Null)
}

/// `?fuseau=<IANA>` : défaut Europe/Brussels, nom hors table -> 400.
fn fuseau_demande(req: &http::Requete) -> Result<String, http::Sortie> {
    match req.param("fuseau").filter(|x| !x.is_empty()) {
        None => Ok(fuseau::DEFAUT.to_string()),
        Some(n) if fuseau::valide(&n) => Ok(n),
        Some(n) => Err(http::Sortie::json(400, &json!({"error": "fuseau inconnu", "fuseau": n.chars().take(60).collect::<String>(),
            "pris_en_charge": fuseau::pris_en_charge()}))),
    }
}

fn poste_releve(etat: &Etat, req: &http::Requete) -> http::Sortie {
    if req.methode != "POST" {
        return http::Sortie::json(405, &json!({"error": "POST"})).avec("Allow", "POST".into());
    }
    if etat.jeton_poste.is_empty() {
        return http::Sortie::json(503, &json!({"error": "relais fermé : GRIGNOTE_POSTE_TOKEN absent"}));
    }
    if !poste::jeton_valide(req.entete("Authorization"), &etat.jeton_poste) {
        return http::Sortie::json(401, &json!({"error": "jeton requis"})).avec("WWW-Authenticate", "Bearer".into());
    }
    if !req.entete("Content-Type").is_some_and(|v| v.to_ascii_lowercase().starts_with("application/json")) {
        return http::Sortie::json(415, &json!({"error": "Content-Type application/json requis"}));
    }
    let doc = match poste::valider(&req.corps) {
        Ok(d) => d,
        Err(e) => return http::Sortie::json(422, &json!({"error": e})),
    };
    let _g = etat.verrou.lock().unwrap_or_else(|e| e.into_inner());
    let conservation_s = i64::from(lire_params(etat).0.conservation_jours) * 86400;
    if let Err(e) = poste::historique_ajouter(&etat.poste_hist, &doc, maintenant(), conservation_s) {
        eprintln!("grignote : historique des fenêtres du poste impossible — {e}");
    }
    if let Err(e) = poste::ecrire(&etat.poste, &doc) {
        eprintln!("grignote : dépôt du poste impossible — {e}");
        return http::Sortie::json(500, &json!({"error": "écriture impossible, voir les journaux du conteneur"}));
    }
    let n = doc["fournisseurs"].as_array().map(|a| a.len()).unwrap_or(0);
    eprintln!("grignote : relais du poste {} : {n} fournisseur(s), maj {}", doc["source"], doc["maj"]);
    http::Sortie::json(200, &json!({"ok": true, "fournisseurs": n})).avec("Cache-Control", "no-store".into())
}

fn maintenant() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn age_vue(etat: &Etat) -> Option<u64> {
    let m = std::fs::metadata(&etat.vue).ok()?.modified().ok()?;
    std::time::SystemTime::now().duration_since(m).ok().map(|d| d.as_secs())
}

/// Résumé de barre : pour chaque fournisseur qui a des fenêtres de quota ou un état chiffré, son nom,
/// ses fenêtres (libellé, % utilisé) et son état (utilisé, limite, libellé). Rien d'autre de la vue.
fn resume_barre(v: &serde_json::Value) -> Vec<serde_json::Value> {
    let mut r = Vec::new();
    for cat in v.get("categories").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
        for f in cat.get("fournisseurs").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
            let fenetres: Vec<serde_json::Value> = f.get("fenetres").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[])
                .iter().filter(|w| w.get("utilise_pct").and_then(|x| x.as_f64()).is_some())
                .map(|w| {
                    let mut o = json!({"libelle": w.get("libelle"), "utilise_pct": w.get("utilise_pct")});
                    // Ajouts CodexBar (README § /api/barre) : tous optionnels, aucun champ retiré.
                    for k in ["restant_pct", "remise", "duree_min", "genre", "attendu_pct", "ecart_pct", "tient_jusqu_a_remise", "epuise_dans_s", "remise_dans_s"] {
                        if let Some(x) = w.get(k).filter(|x| !x.is_null()) {
                            o[k] = x.clone();
                        }
                    }
                    o
                }).collect();
            let e = &f["etat"];
            let etat = if e.get("limite").and_then(|x| x.as_f64()).is_some() {
                json!({"utilise": e.get("utilise"), "limite": e.get("limite"), "libelle": e.get("libelle")})
            } else {
                serde_json::Value::Null
            };
            // Consommation par période (€) : le panneau de barre affiche totaux et détail par période.
            let mut conso = serde_json::Map::new();
            for (k, p) in f.get("conso").and_then(|x| x.as_object()).into_iter().flatten() {
                if let Some(eur) = p.get("eur").and_then(|x| x.as_f64()) {
                    conso.insert(k.clone(), json!(eur));
                }
            }
            // Tous les fournisseurs de la vue, même muets : un abonnement non relevé (Gemini, Grok) doit
            // rester visible avec son erreur, pas disparaître du panneau.
            let mut o = json!({"id": f.get("id"), "nom": f.get("nom"), "categorie": cat.get("id"), "fenetres": fenetres, "etat": etat,
                "conso": conso, "facture": f.get("facture").cloned().unwrap_or(serde_json::Value::Null),
                "facture_services": f.get("facture_services").cloned().unwrap_or(serde_json::Value::Null),
                "erreur": f.get("erreur").cloned().unwrap_or(serde_json::Value::Null)});
            for k in ["compte", "plan", "maj", "couleur", "jetons", "renouvellement", "credits_remise", "jours_couverts", "tarification", "icone", "cout", "lignes", "source", "solde"] {
                if let Some(x) = f.get(k).filter(|x| !x.is_null()) {
                    o[k] = x.clone();
                }
            }
            // Passerelle (LiteLLM) : trafic de tout le proxy, déjà compté dans les cartes des fournisseurs.
            if f.get("passerelle").is_some_and(|p| !p.is_null()) {
                let mut trafic = serde_json::Map::new();
                for (k, p) in f.get("conso").and_then(|x| x.as_object()).into_iter().flatten() {
                    trafic.insert(k.clone(), json!({"eur": p.get("eur"), "requetes": p.get("requetes"),
                        "echecs": p.get("echecs"), "jetons": p.get("jetons")}));
                }
                let modeles: Vec<serde_json::Value> = f.get("modeles").and_then(|x| x.as_array()).map(|a| a.iter().take(10).cloned().collect()).unwrap_or_default();
                o["passerelle"] = json!({"inclus_dans_fournisseurs": true, "trafic": trafic, "modeles": modeles});
            }
            r.push(o);
        }
    }
    r
}

/// `vue.json` lu et décodé, ou la réponse 503 prête à servir.
fn lire_vue(etat: &Etat) -> Result<serde_json::Value, http::Sortie> {
    std::fs::read(&etat.vue).map_err(|e| e.to_string())
        .and_then(|c| serde_json::from_slice(&c).map_err(|e| e.to_string()))
        .map_err(|e| http::Sortie::json(503, &json!({"error": format!("vue.json illisible : {e}")})))
}

/// Paramètres courants ; fichier invalide → défauts ET le message (jamais un défaut silencieux).
fn lire_params(etat: &Etat) -> (parametres::Parametres, Option<String>) {
    match parametres::charger(&etat.params) {
        Ok(p) => (p, None),
        Err(e) => (parametres::Parametres::default(), Some(e)),
    }
}

/// Accès en écriture : une vraie session OIDC (ou de secours), jamais un appel de service, jamais
/// un appel sans session. Le CSRF se ferme par le type de contenu JSON (un formulaire inter-sites
/// ne peut pas l'envoyer sans préalable CORS, que l'appli ne répond pas) et `Sec-Fetch-Site`.
fn ecriture_permise(req: &http::Requete, user: Option<&serde_json::Value>) -> Result<(), http::Sortie> {
    let Some(u) = user.filter(|u| u.get("service").and_then(|x| x.as_bool()) != Some(true)) else {
        return Err(http::Sortie::json(401, &json!({"error": "session requise"})));
    };
    let _ = u;
    if req.entete("Sec-Fetch-Site").is_some_and(|v| v == "cross-site") {
        return Err(http::Sortie::json(403, &json!({"error": "requête inter-sites refusée"})));
    }
    if !req.entete("Content-Type").is_some_and(|v| v.to_ascii_lowercase().starts_with("application/json")) {
        return Err(http::Sortie::json(415, &json!({"error": "Content-Type application/json requis"})));
    }
    Ok(())
}

fn parametres_get(etat: &Etat) -> http::Sortie {
    let vue = match lire_vue(etat) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (p, avertissement) = lire_params(etat);
    http::Sortie::json(200, &json!({"parametres": p.to_json(), "catalogue": parametres::catalogue(&vue, &p),
        "avertissement": avertissement, "vue_maj": vue.get("maj"), "periodes": vue.get("periodes")}))
        .avec("Cache-Control", "private, no-store".into())
}

fn parametres_put(etat: &Etat, req: &http::Requete, user: Option<&serde_json::Value>) -> http::Sortie {
    if let Err(r) = ecriture_permise(req, user) {
        return r;
    }
    let doc: serde_json::Value = match serde_json::from_slice(&req.corps) {
        Ok(d) => d,
        Err(e) => return http::Sortie::json(400, &json!({"error": format!("JSON illisible : {e}")})),
    };
    let mut neuf = match parametres::depuis_json(&doc) {
        Ok(p) => p,
        Err(e) => return http::Sortie::json(422, &json!({"error": e})),
    };
    let _g = etat.verrou.lock().unwrap_or_else(|e| e.into_inner());
    // Fichier invalide : l'enregistrement le remplace (c'est la sortie de l'état « défauts affichés »).
    let courante = parametres::charger(&etat.params).map(|p| p.revision).unwrap_or(0);
    let base = doc.get("revision").and_then(|x| x.as_u64());
    if base != Some(courante) {
        return http::Sortie::json(409, &json!({"error": "les paramètres ont changé depuis votre lecture : rechargez la page", "revision": courante}));
    }
    neuf.revision = courante + 1;
    neuf.maj = parametres::horodatage_maintenant();
    if let Err(e) = parametres::sauver(&etat.params, &neuf) {
        eprintln!("grignote : enregistrement des paramètres impossible — {e}");
        return http::Sortie::json(500, &json!({"error": "enregistrement impossible, voir les journaux du conteneur"}));
    }
    let nom = user.and_then(|u| u.get("email").or_else(|| u.get("name"))).and_then(|x| x.as_str()).unwrap_or("?");
    eprintln!("grignote : paramètres enregistrés (révision {}) par {nom}", neuf.revision);
    let vue = lire_vue(etat).unwrap_or(serde_json::Value::Null);
    http::Sortie::json(200, &json!({"parametres": neuf.to_json(), "catalogue": parametres::catalogue(&vue, &neuf)}))
        .avec("Cache-Control", "private, no-store".into())
}

/// Séparations dans l'ordre choisi, avec leurs comptes (ids) : de quoi regrouper sans relire la vue.
fn resume_categories(v: &serde_json::Value) -> Vec<serde_json::Value> {
    v.get("categories").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]).iter().enumerate().map(|(i, c)| json!({
        "id": c.get("id"), "ordre": i, "nom_fr": c.get("nom_fr"), "nom_en": c.get("nom_en"),
        "fournisseurs": c.get("fournisseurs").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|f| f.get("id").cloned()).collect::<Vec<_>>()).unwrap_or_default(),
    })).collect()
}

fn routes(etat: &Etat, req: &http::Requete, user: Option<&serde_json::Value>) -> http::Sortie {
    if req.chemin == "/api/poste/releve" {
        return poste_releve(etat, req);
    }
    if req.chemin == "/api/parametres" {
        return match req.methode.as_str() {
            "GET" | "HEAD" => parametres_get(etat),
            "PUT" => parametres_put(etat, req, user),
            _ => http::Sortie::json(405, &json!({"error": "GET ou PUT"})).avec("Allow", "GET, PUT".into()),
        };
    }
    if req.methode != "GET" && req.methode != "HEAD" {
        return http::Sortie::json(405, &json!({"error": "lecture seule"}));
    }
    if req.chemin == "/healthz" {
        // Public : l'âge des données, jamais leur contenu.
        let age = age_vue(etat);
        return http::Sortie::json(200, &json!({"ok": true, "vue_age_s": age,
            "vue_fraiche": age.map(|a| a <= PERIME_S).unwrap_or(false)}));
    }
    if req.chemin == "/api/alertes" {
        // Sans session si `OIDC_PUBLIC_PATHS` l'ouvre (agents d'alerte) : les seuls dépassements, jamais la
        // vue complète. Le filtre d'accès est alors à poser dans le reverse proxy.
        // Alertes du relevé + règles de l'utilisateur ; celles des comptes masqués ou supprimés se taisent.
        let v = match lire_vue(etat) {
            Ok(v) => v,
            Err(r) => return r,
        };
        let eff = parametres::appliquer(&v, &lire_params(etat).0);
        let age = age_vue(etat);
        return http::Sortie::json(200, &json!({"maj": eff.get("maj"), "vue_fraiche": age.map(|a| a <= PERIME_S).unwrap_or(false),
            "alertes": eff.get("alertes").cloned().unwrap_or_else(|| json!([]))}))
            .avec("Cache-Control", "no-store".into());
    }
    if req.chemin == "/api/barre" {
        // Sans session si `OIDC_PUBLIC_PATHS` l'ouvre (app Mac grignote-menu) : résumé par
        // fournisseur — fenêtres de quota (%), état utilisé/limite (€) — et alertes. Filtre d'accès à poser dans
        // le reverse proxy, comme pour /api/alertes. Les séparations, noms, masques et suppressions des paramètres sont
        // APPLIQUÉS : `fournisseurs[].categorie` porte l'id de la séparation effective (les quatre
        // d'origine tant que rien n'est changé) ; `categories` donne leur ordre et leurs noms ; les
        // comptes masqués sont absents de `fournisseurs` et listés dans `masques`.
        let v = match lire_vue(etat) {
            Ok(v) => v,
            Err(r) => return r,
        };
        let fz = match fuseau_demande(req) { Ok(f) => f, Err(r) => return r };
        let eff = vue_effective(etat, &v, &fz);
        let age = age_vue(etat);
        return http::Sortie::json(200, &json!({"maj": eff.get("maj"), "vue_fraiche": age.map(|a| a <= PERIME_S).unwrap_or(false),
            "depenses": eff.get("depenses"), "usage": eff.get("usage"), "taux": eff.get("taux"),
            "alertes": eff.get("alertes").cloned().unwrap_or_else(|| json!([])), "periodes": eff.get("periodes"),
            "fournisseurs": resume_barre(&eff), "categories": resume_categories(&eff), "masques": eff.get("masques"),
            "parametres_revision": eff.get("parametres_revision")}))
            .avec("Cache-Control", "no-store".into());
    }
    if req.chemin == "/api/vue" {
        // Vue effective (séparations, masques, noms, alertes des paramètres appliqués) ; `?brut=1` =
        // vue.json tel que le relevé l'écrit.
        if req.param("brut").as_deref() == Some("1") {
            return match std::fs::read(&etat.vue) {
                Ok(corps) => http::Sortie::brute(200, "application/json", corps).avec("Cache-Control", "private, no-store".into()),
                Err(e) => http::Sortie::json(503, &json!({"error": format!("vue.json illisible : {e}")})),
            };
        }
        let v = match lire_vue(etat) {
            Ok(v) => v,
            Err(r) => return r,
        };
        let fz = match fuseau_demande(req) { Ok(f) => f, Err(r) => return r };
        let mut eff = vue_effective(etat, &v, &fz);
        eff["version_app"] = json!(env!("CARGO_PKG_VERSION"));
        return http::Sortie::json(200, &eff).avec("Cache-Control", "private, no-store".into());
    }
    match statique(&req.chemin) {
        Some((t, corps)) => {
            let cache = if req.chemin.starts_with("/icons/") { "private, max-age=86400" } else { "private, no-cache" };
            http::Sortie::brute(200, t, corps.to_vec()).avec("Cache-Control", cache.into())
        }
        None => http::Sortie::json(404, &json!({"error": "introuvable"})),
    }
}

fn servir(etat: &Etat, req: &http::Requete) -> http::Sortie {
    let Some(porte) = &etat.porte else {
        // GRIGNOTE_AUTH=none : tout le monde est l'administrateur local.
        let local = json!({"email": "local", "name": "local", "authorized": true});
        return match req.chemin.as_str() {
            "/auth/me" => http::Sortie::json(200, &local),
            "/auth/login" | "/auth/logout" => http::Sortie::json(302, &json!({})).avec("Location", "/".into()),
            _ => routes(etat, req, Some(&local)),
        };
    };
    match porte.traiter(req) {
        Decision::Reponse(r) => r,
        Decision::Passe(u) => routes(etat, req, u.as_ref()),
    }
}

fn connexion(etat: &Etat, mut flux: std::net::TcpStream) {
    let _ = flux.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = flux.set_write_timeout(Some(Duration::from_secs(15)));
    let pair = flux.peer_addr().map(|a| a.ip().to_string()).unwrap_or_default();
    let req = match http::lire_requete(&mut flux, pair) {
        Ok(r) => r,
        Err(e) => {
            if e.kind() == std::io::ErrorKind::InvalidData {
                let _ = http::ecrire(&mut flux, &http::Sortie::json(400, &json!({"error": e.to_string()})), true);
            }
            return;
        }
    };
    let sortie = servir(etat, &req);
    let _ = http::ecrire(&mut flux, &sortie, req.methode != "HEAD");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
    if args.get(1).map(String::as_str) == Some("--sante") {
        // Healthcheck Docker : l'image n'embarque ni curl ni wget.
        let ok = http::requete("GET", &format!("http://127.0.0.1:{port}/healthz"), &[], None, Duration::from_secs(3))
            .map(|r| r.statut == 200).unwrap_or(false);
        std::process::exit(if ok { 0 } else { 1 });
    }
    let bind = std::env::var("GRIGNOTE_BIND").unwrap_or_else(|_| "0.0.0.0".into());
    let porte = if std::env::var("GRIGNOTE_AUTH").as_deref() == Ok("none") {
        if bind != "127.0.0.1" && bind != "::1" && bind != "localhost" {
            eprintln!("grignote : GRIGNOTE_AUTH=none exige GRIGNOTE_BIND=127.0.0.1 (jamais d'appli sans connexion hors boucle locale)");
            std::process::exit(2);
        }
        eprintln!("grignote : AUCUNE authentification (GRIGNOTE_AUTH=none, liaison locale)");
        None
    } else {
        let cfg = match oidc_gate::Config::depuis_env("grignote") {
            Ok(c) => c,
            Err(e) => {
                eprintln!("grignote : configuration OIDC refusée — {e}");
                std::process::exit(2);
            }
        };
        Some(oidc_gate::install(App { publics: PUBLICS.iter().map(|p| p.to_string()).collect() }, cfg))
    };
    let vue = std::env::var("GRIGNOTE_VUE").unwrap_or_else(|_| "/data/vue.json".into()).into();
    let params = std::env::var("GRIGNOTE_PARAMS").unwrap_or_else(|_| "/params/parametres.json".into()).into();
    let poste = std::env::var("GRIGNOTE_POSTE").unwrap_or_else(|_| "/params/poste.json".into()).into();
    let jeton_poste = std::env::var("GRIGNOTE_POSTE_TOKEN").unwrap_or_default();
    let poste_hist = std::env::var("GRIGNOTE_POSTE_HISTORIQUE").unwrap_or_else(|_| "/params/poste-historique.jsonl".into()).into();
    let etat = Arc::new(Etat { porte, vue, params, verrou: std::sync::Mutex::new(()), poste, poste_hist, jeton_poste });
    let ecoute = TcpListener::bind(format!("{bind}:{port}")).unwrap_or_else(|e| {
        eprintln!("grignote : écoute impossible sur {port} — {e}");
        std::process::exit(1);
    });
    match &etat.porte {
        Some(p) => eprintln!("grignote {} : écoute sur {bind}:{port}, oidc_gate v{}, émetteur {}", env!("CARGO_PKG_VERSION"),
            oidc_gate::OIDC_GATE_VERSION, p.cfg().issuer),
        None => eprintln!("grignote {} : écoute sur {bind}:{port}, sans authentification", env!("CARGO_PKG_VERSION")),
    }
    for flux in ecoute.incoming().flatten() {
        let etat = etat.clone();
        std::thread::spawn(move || connexion(&etat, flux));
    }
}

#[cfg(test)]
mod tests_app {
    use super::*;

    #[test]
    fn resume_barre_garde_quotas_et_etats_chiffres() {
        let v = json!({"categories": [
            {"id": "ia", "fournisseurs": [
                {"id": "claude", "nom": "Claude", "fenetres": [{"libelle": "5 h", "utilise_pct": 42.0, "reset": "x"}], "etat": {}},
                {"id": "vide", "nom": "Vide", "fenetres": [], "etat": {"libelle": "n/d"}},
                {"id": "grok", "nom": "Grok", "fenetres": [], "etat": null, "conso": {"mois": {"eur": 2.73, "jetons": 0}}}]},
            {"id": "cloud", "fournisseurs": [
                {"id": "ovh", "nom": "OVHcloud", "etat": {"utilise": 61.5, "limite": 60.0, "libelle": "61,50 €", "secret": "non"}}]}]});
        let r = resume_barre(&v);
        assert_eq!(r.len(), 4);
        assert_eq!(r[0]["fenetres"][0]["utilise_pct"], 42.0);
        assert_eq!(r[2]["conso"]["mois"], 2.73);
        assert!(r[0]["fenetres"][0].get("reset").is_none());
        assert_eq!(r[3]["etat"]["limite"], 60.0);
        assert!(r[3]["etat"].get("secret").is_none());
    }

    fn requete(entetes: &[(&str, &str)]) -> http::Requete {
        http::Requete { methode: "PUT".into(), chemin: "/api/parametres".into(), requete: String::new(),
            entetes: entetes.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), corps: Vec::new(), pair: "127.0.0.1".into() }
    }

    #[test]
    fn parametre_fuseau_defaut_valide_ou_400() {
        let avec = |q: &str| { let mut r = requete(&[]); r.requete = q.into(); r };
        assert_eq!(fuseau_demande(&avec("")).ok().unwrap(), "Europe/Brussels");
        assert_eq!(fuseau_demande(&avec("fuseau=America%2FLos_Angeles")).ok().unwrap(), "America/Los_Angeles");
        for mauvais in ["fuseau=Mars%2FOlympus", "fuseau=..%2F..%2Fetc", "fuseau=%3Cscript%3E"] {
            let e = fuseau_demande(&avec(mauvais)).err().expect("refusé");
            assert_eq!(e.statut, 400, "{mauvais}");
        }
    }

    #[test]
    fn resume_barre_expose_la_passerelle() {
        let vue = json!({"categories": [{"id": "services", "fournisseurs": [
            {"id": "litellm", "nom": "LiteLLM", "fenetres": [], "etat": null, "passerelle": {"inclus_dans_fournisseurs": true},
             "conso": {"30j": {"eur": 9.0, "requetes": 5, "echecs": 1, "jetons": 99}},
             "modeles": [{"modele": "a", "eur": 2.0, "requetes": 3, "echecs": 0}],
             "lignes": [{"libelle": "Personal spend", "valeur": "$0.0019"}]}]}]});
        let r = resume_barre(&vue);
        assert_eq!(r[0]["passerelle"]["inclus_dans_fournisseurs"], true);
        assert_eq!(r[0]["passerelle"]["trafic"]["30j"]["echecs"], 1);
        assert_eq!(r[0]["passerelle"]["modeles"][0]["modele"], "a");
        assert_eq!(r[0]["lignes"][0]["libelle"], "Personal spend");
    }

    #[test]
    fn catalogue_codexbar_complet_sans_opencode() {
        let cat: Vec<serde_json::Value> = serde_json::from_slice(include_bytes!("../static/catalogue-codexbar.json")).unwrap();
        assert!(cat.len() >= 100, "{}", cat.len());
        let ids: Vec<&str> = cat.iter().map(|c| c["id"].as_str().unwrap()).collect();
        let mut tri = ids.clone();
        tri.sort();
        tri.dedup();
        assert_eq!(tri.len(), ids.len(), "ids uniques");
        assert!(!ids.iter().any(|i| i.starts_with("opencode")));
        assert_eq!(ids[0], "codex"); // ordre de CodexBar
        for c in &cat {
            assert!(c["nom"].as_str().is_some_and(|n| !n.is_empty()));
            assert!(c["activation"].as_str().is_some_and(|a| a.contains("\"enabled\": true")));
            let id = c["id"].as_str().unwrap();
            if c["icone"] == true {
                assert!(statique(&format!("/icons/{id}.svg")).is_some(), "icône {id} non servie");
            }
        }
        let ds = cat.iter().find(|c| c["id"] == "deepseek").unwrap();
        assert_eq!(ds["variables"][0], "DEEPSEEK_API_KEY");
        assert_eq!(ds["nom"], "DeepSeek");
        assert!(statique("/static/catalogue-codexbar.json").is_some());
    }

    #[test]
    fn resume_barre_ajoute_les_champs_codexbar_sans_rien_retirer() {
        let v = json!({"categories": [{"id": "frontier", "fournisseurs": [
            {"id": "claude", "nom": "Claude", "compte": "a@b.c", "plan": "Max 20x", "maj": "2026-12-04T10:00:00Z",
             "jetons": {"aujourdhui": 5, "30j": 9}, "tarification": "tarife", "jours_couverts": 3,
             "fenetres": [{"libelle": "Weekly", "utilise_pct": 68.0, "restant_pct": 32.0, "remise": "2026-12-06T08:12:57Z",
                           "duree_min": 10080, "ecart_pct": -4.0, "tient_jusqu_a_remise": true, "interne": "x"}]}]}]});
        let r = resume_barre(&v);
        assert_eq!(r[0]["compte"], "a@b.c");
        assert_eq!(r[0]["plan"], "Max 20x");
        assert_eq!(r[0]["jetons"]["30j"], 9);
        assert_eq!(r[0]["fenetres"][0]["duree_min"], 10080);
        assert_eq!(r[0]["fenetres"][0]["ecart_pct"], -4.0);
        assert_eq!(r[0]["fenetres"][0]["utilise_pct"], 68.0);
        assert!(r[0]["fenetres"][0].get("interne").is_none());
        assert!(r[0].get("credits_remise").is_none());
    }

    #[test]
    fn ecriture_refusee_sans_session_service_ou_json() {
        let json_ok = [("Content-Type", "application/json; charset=utf-8")];
        let humain = json!({"email": "f@x", "authorized": true});
        assert!(ecriture_permise(&requete(&json_ok), Some(&humain)).is_ok());
        assert_eq!(ecriture_permise(&requete(&json_ok), None).unwrap_err().statut, 401);
        let service = json!({"service": true});
        assert_eq!(ecriture_permise(&requete(&json_ok), Some(&service)).unwrap_err().statut, 401);
        assert_eq!(ecriture_permise(&requete(&[("Content-Type", "text/plain")]), Some(&humain)).unwrap_err().statut, 415);
        assert_eq!(ecriture_permise(&requete(&[("Content-Type", "application/x-www-form-urlencoded")]), Some(&humain)).unwrap_err().statut, 415);
        let croise = [("Content-Type", "application/json"), ("Sec-Fetch-Site", "cross-site")];
        assert_eq!(ecriture_permise(&requete(&croise), Some(&humain)).unwrap_err().statut, 403);
    }

    #[test]
    fn categories_de_barre_dans_l_ordre_choisi() {
        let v = json!({"categories": [
            {"id": "b", "nom_fr": "B", "nom_en": "B", "fournisseurs": [{"id": "x"}, {"id": "y"}]},
            {"id": "a", "nom_fr": "A", "nom_en": "A", "fournisseurs": []}]});
        let r = resume_categories(&v);
        assert_eq!(r[0]["id"], "b");
        assert_eq!(r[0]["ordre"], 0);
        assert_eq!(r[0]["fournisseurs"], json!(["x", "y"]));
        assert_eq!(r[1]["ordre"], 1);
    }

    #[test]
    fn icones_de_toutes_les_cartes() {
        for id in ["hetzner", "ovh", "infomaniak", "claude", "grok", "gemini", "openrouter", "moonshot",
            "deepseek", "mistral", "xai", "claudeplatform", "elevenlabs", "huggingface"] {
            assert!(statique(&format!("/icons/{id}.svg")).is_some(), "{id}");
        }
        assert!(statique("/../Cargo.toml").is_none());
    }
}
