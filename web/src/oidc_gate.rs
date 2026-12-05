//! oidc_gate — client OIDC (Authorization Code + PKCE) pour une appli Rust sans framework :
//! testé avec Authentik, valable pour tout fournisseur OpenID Connect avec discovery
//! (Keycloak, Authelia, Zitadel…).
//!
//!     let cfg = oidc_gate::Config::depuis_env("grignote")?;
//!     let porte = oidc_gate::install(app, cfg);   // /auth/login|callback|logout|me|denied|breakglass
//!     match porte.traiter(&requete) { Decision::Passe(user) => …, Decision::Reponse(r) => r }
//!
//! CE QUE ÇA POSE (identique à la version Python)
//! - Authorization Code + PKCE S256, discovery, `state` et `nonce` vérifiés.
//! - Aucune route hors allowlist servie sans session (les statiques compris).
//! - Autorisation deny-by-default : `OIDC_REQUIRE_GROUP` refuse en 403 tout compte hors du groupe.
//! - Logout RP-initiated (`end_session_endpoint`).
//! - Cookie de session SIGNÉ (HMAC-SHA256), pas chiffré : il ne porte JAMAIS l'id_token ni
//!   l'access_token, seulement une identité déjà connue du porteur.
//! - La session survit à la révocation jusqu'à `OIDC_SESSION_MAX_AGE` (défaut 8 h), aucun refresh.
//! - Jetons de service (`OIDC_SERVICE_TOKEN` + `OIDC_SERVICE_PATHS`), comparés en temps constant.
//! - Porte de secours v4 : mêmes cinq conditions cumulatives (hash scrypt posé, IdP injoignable,
//!   réseau de confiance seul (`OIDC_BREAKGLASS_CIDRS`) et jamais l'entrée WAN (`OIDC_WAN_EDGE`), 5 échecs/IP et 20 au total par 15 min,
//!   alerte `security` à chaque succès et échec).
//!
//! ÉCART NOMMÉ avec la version Python : la signature de l'id_token n'est pas vérifiée (pas de
//! JWKS ni de crate RSA). C'est la règle 6 d'OpenID Connect Core § 3.1.3.7 : un id_token reçu
//! DIRECTEMENT du token endpoint sur TLS peut être authentifié par le certificat du serveur. Le
//! module l'impose : token endpoint en `https://` (boucle locale seule exceptée, pour les tests),
//! et `iss`, `aud`, `exp`, `nonce` restent vérifiés. Conséquence heureuse : aucun JWKS ni algorithme
//! n'est gardé en cache après un changement de fournisseur.
//! Les métadonnées sont relues au plus tard toutes les 5 min.

pub const OIDC_GATE_VERSION: u32 = 4;

use crate::{b64, http, scrypt};
use serde_json::{json, Value};
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Adresse d'entrée WAN du reverse proxy (`OIDC_WAN_EDGE`, facultative) : la porte de secours n'est
/// jamais ouverte à une requête qui en vient, même si `OIDC_BREAKGLASS_CIDRS` la couvre.
fn wan_edge() -> Option<IpAddr> {
    std::env::var("OIDC_WAN_EDGE").ok().and_then(|v| v.trim().parse().ok())
}
const DEFAULT_TRUSTED_PROXIES: &str = "127.0.0.1/32,::1/128";
const ALWAYS_PUBLIC: [&str; 5] = ["/auth/login", "/auth/callback", "/auth/logout", "/auth/denied", "/auth/breakglass"];
const METADATA_MAX_AGE: Duration = Duration::from_secs(300);
const TX_MAX_AGE: u64 = 600;

pub fn maintenant() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Comparaison en temps constant (longueur exceptée, comme `hmac.compare_digest`).
pub fn egal(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut d = 0u8;
    for (x, y) in a.iter().zip(b) {
        d |= x ^ y;
    }
    d == 0
}

// --------------------------------------------------------------------------- réseaux

#[derive(Clone, Debug)]
pub struct Reseau {
    base: u128,
    prefixe: u32,
    v4: bool,
}

fn ip_vers(ip: &IpAddr) -> (u128, bool) {
    match ip {
        IpAddr::V4(a) => (u128::from(u32::from(*a)), true),
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(v4) => (u128::from(u32::from(v4)), true),
            None => (u128::from(*a), false),
        },
    }
}

impl Reseau {
    pub fn analyser(s: &str) -> Result<Reseau, String> {
        let (adr, pre) = match s.split_once('/') {
            Some((a, p)) => (a, Some(p)),
            None => (s, None),
        };
        let ip: IpAddr = adr.trim().parse().map_err(|_| format!("réseau illisible : {s}"))?;
        let (base, v4) = ip_vers(&ip);
        let max = if v4 { 32 } else { 128 };
        let prefixe = match pre {
            Some(p) => p.trim().parse::<u32>().map_err(|_| format!("préfixe illisible : {s}"))?,
            None => max,
        };
        if prefixe > max {
            return Err(format!("préfixe hors bornes : {s}"));
        }
        Ok(Reseau { base: base & masque(prefixe, v4), prefixe, v4 })
    }

    pub fn contient(&self, ip: &IpAddr) -> bool {
        let (a, v4) = ip_vers(ip);
        v4 == self.v4 && a & masque(self.prefixe, v4) == self.base
    }
}

fn masque(prefixe: u32, v4: bool) -> u128 {
    let largeur = if v4 { 32 } else { 128 };
    if prefixe == 0 {
        return 0;
    }
    let tous: u128 = if v4 { u128::from(u32::MAX) } else { u128::MAX };
    (tous << (largeur - prefixe)) & tous
}

fn reseaux(brut: &str) -> Result<Vec<Reseau>, String> {
    brut.split(',').map(str::trim).filter(|x| !x.is_empty()).map(Reseau::analyser).collect()
}

/// IP du client réel : X-Forwarded-For lu de droite à gauche en ne sautant QUE les proxys
/// déclarés ; le pair TCP est le maillon le plus à droite. Entrée illisible : rendue telle
/// quelle (donc refusée par `ip_autorisee`).
pub fn client_ip(pair: &str, xff: &str, confiance: &[Reseau]) -> String {
    let mut chaine: Vec<String> = xff.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    chaine.push(pair.to_string());
    for saut in chaine.iter().rev() {
        match saut.parse::<IpAddr>() {
            Err(_) => return saut.clone(),
            Ok(ip) => {
                if !confiance.iter().any(|n| n.contient(&ip)) {
                    return saut.clone();
                }
            }
        }
    }
    chaine[0].clone()
}

pub fn ip_autorisee(ip: &str, cidrs: &[Reseau]) -> bool {
    let Ok(a) = ip.parse::<IpAddr>() else { return false };
    if wan_edge() == Some(a) {
        return false;
    }
    cidrs.iter().any(|n| n.contient(&a))
}

pub fn safe_next(nxt: &str) -> String {
    if !nxt.starts_with('/') || nxt.starts_with("//") || nxt.starts_with("/\\") {
        return "/".into();
    }
    nxt.to_string()
}

// --------------------------------------------------------------------------- configuration

pub struct Config {
    pub client_id: String,
    pub client_secret: String,
    pub session_secret: Vec<u8>,
    pub base_url: String,
    pub issuer: String,
    pub metadata_url: String,
    pub redirect_uri: String,
    pub scope: String,
    pub admin_group: String,
    pub require_group: String,
    pub session_max_age: u64,
    pub public_paths: Vec<String>,
    pub service_tokens: Vec<String>,
    pub service_paths: Vec<String>,
    pub service_headers: Vec<String>,
    pub breakglass_hash: String,
    pub breakglass_user: String,
    pub breakglass_mode: String,
    pub breakglass_cidrs: Vec<Reseau>,
    pub trusted_proxies: Vec<Reseau>,
    pub breakglass_max_age: u64,
    pub breakglass_alert_url: String,
    pub app_name: String,
}

fn env(nom: &str) -> Option<String> {
    std::env::var(nom).ok()
}

fn env_ou(nom: &str, defaut: &str) -> String {
    env(nom).unwrap_or_else(|| defaut.to_string())
}

fn exige(nom: &str) -> Result<String, String> {
    env(nom).filter(|v| !v.is_empty()).ok_or(format!("variable obligatoire absente : {nom}"))
}

fn liste(nom: &str) -> Vec<String> {
    env(nom).unwrap_or_default().split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
}

pub struct Hash {
    n: usize,
    r: usize,
    p: usize,
    sel: Vec<u8>,
    cle: Vec<u8>,
}

pub fn analyser_hash(h: &str) -> Result<Hash, String> {
    let p: Vec<&str> = h.split(':').collect();
    let illisible = || "OIDC_BREAKGLASS_HASH illisible (attendu scrypt:n:r:p:sel:clé)".to_string();
    if p.len() != 6 || p[0] != "scrypt" {
        return Err(illisible());
    }
    Ok(Hash {
        n: p[1].parse().map_err(|_| illisible())?,
        r: p[2].parse().map_err(|_| illisible())?,
        p: p[3].parse().map_err(|_| illisible())?,
        sel: b64::decoder(p[4]).ok_or_else(illisible)?,
        cle: b64::decoder(p[5]).ok_or_else(illisible)?,
    })
}

pub fn verifier_secours(mot: &str, h: &str) -> bool {
    let Ok(h) = analyser_hash(h) else { return false };
    match scrypt::scrypt(mot.as_bytes(), &h.sel, h.n, h.r, h.p, h.cle.len()) {
        Ok(obtenu) => egal(&obtenu, &h.cle),
        Err(_) => false,
    }
}

impl Config {
    pub fn depuis_env(slug_defaut: &str) -> Result<Config, String> {
        let slug = env("OIDC_SLUG").filter(|s| !s.is_empty()).unwrap_or_else(|| slug_defaut.to_string());
        let base_url = exige("BASE_URL")?.trim_end_matches('/').to_string();
        let issuer = env("OIDC_ISSUER").or_else(|| env("AUTHENTIK_ISSUER")).filter(|s| !s.is_empty())
            .ok_or("OIDC_ISSUER manquant (ex. https://auth.example.org/application/o/grignote)")?
            .trim_end_matches('/').to_string();
        let mut entetes: Vec<String> = liste("OIDC_SERVICE_HEADERS").into_iter().map(|h| h.to_ascii_lowercase()).collect();
        if entetes.is_empty() {
            entetes.push("x-service-token".into());
        }
        let cfg = Config {
            client_id: exige("OIDC_CLIENT_ID")?,
            client_secret: exige("OIDC_CLIENT_SECRET")?,
            session_secret: exige("SESSION_SECRET")?.into_bytes(),
            metadata_url: env_ou("OIDC_METADATA_URL", &format!("{issuer}/.well-known/openid-configuration")),
            redirect_uri: env_ou("REDIRECT_URI", &format!("{base_url}/auth/callback")),
            base_url,
            issuer,
            scope: env_ou("OIDC_SCOPE", "openid profile email groups"),
            admin_group: env_ou("OIDC_ADMIN_GROUP", ""),
            require_group: env_ou("OIDC_REQUIRE_GROUP", ""),
            session_max_age: env_ou("OIDC_SESSION_MAX_AGE", "28800").parse().map_err(|_| "OIDC_SESSION_MAX_AGE illisible")?,
            public_paths: liste("OIDC_PUBLIC_PATHS"),
            service_tokens: liste("OIDC_SERVICE_TOKEN"),
            service_paths: liste("OIDC_SERVICE_PATHS"),
            service_headers: entetes,
            breakglass_hash: env_ou("OIDC_BREAKGLASS_HASH", "").trim().to_string(),
            breakglass_user: env_ou("OIDC_BREAKGLASS_USER", "secours"),
            breakglass_mode: env_ou("OIDC_BREAKGLASS_MODE", "idp-down"),
            breakglass_cidrs: reseaux(&env_ou("OIDC_BREAKGLASS_CIDRS", ""))?,
            trusted_proxies: reseaux(&env_ou("OIDC_TRUSTED_PROXIES", DEFAULT_TRUSTED_PROXIES))?,
            breakglass_max_age: env_ou("OIDC_BREAKGLASS_MAX_AGE", "3600").parse().map_err(|_| "OIDC_BREAKGLASS_MAX_AGE illisible")?,
            breakglass_alert_url: env_ou("OIDC_BREAKGLASS_ALERT_URL", ""),
            app_name: env_ou("OIDC_APP_NAME", &slug),
        };
        cfg.valider()?;
        Ok(cfg)
    }

    pub fn valider(&self) -> Result<(), String> {
        // Un secret court se devine hors ligne à partir d'un seul cookie : refusé au démarrage.
        if self.session_secret.len() < 32 {
            return Err("SESSION_SECRET trop court (32 caractères au moins)".into());
        }
        if self.breakglass_hash.is_empty() {
            return Ok(());
        }
        if self.breakglass_mode != "idp-down" && self.breakglass_mode != "always" {
            return Err(format!("OIDC_BREAKGLASS_MODE invalide : {:?}", self.breakglass_mode));
        }
        analyser_hash(&self.breakglass_hash)?;
        if let Some(edge) = wan_edge() {
            if self.breakglass_cidrs.iter().any(|n| n.contient(&edge)) {
                return Err(format!("OIDC_BREAKGLASS_CIDRS couvre {edge} (OIDC_WAN_EDGE) : toute requête d'Internet passerait le filtre. Refusé."));
            }
        }
        Ok(())
    }
}

// --------------------------------------------------------------------------- porte

pub struct App {
    pub publics: Vec<String>,
}

pub enum Decision {
    /// Requête autorisée. `None` : route publique ; sinon l'identité (session ou service).
    Passe(Option<Value>),
    Reponse(http::Sortie),
}

struct Meta {
    authorization_endpoint: String,
    token_endpoint: String,
    userinfo_endpoint: Option<String>,
    end_session_endpoint: Option<String>,
    issuer: String,
}

pub struct Porte {
    cfg: Config,
    publics: Vec<String>,
    meta: Mutex<Option<(Instant, std::sync::Arc<Meta>)>>,
    echecs: Mutex<Vec<(Instant, String)>>,
}

pub fn install(app: App, cfg: Config) -> Porte {
    let mut publics: Vec<String> = ALWAYS_PUBLIC.iter().map(|s| s.to_string()).collect();
    publics.extend(cfg.public_paths.iter().cloned());
    publics.extend(app.publics);
    Porte { cfg, publics, meta: Mutex::new(None), echecs: Mutex::new(Vec::new()) }
}

fn json_err(statut: u16, v: Value) -> Decision {
    Decision::Reponse(http::Sortie::json(statut, &v))
}

fn alea(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut b).expect("aléa système");
    b
}

fn sha256(d: &[u8]) -> Vec<u8> {
    ring::digest::digest(&ring::digest::SHA256, d).as_ref().to_vec()
}

fn local(url: &str) -> bool {
    http::analyser_url(url).map(|u| u.hote == "127.0.0.1" || u.hote == "localhost" || u.hote == "[::1]").unwrap_or(false)
}

/// Charge utile d'un JWT (sans vérifier la signature : voir l'écart nommé en tête).
pub fn charge_jwt(jwt: &str) -> Option<Value> {
    let mut p = jwt.split('.');
    let (_, charge, _) = (p.next()?, p.next()?, p.next()?);
    serde_json::from_slice(&b64::decoder(charge)?).ok()
}

impl Porte {
    pub fn cfg(&self) -> &Config {
        &self.cfg
    }

    // ----- cookies signés

    fn cle(&self) -> ring::hmac::Key {
        ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &self.cfg.session_secret)
    }

    pub fn signer(&self, contexte: &str, v: &Value) -> String {
        let charge = b64::url(v.to_string().as_bytes());
        let sig = ring::hmac::sign(&self.cle(), format!("{contexte}.{charge}").as_bytes());
        format!("{charge}.{}", b64::url(sig.as_ref()))
    }

    /// Relit un cookie signé ; rejette signature fausse, contexte différent, `exp` passé.
    pub fn relire(&self, contexte: &str, brut: &str) -> Option<Value> {
        let (charge, sig) = brut.split_once('.')?;
        let sig = b64::decoder(sig)?;
        ring::hmac::verify(&self.cle(), format!("{contexte}.{charge}").as_bytes(), &sig).ok()?;
        let v: Value = serde_json::from_slice(&b64::decoder(charge)?).ok()?;
        if v.get("exp").and_then(Value::as_u64).unwrap_or(0) <= maintenant() {
            return None;
        }
        Some(v)
    }

    fn cookie(&self, nom: &str, valeur: &str, chemin: &str, age: u64) -> String {
        format!("{nom}={valeur}; Path={chemin}; Max-Age={age}; HttpOnly; Secure; SameSite=Lax")
    }

    fn poser_session(&self, user: Value, age: u64) -> String {
        let v = json!({"user": user, "exp": maintenant() + age});
        self.cookie("session", &self.signer("session", &v), "/", age)
    }

    fn effacer(&self, nom: &str, chemin: &str) -> String {
        format!("{nom}=; Path={chemin}; Max-Age=0; HttpOnly; Secure; SameSite=Lax")
    }

    pub fn utilisateur(&self, req: &http::Requete) -> Option<Value> {
        let v = self.relire("session", &req.cookie("session")?)?;
        let u = v.get("user")?.clone();
        // Session de secours : durée propre, plus courte que la session OIDC.
        if u.get("breakglass").and_then(Value::as_bool).unwrap_or(false) && u.get("exp").and_then(Value::as_u64).unwrap_or(0) <= maintenant() {
            return None;
        }
        Some(u)
    }

    // ----- métadonnées

    fn meta(&self) -> Result<std::sync::Arc<Meta>, String> {
        if let Some((t, m)) = self.meta.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            if t.elapsed() < METADATA_MAX_AGE {
                return Ok(m.clone());
            }
        }
        let r = http::requete("GET", &self.cfg.metadata_url, &[("Accept", "application/json".into())], None, Duration::from_secs(5)).map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_slice(&r.corps).map_err(|e| format!("discovery illisible : {e}"))?;
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let m = std::sync::Arc::new(Meta {
            authorization_endpoint: s("authorization_endpoint").ok_or("discovery sans authorization_endpoint")?,
            token_endpoint: s("token_endpoint").ok_or("discovery sans token_endpoint")?,
            userinfo_endpoint: s("userinfo_endpoint"),
            end_session_endpoint: s("end_session_endpoint"),
            issuer: s("issuer").ok_or("discovery sans issuer")?,
        });
        if !m.token_endpoint.starts_with("https://") && !local(&m.token_endpoint) {
            return Err("token endpoint hors TLS : refusé (l'id_token est authentifié par le certificat)".into());
        }
        *self.meta.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), m.clone()));
        Ok(m)
    }

    fn idp_joignable(&self) -> bool {
        match http::requete("GET", &self.cfg.metadata_url, &[], None, Duration::from_secs(3)) {
            Ok(r) => r.statut == 200 && serde_json::from_slice::<Value>(&r.corps).map(|v| v.get("issuer").is_some()).unwrap_or(false),
            Err(_) => false,
        }
    }

    fn alerte(&self, titre: &str, message: &str) {
        eprintln!("BREAKGLASS {titre} — {message}");
        if self.cfg.breakglass_alert_url.is_empty() {
            return;
        }
        let corps = json!({"channel": "security", "title": titre, "message": message}).to_string();
        if let Err(e) = http::requete("POST", &self.cfg.breakglass_alert_url, &[("Content-Type", "application/json".into())], Some(corps.as_bytes()), Duration::from_secs(3)) {
            eprintln!("BREAKGLASS alerte non livrée : {e}");
        }
    }

    // ----- aiguillage

    pub fn traiter(&self, req: &http::Requete) -> Decision {
        let get = req.methode == "GET" || req.methode == "HEAD";
        match (get, req.methode.as_str(), req.chemin.as_str()) {
            (true, _, "/auth/login") => return self.login(req),
            (true, _, "/auth/callback") => return self.callback(req),
            (true, _, "/auth/logout") => return self.logout(),
            (true, _, "/auth/me") => return json_err(200, self.utilisateur(req).unwrap_or(Value::Null)),
            (true, _, "/auth/denied") => {
                let email = self.utilisateur(req).and_then(|u| u.get("email").cloned()).unwrap_or(Value::Null);
                return json_err(403, json!({"error": "forbidden", "detail": format!("compte authentifié mais hors du groupe requis « {} »", self.cfg.require_group), "user": email}));
            }
            (true, _, "/auth/breakglass") => return self.secours_formulaire(req),
            (_, "POST", "/auth/breakglass") => return self.secours_entree(req),
            _ => {}
        }
        if self.publics.iter().any(|p| *p == req.chemin) {
            return Decision::Passe(None);
        }
        if self.appel_service(req) {
            return Decision::Passe(Some(json!({"sub": "service", "service": true, "authorized": true})));
        }
        let api = req.chemin.starts_with("/api/");
        let Some(user) = self.utilisateur(req) else {
            if api {
                return json_err(401, json!({"error": "unauthenticated"}));
            }
            let mut nxt = req.chemin.clone();
            if !req.requete.is_empty() {
                nxt = format!("{nxt}?{}", req.requete);
            }
            return Decision::Reponse(http::Sortie::redirection(302, &format!("/auth/login?{}", http::encoder_qs(&[("next", &nxt)]))));
        };
        if !self.cfg.require_group.is_empty() && !user.get("authorized").and_then(Value::as_bool).unwrap_or(false) {
            if api {
                return json_err(403, json!({"error": "forbidden"}));
            }
            return Decision::Reponse(http::Sortie::redirection(302, "/auth/denied"));
        }
        Decision::Passe(Some(user))
    }

    fn appel_service(&self, req: &http::Requete) -> bool {
        if self.cfg.service_tokens.is_empty() || !self.cfg.service_paths.iter().any(|p| req.chemin.starts_with(p.as_str())) {
            return false;
        }
        let mut presentes: Vec<String> = self.cfg.service_headers.iter().filter_map(|h| req.entete(h).map(str::to_string)).collect();
        if let Some(a) = req.entete("authorization") {
            if a.len() > 7 && a[..7].eq_ignore_ascii_case("bearer ") {
                presentes.push(a[7..].trim().to_string());
            }
        }
        // Boucle complète, sans court-circuit (temps indépendant de la position du jeton).
        let mut ok = false;
        for p in &presentes {
            if p.is_empty() {
                continue;
            }
            for t in &self.cfg.service_tokens {
                ok |= egal(p.as_bytes(), t.as_bytes());
            }
        }
        ok
    }

    fn login(&self, req: &http::Requete) -> Decision {
        let nxt = safe_next(&req.param("next").unwrap_or_else(|| "/".into()));
        let meta = match self.meta() {
            Ok(m) => m,
            Err(e) => {
                eprintln!("oidc : discovery injoignable ({e})");
                if !self.cfg.breakglass_hash.is_empty() {
                    return Decision::Reponse(http::Sortie::redirection(302, &format!("/auth/breakglass?{}", http::encoder_qs(&[("next", &nxt)]))));
                }
                return json_err(503, json!({"detail": "fournisseur OIDC injoignable, et aucune porte de secours posée"}));
            }
        };
        let state = b64::url(&alea(24));
        let nonce = b64::url(&alea(24));
        let verifier = b64::url(&alea(32));
        let defi = b64::url(&sha256(verifier.as_bytes()));
        let tx = json!({"state": state, "nonce": nonce, "verifier": verifier, "next": nxt, "exp": maintenant() + TX_MAX_AGE});
        let qs = http::encoder_qs(&[
            ("response_type", "code"),
            ("client_id", &self.cfg.client_id),
            ("redirect_uri", &self.cfg.redirect_uri),
            ("scope", &self.cfg.scope),
            ("state", &state),
            ("nonce", &nonce),
            ("code_challenge", &defi),
            ("code_challenge_method", "S256"),
        ]);
        let sep = if meta.authorization_endpoint.contains('?') { '&' } else { '?' };
        Decision::Reponse(
            http::Sortie::redirection(302, &format!("{}{sep}{qs}", meta.authorization_endpoint))
                .avec("Set-Cookie", self.cookie("oidc_tx", &self.signer("oidc_tx", &tx), "/auth", TX_MAX_AGE)),
        )
    }

    fn callback(&self, req: &http::Requete) -> Decision {
        let echec = |m: String| json_err(400, json!({"detail": format!("oauth callback error: {m}")}));
        let Some(tx) = req.cookie("oidc_tx").and_then(|c| self.relire("oidc_tx", &c)) else {
            return echec("transaction absente ou expirée (relancer /auth/login)".into());
        };
        if let Some(e) = req.param("error") {
            return echec(format!("{e} {}", req.param("error_description").unwrap_or_default()));
        }
        let s = |k: &str| tx.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        if !egal(req.param("state").unwrap_or_default().as_bytes(), s("state").as_bytes()) || s("state").is_empty() {
            return echec("mismatching_state".into());
        }
        let Some(code) = req.param("code") else { return echec("code absent".into()) };
        let meta = match self.meta() {
            Ok(m) => m,
            Err(e) => return echec(e),
        };
        let corps = http::encoder_qs(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &self.cfg.redirect_uri),
            ("code_verifier", &s("verifier")),
            ("client_id", &self.cfg.client_id),
        ]);
        let basic = b64::std(format!("{}:{}", http::pourcent_encoder(&self.cfg.client_id), http::pourcent_encoder(&self.cfg.client_secret)).as_bytes());
        let r = http::requete(
            "POST",
            &meta.token_endpoint,
            &[("Content-Type", "application/x-www-form-urlencoded".into()), ("Accept", "application/json".into()), ("Authorization", format!("Basic {basic}"))],
            Some(corps.as_bytes()),
            Duration::from_secs(10),
        );
        let jeton: Value = match r.map(|r| serde_json::from_slice(&r.corps)) {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => return echec(format!("réponse du token endpoint illisible : {e}")),
            Err(e) => return echec(e.to_string()),
        };
        let Some(mut claims) = jeton.get("id_token").and_then(Value::as_str).and_then(charge_jwt) else {
            return echec("id_token absent ou illisible".into());
        };
        let c = |k: &str| claims.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        if c("iss") != meta.issuer {
            return echec(format!("iss inattendu : {}", c("iss")));
        }
        let aud_ok = match claims.get("aud") {
            Some(Value::String(a)) => *a == self.cfg.client_id,
            Some(Value::Array(l)) => l.iter().any(|a| a.as_str() == Some(self.cfg.client_id.as_str())),
            _ => false,
        };
        if !aud_ok {
            return echec("aud ne désigne pas ce client".into());
        }
        if claims.get("exp").and_then(Value::as_u64).unwrap_or(0) + 60 <= maintenant() {
            return echec("id_token expiré".into());
        }
        if !egal(c("nonce").as_bytes(), s("nonce").as_bytes()) {
            return echec("nonce différent".into());
        }
        let mut groupes: Vec<String> = claims.get("groups").and_then(Value::as_array).map(|l| l.iter().filter_map(|g| g.as_str().map(str::to_string)).collect()).unwrap_or_default();
        if groupes.is_empty() {
            // Certains mappings n'exposent `groups` qu'au userinfo endpoint.
            if let (Some(u), Some(at)) = (&meta.userinfo_endpoint, jeton.get("access_token").and_then(Value::as_str)) {
                if let Ok(r) = http::requete("GET", u, &[("Authorization", format!("Bearer {at}")), ("Accept", "application/json".into())], None, Duration::from_secs(10)) {
                    if let Ok(Value::Object(ui)) = serde_json::from_slice::<Value>(&r.corps) {
                        groupes = ui.get("groups").and_then(Value::as_array).map(|l| l.iter().filter_map(|g| g.as_str().map(str::to_string)).collect()).unwrap_or_default();
                        if let Value::Object(m) = &mut claims {
                            m.extend(ui);
                        }
                    }
                }
            }
        }
        let c = |k: &str| claims.get(k).and_then(Value::as_str).map(str::to_string);
        let autorise = self.cfg.require_group.is_empty() || groupes.contains(&self.cfg.require_group);
        let user = json!({
            "sub": c("sub"),
            "email": c("email"),
            "name": c("name").or(c("preferred_username")).or(c("email")),
            "groups": groupes,
            "is_admin": !self.cfg.admin_group.is_empty() && groupes.contains(&self.cfg.admin_group),
            "authorized": autorise,
        });
        // Volontairement PAS d'id_token ni d'access_token dans le cookie : signé, pas chiffré.
        let lieu = if autorise { safe_next(&s("next")) } else { "/auth/denied".into() };
        Decision::Reponse(
            http::Sortie::redirection(302, &lieu)
                .avec("Set-Cookie", self.poser_session(user, self.cfg.session_max_age))
                .avec("Set-Cookie", self.effacer("oidc_tx", "/auth")),
        )
    }

    fn logout(&self) -> Decision {
        let fin = self.meta().ok().and_then(|m| m.end_session_endpoint.clone());
        let lieu = match fin {
            Some(e) => format!("{e}?{}", http::encoder_qs(&[("post_logout_redirect_uri", &format!("{}/", self.cfg.base_url))])),
            None => "/".into(),
        };
        Decision::Reponse(http::Sortie::redirection(302, &lieu).avec("Set-Cookie", self.effacer("session", "/")))
    }

    // ----- porte de secours

    fn secours_ouverte(&self, req: &http::Requete) -> (bool, String, String) {
        if self.cfg.breakglass_hash.is_empty() {
            return (false, String::new(), "porte de secours non posée".into());
        }
        let ip = client_ip(&req.pair, req.entete("x-forwarded-for").unwrap_or(""), &self.cfg.trusted_proxies);
        if !ip_autorisee(&ip, &self.cfg.breakglass_cidrs) {
            return (false, ip, "hors du tailnet".into());
        }
        if self.cfg.breakglass_mode == "idp-down" && self.idp_joignable() {
            return (false, ip, "le fournisseur OIDC répond : passer par /auth/login".into());
        }
        (true, ip, String::new())
    }

    fn bloque(&self, ip: &str) -> bool {
        let mut f = self.echecs.lock().unwrap_or_else(|e| e.into_inner());
        f.retain(|(t, _)| t.elapsed() < Duration::from_secs(900));
        f.len() >= 20 || f.iter().filter(|(_, i)| i == ip).count() >= 5
    }

    fn echoue(&self, ip: &str) {
        self.echecs.lock().unwrap_or_else(|e| e.into_inner()).push((Instant::now(), ip.to_string()));
    }

    fn secours_formulaire(&self, req: &http::Requete) -> Decision {
        let (ok, _ip, pourquoi) = self.secours_ouverte(req);
        if !ok {
            // 404 et non 403 : la porte n'a pas à se signaler à qui ne peut pas l'ouvrir.
            return json_err(404, json!({"error": "not found", "detail": pourquoi}));
        }
        let nxt = safe_next(&req.param("next").unwrap_or_else(|| "/".into()));
        Decision::Reponse(http::Sortie::html(200, formulaire_secours("", &nxt)))
    }

    fn secours_entree(&self, req: &http::Requete) -> Decision {
        let (ok, ip, pourquoi) = self.secours_ouverte(req);
        if !ok {
            if !ip.is_empty() {
                self.alerte(&format!("porte de secours REFUSÉE · {}", self.cfg.app_name), &format!("ip={ip} raison={pourquoi}"));
            }
            return json_err(404, json!({"error": "not found", "detail": pourquoi}));
        }
        if self.bloque(&ip) {
            return json_err(429, json!({"error": "too many attempts"}));
        }
        let f = req.formulaire();
        let champ = |k: &str| f.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone()).unwrap_or_default();
        let (user, mot) = (champ("username"), champ("password"));
        let nxt = safe_next(&{
            let n = champ("next");
            if n.is_empty() { "/".to_string() } else { n }
        });
        let bon_user = egal(user.as_bytes(), self.cfg.breakglass_user.as_bytes());
        let bon_mot = verifier_secours(&mot, &self.cfg.breakglass_hash);
        if !(bon_user && bon_mot) {
            self.echoue(&ip);
            let court: String = user.chars().take(40).collect();
            self.alerte(&format!("porte de secours : échec · {}", self.cfg.app_name), &format!("ip={ip} user={court:?}"));
            return Decision::Reponse(http::Sortie::html(401, formulaire_secours("Refusé · Denied", &nxt)));
        }
        let age = self.cfg.breakglass_max_age;
        let u = json!({
            "sub": "breakglass", "email": null, "name": format!("{} (secours)", self.cfg.breakglass_user),
            "groups": [], "is_admin": true, "authorized": true, "breakglass": true, "exp": maintenant() + age,
        });
        self.alerte(&format!("porte de secours OUVERTE · {}", self.cfg.app_name), &format!("ip={ip} mode={} session={age}s", self.cfg.breakglass_mode));
        Decision::Reponse(http::Sortie::redirection(303, &nxt).avec("Set-Cookie", self.poser_session(u, age)))
    }
}

pub fn echapper(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#x27;"),
            _ => o.push(c),
        }
    }
    o
}

fn formulaire_secours(err: &str, nxt: &str) -> String {
    format!(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>Accès de secours</title>
<style>:root{{--bg:#f6f7f9;--fg:#1b1f24;--card:#fff;--line:#d0d7de;--err:#b42318}}
@media (prefers-color-scheme:dark){{:root{{--bg:#0d1117;--fg:#e6edf3;--card:#161b22;--line:#30363d;--err:#ff7b72}}}}
body{{background:var(--bg);color:var(--fg);font:16px system-ui,sans-serif;display:grid;place-items:center;min-height:100vh;margin:0}}
form{{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:24px;width:min(340px,90vw)}}
input,button{{width:100%;box-sizing:border-box;margin:6px 0 12px;padding:9px;font:inherit;border:1px solid var(--line);border-radius:6px;background:var(--bg);color:var(--fg)}}
.e{{color:var(--err)}}small{{opacity:.7}}</style></head><body><form method="post" action="/auth/breakglass">
<h1 style="font-size:1.2em">Accès de secours · Emergency access</h1>
<p><small>Le fournisseur OIDC est injoignable. Toute connexion ici est journalisée.<br>
The OIDC provider is unreachable. Every sign-in here is logged.</small></p>
<p class="e">{}</p>
<label>Utilisateur · User<input name="username" autocomplete="username" required></label>
<label>Mot de passe · Password<input name="password" type="password" autocomplete="current-password" required></label>
<input type="hidden" name="next" value="{}"><button>Entrer · Sign in</button></form></body></html>"#,
        echapper(err),
        echapper(nxt)
    )
}

#[cfg(test)]
mod tests;
