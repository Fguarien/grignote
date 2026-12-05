//! Contrat d'oidc_gate rejoué contre un faux Authentik local (discovery, token, userinfo),
//! même liste de contrôles que les tests de référence : anonyme fermé, PKCE + state + nonce,
//! groupe exigé, cookie falsifié, jeton de service, porte de secours (cinq conditions).

use super::*;
use std::net::TcpListener;
use std::sync::Arc;
use std::thread;

#[derive(Default)]
struct Etat {
    defi: String,
    nonce: String,
    nonce_force: Option<String>,
    groupes: Vec<String>,
    groupes_userinfo: bool,
    basic_vu: String,
}

struct FauxIdp {
    base: String,
    etat: Arc<Mutex<Etat>>,
}

fn faux_idp() -> FauxIdp {
    let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", ecoute.local_addr().unwrap().port());
    let etat = Arc::new(Mutex::new(Etat::default()));
    let (b, e) = (base.clone(), etat.clone());
    thread::spawn(move || {
        for f in ecoute.incoming() {
            let Ok(mut f) = f else { continue };
            let Ok(r) = http::lire_requete(&mut f, "127.0.0.1".into()) else { continue };
            let iss = format!("{b}/application/o/t/");
            let s = match r.chemin.as_str() {
                "/application/o/t/.well-known/openid-configuration" => http::Sortie::json(200, &json!({
                    "issuer": iss, "authorization_endpoint": format!("{b}/authorize/"),
                    "token_endpoint": format!("{b}/token/"), "userinfo_endpoint": format!("{b}/userinfo/"),
                    "end_session_endpoint": format!("{b}/end/"),
                })),
                "/token/" => {
                    let f = r.formulaire();
                    let v = |k: &str| f.iter().find(|(x, _)| x == k).map(|(_, y)| y.clone()).unwrap_or_default();
                    let mut st = e.lock().unwrap();
                    st.basic_vu = r.entete("authorization").unwrap_or("").to_string();
                    let pkce_ok = b64::url(&sha256(v("code_verifier").as_bytes())) == st.defi;
                    if v("code") != "CODE" || !pkce_ok {
                        http::Sortie::json(400, &json!({"error": "invalid_grant"}))
                    } else {
                        let mut claims = json!({"iss": iss, "aud": "cid", "exp": maintenant() + 300, "sub": "u1",
                            "email": "jean@example.test", "name": "Jean",
                            "nonce": st.nonce_force.clone().unwrap_or(st.nonce.clone())});
                        if !st.groupes_userinfo {
                            claims["groups"] = json!(st.groupes);
                        }
                        let jwt = format!("e30.{}.c2ln", b64::url(claims.to_string().as_bytes()));
                        http::Sortie::json(200, &json!({"id_token": jwt, "access_token": "AT"}))
                    }
                }
                "/userinfo/" => {
                    let st = e.lock().unwrap();
                    if r.entete("authorization") == Some("Bearer AT") {
                        http::Sortie::json(200, &json!({"sub": "u1", "groups": st.groupes}))
                    } else {
                        http::Sortie::json(401, &json!({}))
                    }
                }
                _ => http::Sortie::json(404, &json!({})),
            };
            let _ = http::ecrire(&mut f, &s, true);
        }
    });
    FauxIdp { base, etat }
}

fn config(metadata_url: &str, issuer: &str) -> Config {
    Config {
        client_id: "cid".into(),
        client_secret: "sec:ret".into(),
        session_secret: b"0123456789abcdef0123456789abcdef".to_vec(),
        base_url: "https://grignote.test".into(),
        issuer: issuer.into(),
        metadata_url: metadata_url.into(),
        redirect_uri: "https://grignote.test/auth/callback".into(),
        scope: "openid profile email groups".into(),
        admin_group: "authentik Admins".into(),
        require_group: "authentik Admins".into(),
        session_max_age: 3600,
        public_paths: vec![],
        service_tokens: vec!["JETON-SERVICE".into()],
        service_paths: vec!["/api/interne/".into()],
        service_headers: vec!["x-service-token".into()],
        breakglass_hash: String::new(),
        breakglass_user: "secours".into(),
        breakglass_mode: "idp-down".into(),
        breakglass_cidrs: reseaux("198.51.100.0/24").unwrap(),
        trusted_proxies: reseaux(DEFAULT_TRUSTED_PROXIES).unwrap(),
        breakglass_max_age: 3600,
        breakglass_alert_url: String::new(),
        app_name: "grignote".into(),
    }
}

fn req(methode: &str, cible: &str, cookies: &[String], entetes: &[(&str, &str)], corps: &str, pair: &str) -> http::Requete {
    let (chemin, requete) = match cible.split_once('?') {
        Some((c, q)) => (c.to_string(), q.to_string()),
        None => (cible.to_string(), String::new()),
    };
    let mut e: Vec<(String, String)> = entetes.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    if !cookies.is_empty() {
        e.push(("Cookie".into(), cookies.join("; ")));
    }
    http::Requete { methode: methode.into(), chemin, requete, entetes: e, corps: corps.as_bytes().to_vec(), pair: pair.into() }
}

fn get(cible: &str, cookies: &[String]) -> http::Requete {
    req("GET", cible, cookies, &[], "", "127.0.0.1")
}

fn reponse(d: Decision) -> http::Sortie {
    match d {
        Decision::Reponse(s) => s,
        Decision::Passe(u) => panic!("attendu une réponse, obtenu Passe({u:?})"),
    }
}

/// Valeurs `nom=valeur` des Set-Cookie (sans attributs).
fn cookies(s: &http::Sortie) -> Vec<String> {
    s.entetes.iter().filter(|(k, _)| k == "Set-Cookie").map(|(_, v)| v.split(';').next().unwrap().to_string()).collect()
}

fn param(url: &str, k: &str) -> String {
    http::analyser_qs(url.split_once('?').unwrap().1).into_iter().find(|(x, _)| x == k).unwrap().1
}

/// Connexion complète : rend (porte, cookie de session, sortie du callback).
fn connexion(idp: &FauxIdp, groupes: &[&str]) -> (Porte, Option<String>, http::Sortie) {
    let porte = install(App { publics: vec!["/healthz".into()] }, config(&format!("{}/application/o/t/.well-known/openid-configuration", idp.base), &format!("{}/application/o/t", idp.base)));
    idp.etat.lock().unwrap().groupes = groupes.iter().map(|g| g.to_string()).collect();
    let l = reponse(porte.traiter(&get("/auth/login?next=%2Fi%2Fagent-ada", &[])));
    assert_eq!(l.statut, 302);
    let lieu = l.lieu().unwrap().to_string();
    assert!(lieu.starts_with(&format!("{}/authorize/?", idp.base)), "{lieu}");
    assert_eq!(param(&lieu, "code_challenge_method"), "S256");
    assert_eq!(param(&lieu, "client_id"), "cid");
    {
        let mut st = idp.etat.lock().unwrap();
        st.defi = param(&lieu, "code_challenge");
        st.nonce = param(&lieu, "nonce");
    }
    let tx = cookies(&l);
    let state = param(&lieu, "state");
    let c = reponse(porte.traiter(&get(&format!("/auth/callback?code=CODE&state={state}"), &tx)));
    let session = cookies(&c).into_iter().find(|x| x.starts_with("session=") && x.len() > 8);
    (porte, session, c)
}

#[test]
fn anonyme_ferme_partout_sauf_allowlist() {
    let porte = install(App { publics: vec!["/healthz".into()] }, config("http://127.0.0.1:9/x", "http://127.0.0.1:9"));
    let r = reponse(porte.traiter(&get("/acces?q=prom", &[])));
    assert_eq!((r.statut, r.lieu()), (302, Some("/auth/login?next=%2Facces%3Fq%3Dprom")));
    assert_eq!(reponse(porte.traiter(&get("/api/inventaire", &[]))).statut, 401);
    assert_eq!(reponse(porte.traiter(&get("/static/theme.js", &[]))).statut, 302, "statiques fermés par défaut");
    assert!(matches!(porte.traiter(&get("/healthz", &[])), Decision::Passe(None)));
    // Discovery injoignable sans porte de secours : 503, jamais une app ouverte.
    assert_eq!(reponse(porte.traiter(&get("/auth/login", &[]))).statut, 503);
}

#[test]
fn flux_complet_pkce_state_nonce() {
    let idp = faux_idp();
    let (porte, session, c) = connexion(&idp, &["authentik Admins", "x"]);
    assert_eq!((c.statut, c.lieu()), (302, Some("/i/agent-ada")));
    let session = session.expect("cookie de session posé");
    assert!(idp.etat.lock().unwrap().basic_vu.starts_with("Basic "), "client authentifié au token endpoint");
    match porte.traiter(&get("/", std::slice::from_ref(&session))) {
        Decision::Passe(Some(u)) => {
            assert_eq!(u["name"], "Jean");
            assert_eq!(u["is_admin"], true);
            assert!(u.get("id_token").is_none() && u.get("access_token").is_none());
        }
        _ => panic!("session valide refusée"),
    }
    // Le cookie ne porte aucun jeton (signé, pas chiffré).
    let charge = b64::decoder(session.trim_start_matches("session=").split('.').next().unwrap()).unwrap();
    let texte = String::from_utf8(charge).unwrap();
    assert!(!texte.contains("AT") && !texte.contains("e30."), "{texte}");
    // Logout : cookie effacé, fin de session RP-initiated.
    let l = reponse(porte.traiter(&get("/auth/logout", &[session])));
    assert!(l.lieu().unwrap().starts_with(&format!("{}/end/?post_logout_redirect_uri=https%3A%2F%2Fgrignote.test%2F", idp.base)));
    assert!(cookies(&l).contains(&"session=".to_string()));
}

#[test]
fn groupes_lus_au_userinfo_si_absents_du_jeton() {
    let idp = faux_idp();
    idp.etat.lock().unwrap().groupes_userinfo = true;
    let (porte, session, c) = connexion(&idp, &["authentik Admins"]);
    assert_eq!(c.lieu(), Some("/i/agent-ada"));
    assert!(matches!(porte.traiter(&get("/", &[session.unwrap()])), Decision::Passe(Some(_))));
}

#[test]
fn state_ou_nonce_faux_refuses() {
    let idp = faux_idp();
    let porte = install(App { publics: vec![] }, config(&format!("{}/application/o/t/.well-known/openid-configuration", idp.base), ""));
    let l = reponse(porte.traiter(&get("/auth/login", &[])));
    let tx = cookies(&l);
    assert_eq!(reponse(porte.traiter(&get("/auth/callback?code=CODE&state=AUTRE", &tx))).statut, 400);
    assert_eq!(reponse(porte.traiter(&get("/auth/callback?code=CODE&state=x", &[]))).statut, 400, "sans transaction");

    idp.etat.lock().unwrap().nonce_force = Some("rejoue".into());
    let (_, session, c) = connexion(&idp, &["authentik Admins"]);
    assert_eq!(c.statut, 400);
    assert!(session.is_none());
}

#[test]
fn hors_groupe_refuse_cote_appli() {
    let idp = faux_idp();
    let (porte, session, c) = connexion(&idp, &["autre"]);
    assert_eq!(c.lieu(), Some("/auth/denied"));
    let s = session.unwrap();
    assert_eq!(reponse(porte.traiter(&get("/", std::slice::from_ref(&s)))).lieu(), Some("/auth/denied"));
    assert_eq!(reponse(porte.traiter(&get("/api/inventaire", std::slice::from_ref(&s)))).statut, 403);
    assert_eq!(reponse(porte.traiter(&get("/auth/denied", &[s]))).statut, 403);
}

#[test]
fn cookie_falsifie_ou_expire_ignore() {
    let porte = install(App { publics: vec![] }, config("http://127.0.0.1:9/x", ""));
    let vrai = porte.signer("session", &json!({"user": {"authorized": true}, "exp": maintenant() + 60}));
    assert!(porte.relire("session", &vrai).is_some());
    let (charge, sig) = vrai.split_once('.').unwrap();
    let autre = b64::url(json!({"user": {"authorized": true, "is_admin": true}, "exp": maintenant() + 60}).to_string().as_bytes());
    assert!(porte.relire("session", &format!("{autre}.{sig}")).is_none(), "charge modifiée");
    assert!(porte.relire("oidc_tx", &vrai).is_none(), "contexte croisé");
    assert!(porte.relire("session", &format!("{charge}.AAAA")).is_none());
    let vieux = porte.signer("session", &json!({"user": {"authorized": true}, "exp": maintenant() - 1}));
    assert!(porte.relire("session", &vieux).is_none(), "expiré");
    assert_eq!(reponse(porte.traiter(&get("/", &[format!("session={autre}.{sig}")]))).statut, 302);
}

#[test]
fn jeton_de_service() {
    let porte = install(App { publics: vec![] }, config("http://127.0.0.1:9/x", ""));
    let bon = req("GET", "/api/interne/ordres", &[], &[("Authorization", "Bearer JETON-SERVICE")], "", "127.0.0.1");
    assert!(matches!(porte.traiter(&bon), Decision::Passe(Some(_))));
    let entete = req("GET", "/api/interne/ordres", &[], &[("X-Service-Token", "JETON-SERVICE")], "", "127.0.0.1");
    assert!(matches!(porte.traiter(&entete), Decision::Passe(Some(_))));
    let faux = req("GET", "/api/interne/ordres", &[], &[("Authorization", "Bearer JETON-SERVICF")], "", "127.0.0.1");
    assert_eq!(reponse(porte.traiter(&faux)).statut, 401);
    let hors = req("GET", "/api/inventaire", &[], &[("Authorization", "Bearer JETON-SERVICE")], "", "127.0.0.1");
    assert_eq!(reponse(porte.traiter(&hors)).statut, 401, "jeton hors des préfixes déclarés");
}

#[test]
fn safe_next_et_ip() {
    std::env::set_var("OIDC_WAN_EDGE", "203.0.113.10");
    assert_eq!(safe_next("/i/x?y=1"), "/i/x?y=1");
    for mauvais in ["https://evil.tld", "//evil.tld", "/\\evil.tld", "evil"] {
        assert_eq!(safe_next(mauvais), "/");
    }
    let confiance = reseaux(DEFAULT_TRUSTED_PROXIES).unwrap();
    assert_eq!(client_ip("127.0.0.1", "198.51.100.7", &confiance), "198.51.100.7");
    let avec_edge = reseaux("127.0.0.1/32,::1/128,203.0.113.10/32").unwrap();
    assert_eq!(client_ip("127.0.0.1", "198.51.100.7, 203.0.113.10", &avec_edge), "198.51.100.7");
    // Forgé par un voisin non déclaré : on s'arrête au pair.
    assert_eq!(client_ip("192.0.2.9", "198.51.100.7", &confiance), "192.0.2.9");
    // Tout est proxy de confiance : le plus à gauche, l'edge, refusé ensuite.
    assert_eq!(client_ip("127.0.0.1", "203.0.113.10", &confiance), "203.0.113.10");
    let tailnet = reseaux("198.51.100.0/24").unwrap();
    assert!(ip_autorisee("198.51.100.7", &tailnet));
    assert!(ip_autorisee("::ffff:198.51.100.7", &tailnet));
    assert!(!ip_autorisee("100.128.0.1", &tailnet));
    assert!(!ip_autorisee("203.0.113.10", &reseaux("203.0.113.0/24").unwrap()), "edge WAN jamais admis");
    assert!(!ip_autorisee("pas-une-ip", &tailnet));
    assert!(Reseau::analyser("10.0.0.0/33").is_err());
}

fn hash_test(mot: &str) -> String {
    let sel = b"selselselselsel!";
    let cle = scrypt::scrypt(mot.as_bytes(), sel, 16, 1, 1, 32).unwrap();
    format!("scrypt:16:1:1:{}:{}", b64::url(sel), b64::url(&cle))
}

#[test]
fn porte_de_secours_cinq_conditions() {
    std::env::set_var("OIDC_WAN_EDGE", "203.0.113.10");
    // 1. Désactivée sans hash.
    let porte = install(App { publics: vec![] }, config("http://127.0.0.1:9/x", ""));
    let tailnet = [("X-Forwarded-For", "198.51.100.7")];
    let r = req("GET", "/auth/breakglass", &[], &tailnet, "", "127.0.0.1");
    assert_eq!(reponse(porte.traiter(&r)).statut, 404);

    // Config qui couvrirait l'edge WAN : refusée au démarrage.
    let mut c = config("http://127.0.0.1:9/x", "");
    c.breakglass_hash = hash_test("m");
    c.breakglass_cidrs = reseaux("203.0.113.0/24").unwrap();
    assert!(c.valider().unwrap_err().contains("203.0.113.10"));
    let mut c = config("http://127.0.0.1:9/x", "");
    c.breakglass_hash = "pas-un-hash".into();
    assert!(c.valider().is_err());
    let mut c = config("http://127.0.0.1:9/x", "");
    c.session_secret = b"court".to_vec();
    assert!(c.valider().is_err());

    // 2. IdP joignable en mode idp-down : porte fermée.
    let idp = faux_idp();
    let mut c = config(&format!("{}/application/o/t/.well-known/openid-configuration", idp.base), "");
    c.breakglass_hash = hash_test("bon-mot");
    let porte = install(App { publics: vec![] }, c);
    assert_eq!(reponse(porte.traiter(&req("GET", "/auth/breakglass", &[], &tailnet, "", "127.0.0.1"))).statut, 404);

    // IdP injoignable (port 9 fermé) : /auth/login renvoie vers la porte.
    let mut c = config("http://127.0.0.1:9/x", "");
    c.breakglass_hash = hash_test("bon-mot");
    let porte = install(App { publics: vec![] }, c);
    assert_eq!(reponse(porte.traiter(&get("/auth/login?next=%2Facces", &[]))).lieu(), Some("/auth/breakglass?next=%2Facces"));
    // 3. Hors tailnet (Internet arrive par l'edge) : 404.
    let wan = [("X-Forwarded-For", "203.0.113.9")];
    assert_eq!(reponse(porte.traiter(&req("GET", "/auth/breakglass", &[], &wan, "", "203.0.113.10"))).statut, 404);
    assert_eq!(reponse(porte.traiter(&req("GET", "/auth/breakglass", &[], &[], "", "203.0.113.10"))).statut, 404);
    // Tailnet : formulaire.
    let f = reponse(porte.traiter(&req("GET", "/auth/breakglass?next=%2F%22%3E%3Cx", &[], &tailnet, "", "127.0.0.1")));
    assert_eq!(f.statut, 200);
    assert!(String::from_utf8(f.corps).unwrap().contains("value=\"/&quot;&gt;&lt;x\""), "next échappé");

    // Mot de passe juste : session de secours, courte et signalée.
    let bon = req("POST", "/auth/breakglass", &[], &tailnet, "username=secours&password=bon-mot&next=%2Facces", "127.0.0.1");
    let s = reponse(porte.traiter(&bon));
    assert_eq!((s.statut, s.lieu()), (303, Some("/acces")));
    let sess = cookies(&s).pop().unwrap();
    match porte.traiter(&get("/", &[sess])) {
        Decision::Passe(Some(u)) => assert_eq!(u["breakglass"], true),
        _ => panic!("session de secours refusée"),
    }

    // 4. Limiteur : 5 échecs par IP puis 429, même avec le bon mot de passe.
    let autre_ip = [("X-Forwarded-For", "198.51.100.8")];
    for _ in 0..5 {
        let mauvais = req("POST", "/auth/breakglass", &[], &autre_ip, "username=secours&password=faux", "127.0.0.1");
        assert_eq!(reponse(porte.traiter(&mauvais)).statut, 401);
    }
    let encore = req("POST", "/auth/breakglass", &[], &autre_ip, "username=secours&password=bon-mot", "127.0.0.1");
    assert_eq!(reponse(porte.traiter(&encore)).statut, 429);
    let mauvais_user = req("POST", "/auth/breakglass", &[], &tailnet, "username=root&password=bon-mot", "127.0.0.1");
    assert_eq!(reponse(porte.traiter(&mauvais_user)).statut, 401);
}

#[test]
fn hash_python_relu() {
    // Format exact de make_breakglass_hash (n=2**15) : scrypt("secours-é", sel=b"0123456789abcdef").
    let cle = [0xf3u8, 0x24, 0x27, 0x0c, 0x66, 0xd2, 0x43, 0x42, 0xb8, 0x51, 0xb3, 0x7a, 0xff, 0xaf, 0xd6, 0xe4, 0x9c, 0x45, 0x3b, 0x32, 0x39, 0xa1, 0xb7, 0x5f, 0x21, 0x25, 0xc3, 0x43, 0xaf, 0x9d, 0x93, 0xcf];
    let h = format!("scrypt:32768:8:1:{}:{}", b64::url(b"0123456789abcdef"), b64::url(&cle));
    assert!(verifier_secours("secours-é", &h));
    assert!(!verifier_secours("secours-e", &h));
}
