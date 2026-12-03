//! grignote — tableau des dépenses du parc.
//!
//! Lit `vue.json`, produit par `the collector vue` (fleet-tools, timer web-host 30 min), et sert
//! une page unique : 4 catégories (Cloud, Frontier, Tokens, Services), utilisé / restant / limite
//! sur la même carte, périodes Récent / 7 j / 30 j / mois. Aucune écriture, aucune base.
//!
//! Socle du parc (docs) : `oidc_gate.rs` v4 repris de grignote
//! (PKCE, groupe exigé, porte de secours), thème Auto/Clair/Sombre, FR/EN, pied de page CMP, analytics.
//! Serveur HTTP/1.1 écrit à la main (src/http.rs), un fil par connexion.

mod b64;
mod http;
mod oidc_gate;
mod scrypt;

use oidc_gate::{App, Decision};
use serde_json::json;
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;

struct Etat {
    porte: oidc_gate::Porte,
    vue: std::path::PathBuf,
}

/// Chemins servis sans session : Safari va chercher l'icône d'écran d'accueil HORS de la
/// session de navigation ; derrière la porte il recevrait une 302 et poserait une tuile vide.
const PUBLICS: [&str; 8] = ["/healthz", "/api/alertes", "/api/barre", "/apple-touch-icon.png", "/apple-touch-icon-precomposed.png",
    "/icon-512.png", "/manifest.webmanifest", "/favicon.ico"];

const PERIME_S: u64 = 2 * 3600; // relevé toutes les 30 min : au-delà de 2 h, bandeau « données périmées »

fn statique(chemin: &str) -> Option<(&'static str, &'static [u8])> {
    let svg = "image/svg+xml";
    Some(match chemin {
        "/" | "/index.html" => ("text/html; charset=utf-8", include_bytes!("../static/index.html")),
        "/static/app.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/app.js")),
        "/static/grignote.css" => ("text/css; charset=utf-8", include_bytes!("../static/grignote.css")),
        "/static/theme.css" => ("text/css; charset=utf-8", include_bytes!("../static/theme.css")),
        "/static/theme.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/theme.js")),
        "/static/i18n.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/i18n.js")),
        "/static/session.js" => ("text/javascript; charset=utf-8", include_bytes!("../static/session.js")),
        "/favicon.ico" => (svg, include_bytes!("../static/favicon.svg")),
        // Écran d'accueil iOS : PNG à une vraie URL, servi sans session (docs…).
        "/apple-touch-icon.png" | "/apple-touch-icon-precomposed.png" => ("image/png", include_bytes!("../static/apple-touch-icon.png")),
        "/icon-512.png" => ("image/png", include_bytes!("../static/icon-512.png")),
        "/manifest.webmanifest" => ("application/manifest+json", include_bytes!("../static/manifest.webmanifest")),
        "/icons/hetzner.svg" => (svg, include_bytes!("../static/icons/hetzner.svg")),
        "/icons/ovh.svg" => (svg, include_bytes!("../static/icons/ovh.svg")),
        "/icons/infomaniak.svg" => (svg, include_bytes!("../static/icons/infomaniak.svg")),
        "/icons/claude.svg" => (svg, include_bytes!("../static/icons/claude.svg")),
        "/icons/grok.svg" => (svg, include_bytes!("../static/icons/grok.svg")),
        "/icons/gemini.svg" => (svg, include_bytes!("../static/icons/gemini.svg")),
        "/icons/openrouter.svg" => (svg, include_bytes!("../static/icons/openrouter.svg")),
        "/icons/moonshot.svg" => (svg, include_bytes!("../static/icons/moonshot.svg")),
        "/icons/deepseek.svg" => (svg, include_bytes!("../static/icons/deepseek.svg")),
        "/icons/mistral.svg" => (svg, include_bytes!("../static/icons/mistral.svg")),
        "/icons/xai.svg" => (svg, include_bytes!("../static/icons/xai.svg")),
        "/icons/claudeplatform.svg" => (svg, include_bytes!("../static/icons/claudeplatform.svg")),
        "/icons/elevenlabs.svg" => (svg, include_bytes!("../static/icons/elevenlabs.svg")),
        "/icons/huggingface.svg" => (svg, include_bytes!("../static/icons/huggingface.svg")),
        _ => return None,
    })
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
                .map(|w| json!({"libelle": w.get("libelle"), "utilise_pct": w.get("utilise_pct")})).collect();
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
            r.push(json!({"id": f.get("id"), "nom": f.get("nom"), "categorie": cat.get("id"), "fenetres": fenetres, "etat": etat,
                "conso": conso, "facture": f.get("facture").cloned().unwrap_or(serde_json::Value::Null),
                "facture_services": f.get("facture_services").cloned().unwrap_or(serde_json::Value::Null),
                "erreur": f.get("erreur").cloned().unwrap_or(serde_json::Value::Null)}));
        }
    }
    r
}

fn routes(etat: &Etat, req: &http::Requete) -> http::Sortie {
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
        // Sans session (agent grignote-alerte du Mac et de linux-laptop) : les seuls dépassements, jamais la
        // vue complète. Le filtre d'accès est dans Caddy (IP du Mac et de linux-laptop, LAN et tailnet).
        let v: serde_json::Value = match std::fs::read(&etat.vue).map_err(|e| e.to_string())
            .and_then(|c| serde_json::from_slice(&c).map_err(|e| e.to_string())) {
            Ok(v) => v,
            Err(e) => return http::Sortie::json(503, &json!({"error": format!("vue.json illisible : {e}")})),
        };
        let age = age_vue(etat);
        return http::Sortie::json(200, &json!({"maj": v.get("maj"), "vue_fraiche": age.map(|a| a <= PERIME_S).unwrap_or(false),
            "alertes": v.get("alertes").cloned().unwrap_or_else(|| json!([]))}))
            .avec("Cache-Control", "no-store".into());
    }
    if req.chemin == "/api/barre" {
        // Sans session (module de barre grignote-barre de linux-laptop, équivalent Linux de l'app CodexBar) :
        // résumé par fournisseur — fenêtres de quota (%), état utilisé/limite (€) — et alertes. Filtre
        // d'accès dans Caddy, comme /api/alertes.
        let v: serde_json::Value = match std::fs::read(&etat.vue).map_err(|e| e.to_string())
            .and_then(|c| serde_json::from_slice(&c).map_err(|e| e.to_string())) {
            Ok(v) => v,
            Err(e) => return http::Sortie::json(503, &json!({"error": format!("vue.json illisible : {e}")})),
        };
        let age = age_vue(etat);
        return http::Sortie::json(200, &json!({"maj": v.get("maj"), "vue_fraiche": age.map(|a| a <= PERIME_S).unwrap_or(false),
            "alertes": v.get("alertes").cloned().unwrap_or_else(|| json!([])), "periodes": v.get("periodes"),
            "fournisseurs": resume_barre(&v)}))
            .avec("Cache-Control", "no-store".into());
    }
    if req.chemin == "/api/vue" {
        return match std::fs::read(&etat.vue) {
            Ok(corps) => http::Sortie::brute(200, "application/json", corps)
                .avec("Cache-Control", "private, no-store".into()),
            Err(e) => http::Sortie::json(503, &json!({"error": format!("vue.json illisible : {e}")})),
        };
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
    match etat.porte.traiter(req) {
        Decision::Reponse(r) => r,
        Decision::Passe(_) => routes(etat, req),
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
    let cfg = match oidc_gate::Config::depuis_env("grignote") {
        Ok(c) => c,
        Err(e) => {
            eprintln!("grignote : configuration OIDC refusée — {e}");
            std::process::exit(2);
        }
    };
    let porte = oidc_gate::install(App { publics: PUBLICS.iter().map(|p| p.to_string()).collect() }, cfg);
    let vue = std::env::var("GRIGNOTE_VUE").unwrap_or_else(|_| "/data/vue.json".into()).into();
    let etat = Arc::new(Etat { porte, vue });
    let ecoute = TcpListener::bind(format!("0.0.0.0:{port}")).unwrap_or_else(|e| {
        eprintln!("grignote : écoute impossible sur {port} — {e}");
        std::process::exit(1);
    });
    eprintln!("grignote {} : écoute sur {port}, oidc_gate v{}, émetteur {}", env!("CARGO_PKG_VERSION"),
        oidc_gate::OIDC_GATE_VERSION, etat.porte.cfg().issuer);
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

    #[test]
    fn icones_de_toutes_les_cartes() {
        for id in ["hetzner", "ovh", "infomaniak", "claude", "grok", "gemini", "openrouter", "moonshot",
            "deepseek", "mistral", "xai", "claudeplatform", "elevenlabs", "huggingface"] {
            assert!(statique(&format!("/icons/{id}.svg")).is_some(), "{id}");
        }
        assert!(statique("/../Cargo.toml").is_none());
    }
}
