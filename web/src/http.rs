//! HTTP/1.1 minimal écrit à la main, client comme serveur.
//!
//! Client : repris de `fleet-tools/zulip-bridge/src/http.rs` (mêmes versions de rustls et
//! webpki-roots). Une requête = une connexion, délai PAR OPÉRATION, réponses Content-Length,
//! chunked ou lues jusqu'à la fermeture.
//!
//! Serveur : une requête par connexion (`Connection: close`), corps borné à 16 Kio (l'appli
//! v1 ne reçoit que le formulaire de la porte de secours), en-têtes de sécurité posés à
//! chaque réponse.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const MAX_CORPS: usize = 8 * 1024 * 1024;
pub const MAX_CORPS_REQUETE: usize = 16 * 1024;

pub struct Reponse {
    pub statut: u16,
    pub corps: Vec<u8>,
}

#[derive(Debug)]
pub enum Erreur {
    /// Échec AVANT la réponse : DNS, connexion, TLS.
    Transport(String),
    /// Le serveur a répondu >= 400.
    Http { code: u16, corps: Vec<u8> },
}

impl std::fmt::Display for Erreur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Erreur::Transport(m) => write!(f, "{m}"),
            Erreur::Http { code, corps } => {
                let extrait: String = String::from_utf8_lossy(corps).chars().take(200).collect();
                write!(f, "HTTP {code} : {extrait}")
            }
        }
    }
}

pub struct Url {
    pub tls: bool,
    pub hote: String,
    pub port: u16,
    pub chemin: String,
}

pub fn analyser_url(url: &str) -> Result<Url, Erreur> {
    let (tls, reste) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(Erreur::Transport(format!("type d'URL inconnu : {url}")));
    };
    let (autorite, chemin) = match reste.find('/') {
        Some(i) => (&reste[..i], reste[i..].to_string()),
        None => (reste, "/".to_string()),
    };
    let (hote, port) = match autorite.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()) => {
            let port = p.parse::<u16>().map_err(|_| Erreur::Transport(format!("port invalide : {url}")))?;
            (h.to_string(), port)
        }
        _ => (autorite.to_string(), if tls { 443 } else { 80 }),
    };
    if hote.is_empty() {
        return Err(Erreur::Transport("hôte vide".into()));
    }
    Ok(Url { tls, hote, port, chemin })
}

fn config_tls() -> Arc<rustls::ClientConfig> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let mut racines = rustls::RootCertStore::empty();
            racines.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            let fournisseur = Arc::new(rustls::crypto::ring::default_provider());
            let config = rustls::ClientConfig::builder_with_provider(fournisseur)
                .with_safe_default_protocol_versions()
                .expect("versions TLS par défaut")
                .with_root_certificates(racines)
                .with_no_client_auth();
            Arc::new(config)
        })
        .clone()
}

enum Flux {
    Clair(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl Read for Flux {
    fn read(&mut self, tampon: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Flux::Clair(t) => t.read(tampon),
            Flux::Tls(s) => s.read(tampon),
        }
    }
}

impl Write for Flux {
    fn write(&mut self, tampon: &[u8]) -> std::io::Result<usize> {
        match self {
            Flux::Clair(t) => t.write(tampon),
            Flux::Tls(s) => s.write(tampon),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Flux::Clair(t) => t.flush(),
            Flux::Tls(s) => s.flush(),
        }
    }
}

fn io(e: std::io::Error) -> Erreur {
    Erreur::Transport(e.to_string())
}

fn connecter(u: &Url, delai: Duration) -> Result<Flux, Erreur> {
    let adresses = (u.hote.as_str(), u.port)
        .to_socket_addrs()
        .map_err(|e| Erreur::Transport(format!("résolution {} : {e}", u.hote)))?;
    let mut tcp = None;
    let mut derniere = "aucune adresse".to_string();
    for a in adresses {
        match TcpStream::connect_timeout(&a, delai) {
            Ok(f) => {
                tcp = Some(f);
                break;
            }
            Err(e) => derniere = e.to_string(),
        }
    }
    let tcp = tcp.ok_or(Erreur::Transport(derniere))?;
    let _ = tcp.set_nodelay(true);
    let _ = tcp.set_read_timeout(Some(delai));
    let _ = tcp.set_write_timeout(Some(delai));
    if !u.tls {
        return Ok(Flux::Clair(tcp));
    }
    let nom = rustls::pki_types::ServerName::try_from(u.hote.clone()).map_err(|e| Erreur::Transport(format!("tls : {e}")))?;
    let conn = rustls::ClientConnection::new(config_tls(), nom).map_err(|e| Erreur::Transport(format!("tls : {e}")))?;
    Ok(Flux::Tls(Box::new(rustls::StreamOwned::new(conn, tcp))))
}

/// Requête HTTP complète. Statut >= 400 -> `Erreur::Http`.
pub fn requete(methode: &str, url: &str, entetes: &[(&str, String)], corps: Option<&[u8]>, delai: Duration) -> Result<Reponse, Erreur> {
    let u = analyser_url(url)?;
    let mut flux = connecter(&u, delai)?;
    let hote = if (u.tls && u.port == 443) || (!u.tls && u.port == 80) { u.hote.clone() } else { format!("{}:{}", u.hote, u.port) };
    let mut tete = format!("{methode} {} HTTP/1.1\r\nHost: {hote}\r\nAccept-Encoding: identity\r\nConnection: close\r\nUser-Agent: grignote\r\n", u.chemin);
    for (k, v) in entetes {
        tete.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some(c) = corps {
        tete.push_str(&format!("Content-Length: {}\r\n", c.len()));
    }
    tete.push_str("\r\n");
    flux.write_all(tete.as_bytes()).map_err(io)?;
    if let Some(c) = corps {
        flux.write_all(c).map_err(io)?;
    }
    flux.flush().map_err(io)?;
    lire_reponse(&mut flux)
}

fn lire_reponse(flux: &mut Flux) -> Result<Reponse, Erreur> {
    let mut tampon: Vec<u8> = Vec::with_capacity(8192);
    let mut morceau = [0u8; 8192];
    let fin_tete = loop {
        if let Some(i) = tampon.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if tampon.len() > 64 * 1024 {
            return Err(Erreur::Transport("en-têtes trop longs".into()));
        }
        let n = flux.read(&mut morceau).map_err(io)?;
        if n == 0 {
            return Err(Erreur::Transport("connexion fermée sans réponse".into()));
        }
        tampon.extend_from_slice(&morceau[..n]);
    };
    let texte = String::from_utf8_lossy(&tampon[..fin_tete]).to_string();
    let mut lignes = texte.split("\r\n");
    let premiere = lignes.next().unwrap_or("");
    let statut = premiere.split(' ').nth(1).and_then(|s| s.parse::<u16>().ok()).ok_or(Erreur::Transport("réponse illisible".into()))?;
    let entetes: Vec<(String, String)> = lignes.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
    let mut corps: Vec<u8> = tampon[fin_tete + 4..].to_vec();
    let chunked = entetes.iter().any(|(k, v)| k == "transfer-encoding" && v.to_ascii_lowercase().contains("chunked"));
    let longueur = entetes.iter().find(|(k, _)| k == "content-length").and_then(|(_, v)| v.parse::<usize>().ok());
    let mut lire_plus = |corps: &mut Vec<u8>| -> Result<bool, Erreur> {
        match flux.read(&mut morceau) {
            Ok(0) => Ok(false),
            Ok(n) => {
                corps.extend_from_slice(&morceau[..n]);
                Ok(true)
            }
            Err(e) => Err(io(e)),
        }
    };
    let corps = if chunked {
        loop {
            match decoder_chunked(&corps)? {
                Some(complet) => break complet,
                None => {
                    if !lire_plus(&mut corps)? || corps.len() > MAX_CORPS {
                        return Err(Erreur::Transport("corps chunked incomplet".into()));
                    }
                }
            }
        }
    } else if let Some(l) = longueur {
        while corps.len() < l {
            if !lire_plus(&mut corps)? || corps.len() > MAX_CORPS {
                return Err(Erreur::Transport("corps tronqué".into()));
            }
        }
        corps.truncate(l);
        corps
    } else {
        while lire_plus(&mut corps)? {
            if corps.len() > MAX_CORPS {
                return Err(Erreur::Transport("corps trop long".into()));
            }
        }
        corps
    };
    if statut >= 400 {
        return Err(Erreur::Http { code: statut, corps });
    }
    Ok(Reponse { statut, corps })
}

fn decoder_chunked(brut: &[u8]) -> Result<Option<Vec<u8>>, Erreur> {
    let mal = || Erreur::Transport("chunked illisible".into());
    let mut sortie = Vec::new();
    let mut i = 0;
    loop {
        let Some(fin_ligne) = brut[i..].windows(2).position(|w| w == b"\r\n") else { return Ok(None) };
        let ligne = std::str::from_utf8(&brut[i..i + fin_ligne]).map_err(|_| mal())?;
        let taille = usize::from_str_radix(ligne.split(';').next().unwrap_or("").trim(), 16).map_err(|_| mal())?;
        i = i.checked_add(fin_ligne + 2).ok_or_else(mal)?;
        if taille == 0 {
            return Ok(Some(sortie));
        }
        let fin = i.checked_add(taille).and_then(|x| x.checked_add(2)).ok_or_else(mal)?;
        if brut.len() < fin {
            return Ok(None);
        }
        sortie.extend_from_slice(&brut[i..i + taille]);
        i = fin;
    }
}

// ------------------------------------------------------------------------------- serveur

pub struct Requete {
    pub methode: String,
    /// Chemin sans la chaîne de requête, non décodé (les routes ne portent que de l'ASCII).
    pub chemin: String,
    /// Chaîne de requête brute (après `?`), vide si absente.
    pub requete: String,
    pub entetes: Vec<(String, String)>,
    pub corps: Vec<u8>,
    /// IP du pair TCP (le proxy, en production).
    pub pair: String,
}

impl Requete {
    pub fn entete(&self, nom: &str) -> Option<&str> {
        self.entetes.iter().find(|(k, _)| k.eq_ignore_ascii_case(nom)).map(|(_, v)| v.as_str())
    }

    pub fn cookie(&self, nom: &str) -> Option<String> {
        self.entetes
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("cookie"))
            .flat_map(|(_, v)| v.split(';'))
            .filter_map(|c| c.trim().split_once('='))
            .find(|(k, _)| *k == nom)
            .map(|(_, v)| v.to_string())
    }

    pub fn params(&self) -> Vec<(String, String)> {
        analyser_qs(&self.requete)
    }

    pub fn param(&self, nom: &str) -> Option<String> {
        self.params().into_iter().find(|(k, _)| k == nom).map(|(_, v)| v)
    }

    pub fn formulaire(&self) -> Vec<(String, String)> {
        analyser_qs(&String::from_utf8_lossy(&self.corps))
    }
}

pub struct Sortie {
    pub statut: u16,
    pub entetes: Vec<(String, String)>,
    pub corps: Vec<u8>,
}

impl Sortie {
    pub fn brute(statut: u16, type_contenu: &str, corps: Vec<u8>) -> Sortie {
        Sortie { statut, entetes: vec![("Content-Type".into(), type_contenu.into())], corps }
    }
    pub fn html(statut: u16, corps: String) -> Sortie {
        Sortie::brute(statut, "text/html; charset=utf-8", corps.into_bytes())
    }
    pub fn json(statut: u16, v: &serde_json::Value) -> Sortie {
        Sortie::brute(statut, "application/json", v.to_string().into_bytes())
    }
    pub fn redirection(statut: u16, lieu: &str) -> Sortie {
        Sortie { statut, entetes: vec![("Location".into(), lieu.into())], corps: Vec::new() }
    }
    pub fn avec(mut self, k: &str, v: String) -> Sortie {
        self.entetes.push((k.into(), v));
        self
    }
    pub fn lieu(&self) -> Option<&str> {
        self.entetes.iter().find(|(k, _)| k == "Location").map(|(_, v)| v.as_str())
    }
}

fn mot_statut(code: u16) -> &'static str {
    match code {
        200 => "OK",
        302 => "Found",
        303 => "See Other",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "",
    }
}

fn invalide(m: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, m.to_string())
}

/// Lit UNE requête. Corps annoncé au-delà de `MAX_CORPS_REQUETE` : refusé avant lecture.
pub fn lire_requete(flux: &mut TcpStream, pair: String) -> std::io::Result<Requete> {
    let mut tampon = Vec::with_capacity(4096);
    let mut morceau = [0u8; 4096];
    let fin_tete = loop {
        if let Some(i) = tampon.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if tampon.len() > 32 * 1024 {
            return Err(invalide("en-têtes trop longs"));
        }
        let n = flux.read(&mut morceau)?;
        if n == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "connexion fermée"));
        }
        tampon.extend_from_slice(&morceau[..n]);
    };
    let tete = String::from_utf8_lossy(&tampon[..fin_tete]).to_string();
    let mut lignes = tete.split("\r\n");
    let mut mots = lignes.next().unwrap_or("").split_whitespace();
    let methode = mots.next().unwrap_or("").to_string();
    let cible = mots.next().unwrap_or("").to_string();
    let entetes: Vec<(String, String)> = lignes.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
    let longueur = entetes
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .map(|(_, v)| v.parse::<usize>().map_err(|_| invalide("content-length illisible")))
        .transpose()?
        .unwrap_or(0);
    if longueur > MAX_CORPS_REQUETE {
        return Err(invalide("corps trop grand"));
    }
    let mut corps = tampon[fin_tete + 4..].to_vec();
    while corps.len() < longueur {
        let n = flux.read(&mut morceau)?;
        if n == 0 {
            return Err(invalide("corps tronqué"));
        }
        corps.extend_from_slice(&morceau[..n]);
    }
    corps.truncate(longueur);
    let (chemin, requete) = match cible.split_once('?') {
        Some((c, q)) => (c.to_string(), q.to_string()),
        None => (cible, String::new()),
    };
    if !chemin.starts_with('/') {
        return Err(invalide("cible de requête invalide"));
    }
    Ok(Requete { methode, chemin, requete, entetes, corps, pair })
}

pub fn ecrire(flux: &mut TcpStream, s: &Sortie, avec_corps: bool) -> std::io::Result<()> {
    let mut tete = format!("HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n", s.statut, mot_statut(s.statut), s.corps.len());
    // Défense en profondeur ; le rendu échappe déjà tout ce qui vient de l'inventaire.
    tete.push_str("X-Content-Type-Options: nosniff\r\nReferrer-Policy: same-origin\r\nX-Frame-Options: DENY\r\n");
    tete.push_str("Content-Security-Policy: frame-ancestors 'none'; base-uri 'self'; form-action 'self'; object-src 'none'\r\n");
    if !s.entetes.iter().any(|(k, _)| k == "Cache-Control") {
        tete.push_str("Cache-Control: no-store\r\n");
    }
    for (k, v) in &s.entetes {
        // Aucune valeur ne doit pouvoir injecter un en-tête.
        if v.contains('\r') || v.contains('\n') {
            continue;
        }
        tete.push_str(&format!("{k}: {v}\r\n"));
    }
    tete.push_str("\r\n");
    flux.write_all(tete.as_bytes())?;
    if avec_corps {
        flux.write_all(&s.corps)?;
    }
    flux.flush()
}

// --------------------------------------------------------------------------- encodages

pub fn pourcent_decoder(s: &str) -> String {
    let b = s.as_bytes();
    let mut sortie = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => sortie.push(b' '),
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match h {
                    Some(v) => {
                        sortie.push(v);
                        i += 2;
                    }
                    None => sortie.push(b'%'),
                }
            }
            c => sortie.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&sortie).to_string()
}

pub fn pourcent_encoder(s: &str) -> String {
    let mut sortie = String::with_capacity(s.len() * 3);
    for c in s.bytes() {
        if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.' | b'~') {
            sortie.push(c as char);
        } else {
            sortie.push_str(&format!("%{c:02X}"));
        }
    }
    sortie
}

pub fn analyser_qs(s: &str) -> Vec<(String, String)> {
    s.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (pourcent_decoder(k), pourcent_decoder(v)),
            None => (pourcent_decoder(p), String::new()),
        })
        .collect()
}

pub fn encoder_qs(paires: &[(&str, &str)]) -> String {
    paires.iter().map(|(k, v)| format!("{}={}", pourcent_encoder(k), pourcent_encoder(v))).collect::<Vec<_>>().join("&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn encodages() {
        assert_eq!(pourcent_decoder("a+b%20c%C3%A9%zz%4"), "a b cé%zz%4");
        assert_eq!(pourcent_encoder("a b/é"), "a%20b%2F%C3%A9");
        assert_eq!(analyser_qs("x=1&y=a%2Bb&z"), vec![("x".into(), "1".into()), ("y".into(), "a+b".into()), ("z".into(), "".into())]);
        assert_eq!(pourcent_decoder("%"), "%");
        assert_eq!(pourcent_decoder("%4"), "%4");
        assert_eq!(pourcent_decoder("%41"), "A");
    }

    #[test]
    fn requete_et_corps_borne() {
        let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(ecoute.local_addr().unwrap()).unwrap();
        let (mut serveur, _) = ecoute.accept().unwrap();
        client.write_all(b"POST /auth/breakglass?next=%2Fi HTTP/1.1\r\nCookie: a=1; session=xyz\r\nContent-Length: 7\r\n\r\nu=1&p=2").unwrap();
        let r = lire_requete(&mut serveur, "127.0.0.1".into()).unwrap();
        assert_eq!(r.chemin, "/auth/breakglass");
        assert_eq!(r.param("next").as_deref(), Some("/i"));
        assert_eq!(r.cookie("session").as_deref(), Some("xyz"));
        assert_eq!(r.formulaire(), vec![("u".into(), "1".into()), ("p".into(), "2".into())]);

        let mut client = TcpStream::connect(ecoute.local_addr().unwrap()).unwrap();
        let (mut serveur, _) = ecoute.accept().unwrap();
        serveur.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        client.write_all(b"POST / HTTP/1.1\r\nContent-Length: 40000000\r\n\r\n").unwrap();
        assert!(lire_requete(&mut serveur, "127.0.0.1".into()).is_err());
    }

    #[test]
    fn chunked_debordant() {
        assert!(decoder_chunked(b"ffffffffffffffff\r\nx").is_err());
        assert_eq!(decoder_chunked(b"3\r\nabc\r\n0\r\n\r\n").unwrap().unwrap(), b"abc");
    }
}
