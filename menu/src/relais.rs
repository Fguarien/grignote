#![cfg_attr(not(target_os = "macos"), allow(dead_code))] // le cycle ne tourne que sur le Mac ; sous Linux seuls les tests lisent ce module
//! Relais Claude depuis le Mac : Claude Max n'est visible que par l'OAuth du compte,
//! présent seulement dans le trousseau du Mac. Toutes les 5 min : jeton OAuth de Claude Code
//! (trousseau, `Claude Code-credentials`) → `GET api.anthropic.com/api/oauth/usage` (+ `profile`)
//! → `POST /api/poste/releve` de Grignote (`Authorization: Bearer <poste.token>`).
//!
//! Règles de sécurité : le jeton OAuth n'est **jamais rafraîchi** ici (Claude Code s'en charge :
//! expiré = on saute le tour), **jamais** dans argv, un log ni un fichier — il ne transite que par
//! l'entrée standard de `curl -K -` (fichier de configuration lu sur stdin). Endpoint, en-têtes et
//! forme des réponses : CodexBar (Peter Steinberger, MIT), `ClaudeOAuthUsageFetcher.swift`.
//! macOS peut demander **une fois** l'accès au trousseau pour `grignote-menu` : attendu.
use crate::carte::epoch_iso;
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

const URL_USAGE: &str = "https://api.anthropic.com/api/oauth/usage?cedar_ember=1";
const URL_PROFIL: &str = "https://api.anthropic.com/api/oauth/profile";
const URL_POSTE: &str = "https://example.org/api/poste/releve";
pub const PERIODE_S: u64 = 300;

/// Résumé du dernier tour (sans secret), lu par la fenêtre Réglages.
pub static DERNIER: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Jeton OAuth lu dans le trousseau. `Debug` volontairement manuel : le jeton ne s'imprime jamais.
pub struct Identifiants {
    pub jeton: String,
    pub expire_ms: Option<i64>,
    pub abonnement: Option<String>,
    pub palier: Option<String>,
}
impl std::fmt::Debug for Identifiants {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Identifiants(jeton: ***, expire_ms: {:?})", self.expire_ms)
    }
}

/// `security -w` rend du JSON, ou le JSON encodé en hexadécimal quand l'élément n'est pas du texte
/// imprimable : on décode alors. Jamais d'écho du contenu.
pub fn decoder_trousseau(brut: &str) -> String {
    let t = brut.trim();
    if t.starts_with('{') {
        return t.to_string();
    }
    if !t.is_empty() && t.len() % 2 == 0 && t.bytes().all(|b| b.is_ascii_hexdigit()) {
        let octets: Vec<u8> = (0..t.len()).step_by(2).filter_map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok()).collect();
        if let Ok(x) = String::from_utf8(octets) {
            return x.trim().to_string();
        }
    }
    t.to_string()
}

/// Forme du texte lu, sans le contenu : pour le journal.
pub fn forme(brut: &str) -> String {
    let t = brut.trim();
    let hex = !t.is_empty() && t.bytes().all(|b| b.is_ascii_hexdigit());
    let b64 = !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=_-".contains(&b));
    let esp = t.bytes().filter(|b| *b == b' ').count();
    let nl = t.bytes().filter(|b| *b == b'\n').count();
    let non_ascii = t.bytes().filter(|b| !b.is_ascii()).count();
    format!("{} car., accolade : {}, hex : {}, base64/jeton : {}, espaces : {esp}, lignes : {nl}, non-ascii : {non_ascii}", t.len(), t.starts_with('{'), hex, b64)
}

pub fn identifiants(brut: &str) -> Result<Identifiants, String> {
    let decode = decoder_trousseau(brut);
    let v: Value = serde_json::from_str(&decode).map_err(|_| "trousseau : JSON illisible".to_string())?;
    let o = &v["claudeAiOauth"];
    let jeton = o["accessToken"].as_str().filter(|s| !s.is_empty()).ok_or("trousseau : pas de accessToken")?.to_string();
    let chaine = |k: &str| o[k].as_str().map(String::from).filter(|s| !s.is_empty());
    Ok(Identifiants { jeton, expire_ms: o["expiresAt"].as_f64().map(|x| x as i64), abonnement: chaine("subscriptionType"), palier: chaine("rateLimitTier") })
}

impl Identifiants {
    /// Expiré (ou expirant dans la minute) : on ne rafraîchit pas, on saute.
    pub fn expire(&self, maintenant_s: i64) -> bool {
        self.expire_ms.is_some_and(|ms| ms / 1000 <= maintenant_s + 60)
    }
}

fn mots(t: &str) -> Vec<String> {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|s| !s.is_empty()).map(String::from).collect()
}

/// « Max 20x », « Pro » : forfait compact de CodexBar (`ClaudePlan`), multiplicateur Max pris du palier.
pub fn libelle_plan(abonnement: Option<&str>, palier: Option<&str>) -> Option<String> {
    let plans = [("max", "Max"), ("pro", "Pro"), ("team", "Team"), ("enterprise", "Enterprise"), ("ultra", "Ultra")];
    let cherche = |t: Option<&str>| {
        let m = mots(t?);
        plans.iter().find(|(k, _)| m.iter().any(|w| w == k)).map(|(k, n)| (*k, *n))
    };
    let (k, nom) = cherche(abonnement).or_else(|| cherche(palier))?;
    if k == "max" {
        let m = mots(palier.unwrap_or(""));
        if let Some(i) = m.iter().position(|w| w == "max") {
            if let Some(x) = m.get(i + 1).filter(|x| x.ends_with('x') && x[..x.len() - 1].parse::<u32>().is_ok()) {
                return Some(format!("{nom} {x}"));
            }
        }
    }
    Some(nom.to_string())
}

// ───────────────────────── dates ISO ─────────────────────────

/// ISO 8601 avec fraction et décalage (`2026-12-04T16:00:00.123456+00:00`, `…Z`) → epoch s.
pub fn epoch_flex(s: &str) -> Option<i64> {
    let base = epoch_iso(s)?;
    let mut reste = s.get(19..)?;
    if let Some(f) = reste.strip_prefix('.') {
        let n = f.find(|c: char| !c.is_ascii_digit()).unwrap_or(f.len());
        reste = &f[n..];
    }
    let decalage = match reste {
        "" | "Z" | "z" => 0,
        r if (r.starts_with('+') || r.starts_with('-')) && r.len() >= 6 => {
            let sg = if r.starts_with('-') { -1 } else { 1 };
            let h: i64 = r.get(1..3)?.parse().ok()?;
            let m: i64 = r.get(4..6)?.parse().ok()?;
            sg * (h * 3600 + m * 60)
        }
        _ => return None,
    };
    Some(base - decalage)
}

/// epoch s → « 2026-12-04T09:42:44Z ».
pub fn iso_z(t: i64) -> String {
    let jours = t.div_euclid(86400);
    let s = t.rem_euclid(86400);
    let z = jours + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let jour = doy - (153 * mp + 2) / 5 + 1;
    let mois = if mp < 10 { mp + 3 } else { mp - 9 };
    let an = yoe + era * 400 + if mois <= 2 { 1 } else { 0 };
    format!("{an:04}-{mois:02}-{jour:02}T{:02}:{:02}:{:02}Z", s / 3600, (s % 3600) / 60, s % 60)
}

// ───────────────────────── réponses Anthropic ─────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct FenetreRelais {
    pub libelle: String,
    pub utilise_pct: f64,
    pub remise: Option<i64>,
    pub duree_min: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Usage {
    pub fenetres: Vec<FenetreRelais>,
    /// (reculs disponibles, échéances connues)
    pub credits: Option<(u32, Vec<i64>)>,
}

fn fenetre(v: &Value, libelle: &str, duree_min: u32) -> Option<FenetreRelais> {
    let u = v["utilization"].as_f64().filter(|x| x.is_finite())?;
    Some(FenetreRelais { libelle: libelle.into(), utilise_pct: u.clamp(0.0, 100.0), remise: v["resets_at"].as_str().and_then(epoch_flex), duree_min })
}

fn slug(t: &str) -> String {
    mots(t).join("-")
}

/// Réponse de `/api/oauth/usage` : Session (5 h), Weekly (7 j), Sonnet/Opus, limites hebdomadaires
/// par modèle (« Fable weekly »), crédits de remise (`cedar_ember`). Fenêtre sans `utilization` : ignorée.
pub fn analyser_usage(brut: &str, maintenant_s: i64) -> Result<Usage, String> {
    let v: Value = serde_json::from_str(brut).map_err(|_| "usage : JSON illisible".to_string())?;
    if !v.is_object() {
        return Err("usage : réponse inattendue".into());
    }
    let mut u = Usage::default();
    for (cle, lib, min) in [("five_hour", "Session", 300), ("seven_day", "Weekly", 10080), ("seven_day_sonnet", "Sonnet", 10080), ("seven_day_opus", "Opus", 10080)] {
        if let Some(w) = fenetre(&v[cle], lib, min) {
            u.fenetres.push(w);
        }
    }
    // Limites par modèle (`limits[]`, kind weekly_scoped) — hors « tous les modèles ».
    let mut vus: Vec<String> = vec![];
    for l in v["limits"].as_array().into_iter().flatten() {
        if l["group"].as_str() != Some("weekly") || l["kind"].as_str() != Some("weekly_scoped") {
            continue;
        }
        let Some(nom) = l["scope"]["model"]["display_name"].as_str().map(str::trim).filter(|s| !s.is_empty()) else { continue };
        let ident = l["scope"]["model"]["id"].as_str().filter(|s| !s.is_empty()).unwrap_or(nom);
        let (sn, si) = (slug(nom), slug(ident));
        if sn == "all-models" || si == "all-models" || si.ends_with("-all-models") || vus.contains(&si) {
            continue;
        }
        let Some(p) = l["percent"].as_f64().filter(|x| x.is_finite()) else { continue };
        vus.push(si);
        u.fenetres.push(FenetreRelais { libelle: format!("{nom} weekly"), utilise_pct: p.clamp(0.0, 100.0), remise: l["resets_at"].as_str().and_then(epoch_flex), duree_min: 10080 });
    }
    // Crédits : seulement si éligible ; un grant en pause, épuisé, futur ou expiré ne compte pas.
    let ce = &v["cedar_ember"];
    if ce["eligible"].as_bool() == Some(true) {
        let (mut n, mut delais) = (0u32, vec![]);
        for g in ce["grants"].as_array().into_iter().flatten() {
            let (Some(restants), Some(pause)) = (g["resets_left"].as_u64(), g["paused"].as_bool()) else { continue };
            let debut = g["starts_at"].as_str().and_then(epoch_flex);
            let fin = g["ends_at"].as_str().and_then(epoch_flex);
            if pause || restants == 0 || debut.is_some_and(|d| d > maintenant_s) || fin.is_some_and(|f| f <= maintenant_s) {
                continue;
            }
            n += restants as u32;
            if let Some(f) = fin {
                delais.extend(std::iter::repeat_n(f, restants as usize));
            }
        }
        delais.sort_unstable();
        if n > 0 {
            u.credits = Some((n, delais));
        }
    }
    Ok(u)
}

/// Réponse de `/api/oauth/profile` : adresse du compte.
pub fn analyser_profil(brut: &str) -> Option<String> {
    let v: Value = serde_json::from_str(brut).ok()?;
    for c in [&v["account"], &v] {
        for k in ["emailAddress", "email_address", "email"] {
            if let Some(e) = c[k].as_str().map(str::trim).filter(|s| s.contains('@')) {
                return Some(e.to_string());
            }
        }
    }
    None
}

/// Corps du POST `/api/poste/releve` (contrat convenu avec le serveur de Grignote).
pub fn corps(maj_s: i64, compte: Option<&str>, plan: Option<&str>, u: &Usage) -> Value {
    let fen: Vec<Value> = u
        .fenetres
        .iter()
        .map(|w| {
            let mut o = json!({"libelle": w.libelle, "utilise_pct": w.utilise_pct, "duree_min": w.duree_min});
            if let Some(r) = w.remise {
                o["remise"] = json!(iso_z(r));
            }
            o
        })
        .collect();
    let mut f = json!({"id": "claude", "fenetres": fen});
    if let Some(c) = compte {
        f["compte"] = json!(c);
    }
    if let Some(p) = plan {
        f["plan"] = json!(p);
    }
    if let Some((n, delais)) = &u.credits {
        f["credits_remise"] = json!({"disponibles": n, "delais": delais.iter().map(|t| iso_z(*t)).collect::<Vec<_>>()});
    }
    json!({"source": "mac-pro", "maj": iso_z(maj_s), "fournisseurs": [f]})
}

// ───────────────────────── curl sans secret en argv ─────────────────────────

/// Valeur de fichier de configuration curl entre guillemets (`\\`, `\"`, `\n`, `\r`, `\t`).
pub fn guillemets_curl(t: &str) -> String {
    let mut s = String::from('"');
    for c in t.chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            '"' => s.push_str("\\\""),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

/// Fichier de configuration `curl -K -` : l'URL, les en-têtes et le corps ne passent ni par argv ni
/// par le disque.
pub fn config_curl(url: &str, en_tetes: &[String], corps: Option<&str>) -> String {
    let mut c = format!("url = {}\n", guillemets_curl(url));
    for h in en_tetes {
        c += &format!("header = {}\n", guillemets_curl(h));
    }
    if let Some(b) = corps {
        c += &format!("request = \"POST\"\ndata-binary = {}\n", guillemets_curl(b));
    }
    c
}

/// Lance curl avec la configuration sur stdin ; rend (code HTTP, corps).
fn curl(config: &str) -> Result<(u16, String), String> {
    let mut e = Command::new("curl")
        .args(["-sS", "-m", "20", "-w", "\n%{http_code}", "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl : {e}"))?;
    e.stdin.take().ok_or("curl : stdin")?.write_all(config.as_bytes()).map_err(|e| e.to_string())?;
    let o = e.wait_with_output().map_err(|e| e.to_string())?;
    let s = String::from_utf8_lossy(&o.stdout).into_owned();
    let (corps, code) = s.rsplit_once('\n').ok_or_else(|| format!("curl : {}", String::from_utf8_lossy(&o.stderr).trim()))?;
    Ok((code.trim().parse().unwrap_or(0), corps.to_string()))
}

fn fichier_poste() -> Option<String> {
    let home = std::env::var("HOME").ok()?;
    let t = std::fs::read_to_string(format!("{home}/Library/Application Support/Grignote/poste.token")).ok()?;
    Some(t.trim().to_string()).filter(|t| !t.is_empty())
}

#[derive(Debug, PartialEq)]
pub enum Issue {
    Poste { fenetres: usize },
    Saute(String),
    Echec(String),
}

fn maintenant() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Un tour : trousseau → usage → profil → POST. Aucun jeton n'apparaît dans le résultat.
/// Journal ~/Library/Logs/grignote-menu.log : une ligne par étape, JAMAIS de jeton ni de corps.
pub fn journal(msg: &str) {
    use std::io::Write;
    let Ok(home) = std::env::var("HOME") else { return };
    let dir = std::path::Path::new(&home).join("Library/Logs");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("grignote-menu.log")) {
        let _ = writeln!(f, "{} relais : {}", iso_z(maintenant()), msg);
    }
}

pub fn cycle() -> Issue {
    let r = cycle_interne();
    journal(&format!("issue = {r:?}"));
    r
}

fn cycle_interne() -> Issue {
    let t = maintenant();
    let sortie = Command::new("security").args(["find-generic-password", "-s", "Claude Code-credentials", "-w"]).output();
    let brut = match sortie {
        Ok(o) if o.status.success() => {
            journal("trousseau : lu");
            String::from_utf8_lossy(&o.stdout).into_owned()
        }
        Ok(o) => {
            // stderr de `security` ne contient jamais le secret (message d'erreur seul).
            let e: String = String::from_utf8_lossy(&o.stderr).trim().chars().take(200).collect();
            journal(&format!("trousseau : refusé, code {:?} — {e}", o.status.code()));
            return Issue::Saute(format!("trousseau illisible (code {:?}) : {e}", o.status.code()));
        }
        Err(e) => {
            journal(&format!("trousseau : security introuvable — {e}"));
            return Issue::Saute("trousseau illisible : commande security absente".into());
        }
    };
    let id = match identifiants(&brut) {
        Ok(i) => i,
        Err(e) => {
            journal(&format!("trousseau : {e} ({})", forme(&brut)));
            return Issue::Saute(e);
        }
    };
    if id.expire(t) {
        return Issue::Saute("jeton expiré : Claude Code le rafraîchira, tour sauté".into());
    }
    let Some(poste) = fichier_poste() else {
        return Issue::Saute("poste.token absent (~/Library/Application Support/Grignote/poste.token)".into());
    };
    journal(&format!("jeton valide, plan {:?}, poste.token présent", id.abonnement));
    let en_tetes = vec![
        format!("Authorization: Bearer {}", id.jeton),
        "Accept: application/json".to_string(),
        "anthropic-beta: oauth-2025-04-20".to_string(),
        "User-Agent: claude-cli/2.1.0 (external, cli)".to_string(),
    ];
    let reponse = curl(&config_curl(URL_USAGE, &en_tetes, None));
    journal(&format!("usage : {}", match &reponse { Ok((c, b)) => format!("HTTP {c}, {} octets", b.len()), Err(e) => format!("erreur {e}") }));
    let usage = match reponse {
        Ok((200, b)) => match analyser_usage(&b, t) {
            Ok(u) => u,
            Err(e) => return Issue::Echec(e),
        },
        Ok((401, _)) => return Issue::Saute("usage : 401, jeton refusé (Claude Code le rafraîchira)".into()),
        Ok((429, _)) => return Issue::Saute("usage : 429, on réessaie au prochain tour".into()),
        Ok((c, _)) => return Issue::Echec(format!("usage : HTTP {c}")),
        Err(e) => return Issue::Echec(e),
    };
    let compte = match curl(&config_curl(URL_PROFIL, &en_tetes, None)) {
        Ok((200, b)) => analyser_profil(&b),
        _ => None,
    };
    let plan = libelle_plan(id.abonnement.as_deref(), id.palier.as_deref());
    let corps = corps(t, compte.as_deref(), plan.as_deref(), &usage).to_string();
    let url = std::env::var("GRIGNOTE_POSTE_URL").unwrap_or_else(|_| URL_POSTE.into());
    let mut h = vec![format!("Authorization: Bearer {poste}"), "Content-Type: application/json".to_string()];
    h.push("Accept: application/json".into());
    let envoi = curl(&config_curl(&url, &h, Some(&corps)));
    journal(&format!("POST releve : {}", match &envoi { Ok((c, _)) => format!("HTTP {c}"), Err(e) => format!("erreur {e}") }));
    match envoi {
        Ok((c, _)) if (200..300).contains(&c) => Issue::Poste { fenetres: usage.fenetres.len() },
        Ok((c, _)) => Issue::Echec(format!("POST releve : HTTP {c}")),
        Err(e) => Issue::Echec(e),
    }
}

/// Fil du relais : un tour toutes les 5 min, résultat résumé sur stderr (sans secret).
pub fn lancer_fil() {
    journal("fil du relais démarré");
    std::thread::spawn(|| loop {
        let ligne = match cycle() {
            Issue::Poste { fenetres } => format!("{fenetres} fenêtre(s) postée(s)"),
            Issue::Saute(r) => format!("tour sauté — {r}"),
            Issue::Echec(e) => format!("échec — {e}"),
        };
        eprintln!("relais : {ligne}");
        *DERNIER.lock().unwrap() = ligne;
        std::thread::sleep(std::time::Duration::from_secs(PERIODE_S));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRED: &str = r#"{"claudeAiOauth":{"accessToken":"sk-ant-oat01-SECRET","refreshToken":"R","expiresAt":1796400000000,"subscriptionType":"max","rateLimitTier":"default_claude_max_20x"}}"#;

    #[test]
    fn trousseau_hexadecimal() {
        let hex: String = CRED.bytes().map(|b| format!("{b:02x}")).collect();
        assert_eq!(identifiants(&hex).unwrap().jeton, "sk-ant-oat01-SECRET");
        assert!(identifiants("pas du json").is_err());
        assert!(!forme(CRED).contains("SECRET"));
    }

    #[test]
    fn trousseau_et_plan() {
        let i = identifiants(CRED).unwrap();
        assert_eq!(i.jeton, "sk-ant-oat01-SECRET");
        assert!(!format!("{i:?}").contains("SECRET"), "Debug ne doit pas imprimer le jeton");
        assert!(!i.expire(1796399000) && i.expire(1796399950) && i.expire(1796400001));
        assert_eq!(libelle_plan(i.abonnement.as_deref(), i.palier.as_deref()).as_deref(), Some("Max 20x"));
        assert_eq!(libelle_plan(Some("pro"), None).as_deref(), Some("Pro"));
        assert_eq!(libelle_plan(None, Some("default_claude_max_5x")).as_deref(), Some("Max 5x"));
        assert_eq!(libelle_plan(Some("max"), None).as_deref(), Some("Max"));
        assert_eq!(libelle_plan(Some("???"), None), None);
        assert!(identifiants("{}").is_err() && identifiants("pas du json").is_err());
    }

    #[test]
    fn dates() {
        assert_eq!(epoch_flex("2026-12-04T09:42:44Z"), Some(1796377364));
        assert_eq!(epoch_flex("2026-12-04T09:42:44.123456Z"), Some(1796377364));
        assert_eq!(epoch_flex("2026-12-04T10:42:44.5+01:00"), Some(1796377364));
        assert_eq!(epoch_flex("2026-12-04T05:42:44-04:00"), Some(1796377364));
        assert_eq!(epoch_flex("demain"), None);
        assert_eq!(iso_z(1796377364), "2026-12-04T09:42:44Z");
        assert_eq!(iso_z(0), "1970-01-01T00:00:00Z");
        assert_eq!(epoch_flex(&iso_z(951868800)), Some(951868800));
    }

    const USAGE: &str = r#"{
      "five_hour": {"utilization": 2.0, "resets_at": "2026-12-04T13:35:00.000000+00:00"},
      "seven_day": {"utilization": 68, "resets_at": "2026-12-06T08:00:00+00:00"},
      "seven_day_sonnet": {"utilization": null, "resets_at": null},
      "limits": [
        {"group":"weekly","kind":"weekly_scoped","percent":7,"resets_at":"2026-12-06T08:00:00Z","scope":{"model":{"id":"claude-fable","display_name":"Fable"}}},
        {"group":"weekly","kind":"weekly_scoped","percent":50,"scope":{"model":{"id":"all-models","display_name":"All models"}}},
        {"group":"weekly","kind":"weekly_scoped","percent":9,"scope":{"model":{"id":"claude-fable","display_name":"Fable"}}},
        {"group":"daily","kind":"x","percent":1}
      ],
      "cedar_ember": {"eligible": true, "grants": [
        {"resets_left": 2, "paused": false, "ends_at": "2026-12-10T12:00:00Z"},
        {"resets_left": 1, "paused": false, "starts_at": "2026-12-01T00:00:00Z", "ends_at": "2027-03-08T12:00:00Z"},
        {"resets_left": 4, "paused": true},
        {"resets_left": 1, "paused": false, "ends_at": "2026-11-01T00:00:00Z"},
        {"resets_left": 1}
      ]}
    }"#;

    #[test]
    fn usage() {
        let t = 1796377364; // 2026-12-04T09:42:44Z
        let u = analyser_usage(USAGE, t).unwrap();
        let noms: Vec<(&str, f64)> = u.fenetres.iter().map(|w| (w.libelle.as_str(), w.utilise_pct)).collect();
        assert_eq!(noms, [("Session", 2.0), ("Weekly", 68.0), ("Fable weekly", 7.0)]);
        assert_eq!(u.fenetres[0].duree_min, 300);
        assert_eq!(u.fenetres[1].duree_min, 10080);
        assert_eq!(u.fenetres[0].remise, Some(epoch_flex("2026-12-04T13:35:00Z").unwrap()));
        // 2 + 1 disponibles (le grant en pause, l'expiré et celui sans `paused` ne comptent pas).
        let (n, delais) = u.credits.unwrap();
        assert_eq!(n, 3);
        assert_eq!(delais.len(), 3);
        assert!(delais.windows(2).all(|w| w[0] <= w[1]));
        assert!(analyser_usage("[]", t).is_err() && analyser_usage("x", t).is_err());
        assert!(analyser_usage("{}", t).unwrap().fenetres.is_empty());
        let nu = analyser_usage(r#"{"cedar_ember":{"eligible":false,"grants":[{"resets_left":1,"paused":false}]}}"#, t).unwrap();
        assert!(nu.credits.is_none());
    }

    #[test]
    fn profil() {
        assert_eq!(analyser_profil(r#"{"account":{"email":"a@b.fr"},"organization":{}}"#).as_deref(), Some("a@b.fr"));
        assert_eq!(analyser_profil(r#"{"email_address":"c@d.eu"}"#).as_deref(), Some("c@d.eu"));
        assert_eq!(analyser_profil(r#"{"account":{"uuid":"x"}}"#), None);
        assert_eq!(analyser_profil("nope"), None);
    }

    #[test]
    fn corps_du_poste() {
        let t = 1796377364;
        let u = analyser_usage(USAGE, t).unwrap();
        let c = corps(t, Some("jean@example.org"), Some("Max 20x"), &u);
        assert_eq!(c["source"], "mac-pro");
        assert_eq!(c["maj"], "2026-12-04T09:42:44Z");
        let f = &c["fournisseurs"][0];
        assert_eq!(f["id"], "claude");
        assert_eq!(f["compte"], "jean@example.org");
        assert_eq!(f["plan"], "Max 20x");
        assert_eq!(f["fenetres"][0]["libelle"], "Session");
        assert_eq!(f["fenetres"][0]["remise"], "2026-12-04T13:35:00Z");
        assert_eq!(f["fenetres"][1]["duree_min"], 10080);
        assert_eq!(f["credits_remise"]["disponibles"], 3);
        assert_eq!(f["credits_remise"]["delais"].as_array().unwrap().len(), 3);
        // Facultatifs absents : pas de clé.
        let c2 = corps(t, None, None, &Usage::default());
        assert!(c2["fournisseurs"][0].get("compte").is_none() && c2["fournisseurs"][0].get("plan").is_none() && c2["fournisseurs"][0].get("credits_remise").is_none());
    }

    #[test]
    fn config_curl_ne_fuit_pas() {
        assert_eq!(guillemets_curl(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(guillemets_curl("l1\nl2"), "\"l1\\nl2\"");
        let c = config_curl("https://x/y", &["Authorization: Bearer S3CR3T".into()], Some(r#"{"a":"b"}"#));
        assert!(c.contains("url = \"https://x/y\"\n"));
        assert!(c.contains("header = \"Authorization: Bearer S3CR3T\"\n"));
        assert!(c.contains("request = \"POST\"\ndata-binary = \"{\\\"a\\\":\\\"b\\\"}\"\n"));
        assert!(!config_curl("u", &[], None).contains("data-binary"));
    }
}
