#![cfg_attr(not(target_os = "macos"), allow(dead_code))] // le cycle ne tourne que sur le Mac ; sous Linux seuls les tests lisent ce module
//! Relais du poste vers Grignote. Claude Max n'est visible que du Mac : CodexBar y lit
//! le compte par cookie web. Toutes les 5 min, `CodexBarCLI usage --provider claude --format json`
//! (déjà installé avec CodexBar.app, délai 60 s) → mise en forme → `POST /api/poste/releve` de
//! Grignote (`Authorization: Bearer <poste.token>`).
//!
//! DÉPEND de `/Applications/CodexBar.app/Contents/Helpers/CodexBarCLI` : retirer CodexBar (lot 4)
//! exige de garder cette CLI ou de réimplémenter la lecture web de Claude.
//! Aucun jeton OAuth ici (ni trousseau, ni rafraîchissement) : le trousseau « Claude Code-credentials »
//! de ce Mac est un résidu, Claude Code n'y est pas installé. Le seul secret manipulé est
//! `poste.token`, qui ne transite que par l'entrée standard de `curl -K -`, jamais argv ni journal.
use crate::carte::epoch_iso;
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

const CLI: &str = "/Applications/CodexBar.app/Contents/Helpers/CodexBarCLI";
pub const PERIODE_S: u64 = 300;

/// Résumé du dernier tour (sans secret), lu par la fenêtre Réglages.
pub static DERNIER: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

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

/// Un fournisseur relevé par la CLI de CodexBar.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Releve {
    pub id: String,
    pub nom: Option<String>,
    pub compte: Option<String>,
    pub plan: Option<String>,
    pub usage: Usage,
    /// `usage.providerCost` : (utilisé, limite, devise, période)
    pub cout: Option<(f64, f64, String, String)>,
    /// `usage.details[].rows[]` : (libellé, valeur, secondaire)
    pub lignes: Vec<(String, String, Option<String>)>,
    /// Texte d'erreur quand le fournisseur répond en erreur.
    pub erreur: Option<String>,
    /// Solde prépayé (`providerCost.balance`, hors Claude) : (montant, devise).
    pub solde: Option<(f64, String)>,
}

/// Fournisseurs relayés (CodexBar du Mac les lit, le serveur non).
/// OpenCode retiré (décision de Fred, 2026-12-04 : réservé aux agents).
pub const FOURNISSEURS: [(&str, &str); 6] = [("claude", "Claude"), ("gemini", "Gemini"), ("grok", "Grok"), ("perplexity", "Perplexity"), ("kimi", "Kimi Code"), ("typesafe", "TypeSafe")];

fn nom_connu(id: &str) -> Option<String> {
    FOURNISSEURS.iter().find(|f| f.0 == id).map(|f| f.1.to_string())
}

fn fenetre(v: &Value, libelle: &str) -> Option<FenetreRelais> {
    let pct = v["usedPercent"].as_f64()?;
    Some(FenetreRelais {
        libelle: libelle.to_string(),
        utilise_pct: pct.clamp(0.0, 100.0),
        remise: v["resetsAt"].as_str().and_then(epoch_flex),
        duree_min: v["windowMinutes"].as_u64().unwrap_or(0) as u32,
    })
}

const MOIS_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// « Expires Dec 10 at 11:00 PM » (heure de Bruxelles, sans année) → epoch s. Décalage d'été
/// approché au mois (avril à octobre : +2 h, sinon +1 h).
pub fn echeance_texte(t: &str, maintenant_s: i64) -> Option<i64> {
    let mut m = t.split_whitespace().skip_while(|w| *w != "Expires").skip(1);
    let nom = m.next()?;
    let mois = MOIS_EN.iter().position(|x| *x == nom)? + 1;
    let jour: u32 = m.next()?.parse().ok()?;
    let _at = m.next()?;
    let hm = m.next()?.replace('\u{202f}', " ");
    let (h, mi) = hm.split_once(':')?;
    let (mut h, mi): (u32, u32) = (h.parse().ok()?, mi.parse().ok()?);
    let pm = t.contains("PM");
    let am = t.contains("AM");
    if pm && h < 12 {
        h += 12;
    }
    if am && h == 12 {
        h = 0;
    }
    let an: i64 = iso_z(maintenant_s).get(0..4)?.parse().ok()?;
    let local = epoch_iso(&format!("{an:04}-{mois:02}-{jour:02}T{h:02}:{mi:02}:00Z"))?;
    let decalage = if (4..=10).contains(&mois) { 7200 } else { 3600 };
    Some(local - decalage)
}

/// Sortie de `CodexBarCLI usage --provider <id> --format json` : tableau d'un élément par fournisseur.
pub fn analyser_cli(brut: &str, maintenant_s: i64) -> Result<Vec<Releve>, String> {
    let v: Value = serde_json::from_str(brut).map_err(|_| "CLI : JSON illisible".to_string())?;
    let liste = v.as_array().ok_or("CLI : tableau attendu")?;
    let mut sortie = vec![];
    for e in liste {
        let Some(id) = e["provider"].as_str().filter(|s| !s.is_empty()) else { continue };
        if e["error"]["kind"].as_str() == Some("args") {
            continue; // « unknown provider » : pas un fournisseur
        }
        if let Some(m) = e["error"]["message"].as_str() {
            let m: String = m.chars().take(160).collect();
            sortie.push(Releve { id: id.to_string(), nom: nom_connu(id), erreur: Some(crate::erreurs::nettoyer(&m, true)), ..Default::default() });
            continue;
        }
        let u = &e["usage"];
        let non_vide = |x: &Value| x.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
        let compte = non_vide(&u["accountEmail"]).or_else(|| non_vide(&u["identity"]["accountEmail"]));
        let plan = non_vide(&u["loginMethod"]).or_else(|| non_vide(&u["identity"]["loginMethod"])).map(|p| p.strip_prefix("Claude ").unwrap_or(&p).to_string());
        let mut fenetres = vec![];
        let defauts = if id == "claude" { ["Session", "Weekly", "Sonnet"] } else { ["Session", "Secondary", "Tertiary"] };
        for (cle, defaut) in ["primary", "secondary", "tertiary"].into_iter().zip(defauts) {
            let lib = e["rateWindowLabels"][cle].as_str().unwrap_or(defaut);
            if let Some(f) = fenetre(&u[cle], lib) {
                fenetres.push(f);
            }
        }
        for x in u["extraRateWindows"].as_array().into_iter().flatten() {
            // `claude-weekly-scoped-fable` → « Fable weekly » (libellé de CodexBar) ; sinon le titre brut.
            let titre = match x["id"].as_str().and_then(|i| i.strip_prefix("claude-weekly-scoped-")) {
                Some(m) if !m.is_empty() => {
                    let mut c = m.chars();
                    format!("{}{} weekly", c.next().map(|p| p.to_ascii_uppercase()).unwrap_or(' '), c.as_str())
                }
                _ => x["title"].as_str().unwrap_or("Fenêtre").to_string(),
            };
            if let Some(f) = fenetre(&x["window"], &titre) {
                fenetres.push(f);
            }
        }
        let mut credits = None;
        let mut lignes = vec![];
        for d in u["details"].as_array().into_iter().flatten() {
            for r in d["rows"].as_array().into_iter().flatten() {
                if r["label"].as_str() == Some("Limit Reset Credits") {
                    let n: u32 = r["value"].as_str().and_then(|s| s.split_whitespace().next()).and_then(|s| s.parse().ok()).unwrap_or(0);
                    let delais = r["secondaryValue"].as_str().and_then(|s| echeance_texte(s, maintenant_s)).into_iter().collect();
                    credits = Some((n, delais));
                } else if let (Some(l), Some(v)) = (r["label"].as_str(), r["value"].as_str()) {
                    lignes.push((l.to_string(), v.to_string(), r["secondaryValue"].as_str().map(String::from)));
                }
            }
        }
        let c = &u["providerCost"];
        let solde = c["balance"].as_f64().filter(|_| id != "claude").map(|b| (b, c["currencyCode"].as_str().unwrap_or("USD").to_string()));
        let cout = c["used"].as_f64().zip(c["limit"].as_f64()).map(|(x, l)| (x, l, c["currencyCode"].as_str().unwrap_or("EUR").to_string(), c["period"].as_str().unwrap_or("").to_string()));
        sortie.push(Releve { id: id.to_string(), nom: nom_connu(id), compte, plan, usage: Usage { fenetres, credits }, cout, lignes, erreur: None, solde });
    }
    Ok(sortie)
}

/// Corps du POST `/api/poste/releve` (contrat convenu avec le serveur de Grignote).
pub fn corps(maj_s: i64, relevés: &[Releve]) -> Value {
    let fournisseurs: Vec<Value> = relevés
        .iter()
        .map(|r| {
            let fen: Vec<Value> = r
                .usage
                .fenetres
                .iter()
                .map(|w| {
                    let mut o = json!({"libelle": w.libelle, "utilise_pct": w.utilise_pct});
                    if w.duree_min > 0 {
                        o["duree_min"] = json!(w.duree_min); // le serveur refuse 0 (1 à 525 600)
                    }
                    if let Some(x) = w.remise {
                        o["remise"] = json!(iso_z(x));
                    }
                    o
                })
                .collect();
            let mut f = json!({"id": r.id, "fenetres": fen});
            if let Some(n) = &r.nom {
                f["nom"] = json!(n);
            }
            if let Some((x, l, d, p)) = &r.cout {
                f["cout"] = json!({"utilise": x, "limite": l, "devise": d, "periode": p});
            }
            if !r.lignes.is_empty() {
                let l: Vec<Value> = r.lignes.iter().map(|(a, b, c)| {
                    let mut o = json!({"libelle": a, "valeur": b});
                    if let Some(c) = c {
                        o["secondaire"] = json!(c);
                    }
                    o
                }).collect();
                f["lignes"] = json!(l);
            }
            if let Some(e) = &r.erreur {
                f["erreur"] = json!(e);
            }
            if let Some((m, dev)) = &r.solde {
                f["solde"] = json!({"texte": format!("Balance: {m:.2} {dev}"), "montant": m, "devise": dev});
            }
            if let Some(c) = &r.compte {
                f["compte"] = json!(c);
            }
            if let Some(p) = &r.plan {
                f["plan"] = json!(p);
            }
            if let Some((n, delais)) = &r.usage.credits {
                f["credits_remise"] = json!({"disponibles": n, "delais": delais.iter().map(|t| iso_z(*t)).collect::<Vec<_>>()});
            }
            f
        })
        .collect();
    json!({"source": "mac-pro", "maj": iso_z(maj_s), "fournisseurs": fournisseurs})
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

/// Lance la CLI de CodexBar avec un délai de 60 s ; rend sa sortie standard.
fn lire_cli(fournisseur: &str) -> Result<String, String> {
    let mut e = Command::new(CLI)
        .args(["usage", "--provider", fournisseur, "--format", "json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("CodexBarCLI : {e}"))?;
    let debut = std::time::Instant::now();
    loop {
        match e.try_wait().map_err(|e| e.to_string())? {
            Some(_) => break,
            None if debut.elapsed().as_secs() >= 60 => {
                let _ = e.kill();
                let _ = e.wait();
                return Err("CodexBarCLI : délai de 60 s dépassé".into());
            }
            None => std::thread::sleep(std::time::Duration::from_millis(200)),
        }
    }
    let o = e.wait_with_output().map_err(|e| e.to_string())?;
    let sortie = String::from_utf8_lossy(&o.stdout).into_owned();
    // La CLI sort en code 1 quand le fournisseur répond en erreur, mais le JSON d'erreur est sur stdout.
    if !o.status.success() && !sortie.trim_start().starts_with('[') {
        let m: String = String::from_utf8_lossy(&o.stderr).trim().chars().take(200).collect();
        return Err(format!("CodexBarCLI : code {:?} {m}", o.status.code()));
    }
    Ok(sortie)
}

pub fn cycle() -> Issue {
    let r = cycle_interne();
    journal(&format!("issue = {r:?}"));
    r
}

fn cycle_interne() -> Issue {
    let t = maintenant();
    let Some(poste) = fichier_poste() else {
        return Issue::Saute("poste.token absent (~/Library/Application Support/Grignote/poste.token)".into());
    };
    // Un appel par fournisseur, en parallèle (60 s chacun au plus).
    let fils: Vec<_> = FOURNISSEURS.iter().map(|(id, _)| {
        let id = id.to_string();
        std::thread::spawn(move || (id.clone(), lire_cli(&id)))
    }).collect();
    let mut relevés: Vec<Releve> = vec![];
    for f in fils {
        let Ok((id, r)) = f.join() else { continue };
        match r.and_then(|b| analyser_cli(&b, t)) {
            Ok(mut v) => {
                journal(&format!("{id} : {}", v.iter().map(|x| match &x.erreur { Some(m) => format!("erreur fournisseur : {m}"), None => format!("{} fenêtre(s)", x.usage.fenetres.len()) }).collect::<Vec<_>>().join(", ")));
                relevés.append(&mut v);
            }
            Err(e) => journal(&format!("{id} : {e}")),
        }
    }
    let fen: usize = relevés.iter().map(|r| r.usage.fenetres.len()).sum();
    if !relevés.iter().any(|r| !r.usage.fenetres.is_empty()) {
        return Issue::Saute("CLI : aucune fenêtre (session web expirée ?)".into());
    }
    let corps = corps(t, &relevés).to_string();
    let Some(url) = crate::config::obtenir("poste_url").or_else(|| crate::config::sur_serveur("/api/poste/releve")) else {
        return Issue::Saute("serveur Grignote non configuré".into());
    };
    let h = vec![format!("Authorization: Bearer {poste}"), "Content-Type: application/json".to_string(), "Accept: application/json".to_string()];
    let mut envoi = curl(&config_curl(&url, &h, Some(&corps)));
    if matches!(envoi, Ok((422, _))) {
        // Serveur encore en contrat v1 : on ne renvoie que les fournisseurs à fenêtres.
        let seuls: Vec<Releve> = relevés.iter().filter(|r| !r.usage.fenetres.is_empty()).cloned().collect();
        journal("POST releve : 422, repli sur les seuls fournisseurs à fenêtres");
        envoi = curl(&config_curl(&url, &h, Some(&self::corps(t, &seuls).to_string())));
    }
    journal(&format!("POST releve : {}", match &envoi { Ok((c, _)) => format!("HTTP {c}"), Err(e) => format!("erreur {e}") }));
    match envoi {
        Ok((c, _)) if (200..300).contains(&c) => Issue::Poste { fenetres: fen },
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

    /// Échantillon fixe, forme mesurée de CodexBarCLI (valeurs fictives).
    const CLI_JSON: &str = r#"[{"rateWindowLabels":{"secondary":"Weekly"},
      "pace":{"secondary":{"deltaPercent":-2,"expectedUsedPercent":73,"willLastToReset":true}},
      "source":"web","provider":"claude",
      "usage":{"details":[{"rows":[{"label":"Limit Reset Credits","secondaryValue":"Expires Dec 10 at 11:00\u202fPM","value":"3 available"}]}],
        "secondary":{"usedPercent":71,"windowMinutes":10080,"resetsAt":"2026-12-06T09:00:00Z","resetDescription":"Dec 6 at 10:00AM"},
        "accountEmail":"","tertiary":null,
        "extraRateWindows":[{"title":"Fable only","id":"claude-weekly-scoped-fable","window":{"usedPercent":7,"windowMinutes":10080,"resetsAt":"2026-12-06T09:00:00Z"}}],
        "identity":{"providerID":"claude","accountEmail":"","loginMethod":"Claude Max 20x"},
        "updatedAt":"2026-12-04T11:29:23Z","primary":null,
        "providerCost":{"used":0,"period":"Extra usage","limit":0,"currencyCode":"EUR"},"loginMethod":"Claude Max 20x"}}]"#;

    #[test]
    fn cli_claude() {
        let t = epoch_iso("2026-12-04T11:30:00Z").unwrap();
        let r = analyser_cli(CLI_JSON, t).unwrap();
        assert_eq!(r.len(), 1);
        let c = &r[0];
        assert_eq!(c.id, "claude");
        assert_eq!(c.plan.as_deref(), Some("Max 20x"));
        assert_eq!(c.compte, None, "email vide : pas de compte");
        let lib: Vec<&str> = c.usage.fenetres.iter().map(|f| f.libelle.as_str()).collect();
        assert_eq!(lib, ["Weekly", "Fable weekly"], "primary et tertiary nuls sont ignorés");
        assert_eq!(c.usage.fenetres[0].utilise_pct, 71.0);
        assert_eq!(c.usage.fenetres[0].duree_min, 10080);
        assert_eq!(iso_z(c.usage.fenetres[0].remise.unwrap()), "2026-12-06T09:00:00Z");
        let (n, d) = c.usage.credits.clone().unwrap();
        assert_eq!(n, 3);
        assert_eq!(iso_z(d[0]), "2026-12-10T22:00:00Z");
    }

    #[test]
    fn corps_du_poste() {
        let t = epoch_iso("2026-12-04T11:30:00Z").unwrap();
        let mut r = analyser_cli(CLI_JSON, t).unwrap();
        r[0].compte = Some("a@b.c".into());
        let b = corps(t, &r);
        assert_eq!(b["source"], "mac-pro");
        assert_eq!(b["maj"], "2026-12-04T11:30:00Z");
        let f = &b["fournisseurs"][0];
        assert_eq!(f["id"], "claude");
        assert_eq!(f["plan"], "Max 20x");
        assert_eq!(f["compte"], "a@b.c");
        assert_eq!(f["fenetres"][0]["libelle"], "Weekly");
        assert_eq!(f["fenetres"][0]["remise"], "2026-12-06T09:00:00Z");
        assert_eq!(f["credits_remise"]["disponibles"], 3);
        let sans = corps(t, &analyser_cli(CLI_JSON, t).unwrap());
        assert!(sans["fournisseurs"][0].get("compte").is_none());
    }

    const CLI_ERREURS: &str = r#"[{"provider":"typesafe","source":"auto","error":{"kind":"provider","code":1,"message":"TypeSafe session expired."}},
      {"provider":"cli","error":{"kind":"args","message":"unknown provider"}}]"#;
    const CLI_COUT: &str = r#"[{"provider":"perplexity","usage":{"primary":{"usedPercent":12.5,"windowMinutes":43200},
      "providerCost":{"used":3.5,"limit":20,"currencyCode":"USD","period":"Monthly"},
      "details":[{"rows":[{"label":"Pro searches","value":"40 left","secondaryValue":"resets soon"},{"label":"Seul","value":"x"}]}]}}]"#;

    #[test]
    fn fournisseur_en_erreur() {
        let r = analyser_cli(CLI_ERREURS, 0).unwrap();
        assert_eq!(r.len(), 1, "l'erreur d'arguments n'est pas un fournisseur");
        assert_eq!(r[0].nom.as_deref(), Some("TypeSafe"));
        assert_eq!(r[0].erreur.as_deref(), Some("Session expirée."));
        let b = corps(0, &r);
        assert_eq!(b["fournisseurs"][0]["erreur"], "Session expirée.");
        assert_eq!(b["fournisseurs"][0]["fenetres"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn cout_et_lignes_v2() {
        let r = analyser_cli(CLI_COUT, 0).unwrap();
        assert_eq!(r[0].usage.fenetres[0].libelle, "Session");
        let f = &corps(0, &r)["fournisseurs"][0];
        assert_eq!(f["nom"], "Perplexity");
        assert_eq!(f["cout"]["utilise"], 3.5);
        assert_eq!(f["cout"]["limite"], 20.0);
        assert_eq!(f["cout"]["devise"], "USD");
        assert_eq!(f["cout"]["periode"], "Monthly");
        assert_eq!(f["lignes"][0]["libelle"], "Pro searches");
        assert_eq!(f["lignes"][0]["secondaire"], "resets soon");
        assert!(f["lignes"][1].get("secondaire").is_none());
        assert!(f.get("erreur").is_none());
    }

    #[test]
    fn duree_nulle_omise() {
        let r = analyser_cli(r#"[{"provider":"grok","usage":{"primary":{"usedPercent":10}}}]"#, 0).unwrap();
        assert_eq!(r[0].usage.fenetres[0].duree_min, 0);
        assert!(corps(0, &r)["fournisseurs"][0]["fenetres"][0].get("duree_min").is_none());
    }

    #[test]
    fn solde_hors_claude() {
        let j = r#"[{"provider":"kimi","usage":{"primary":{"usedPercent":1},"providerCost":{"used":0,"limit":0,"balance":4.5,"currencyCode":"USD"}}},
                    {"provider":"claude","usage":{"primary":{"usedPercent":1},"providerCost":{"used":0,"limit":0,"balance":0,"currencyCode":"EUR"}}}]"#;
        let r = analyser_cli(j, 0).unwrap();
        let b = corps(0, &r);
        assert_eq!(b["fournisseurs"][0]["solde"]["montant"], 4.5);
        assert_eq!(b["fournisseurs"][0]["solde"]["devise"], "USD");
        assert!(b["fournisseurs"][1].get("solde").is_none(), "pas de solde pour Claude");
    }

    #[test]
    fn entrees_invalides() {
        assert!(analyser_cli("pas du json", 0).is_err());
        assert!(analyser_cli("{}", 0).is_err());
        assert!(analyser_cli("[]", 0).unwrap().is_empty());
        assert!(analyser_cli(r#"[{"provider":"claude","usage":{}}]"#, 0).unwrap()[0].usage.fenetres.is_empty());
    }

    #[test]
    fn echeances() {
        let t = epoch_iso("2026-12-04T00:00:00Z").unwrap();
        assert_eq!(iso_z(echeance_texte("Expires Jul 1 at 12:30 AM", t).unwrap()), "2026-06-30T22:30:00Z");
        assert!(echeance_texte("n'importe quoi", t).is_none());
    }

    #[test]
    fn dates_iso() {
        assert_eq!(iso_z(epoch_flex("2026-12-04T16:00:00.5+01:00").unwrap()), "2026-12-04T15:00:00Z");
    }

    #[test]
    fn curl_config_echappe() {
        let c = config_curl("https://x/y", &["A: b\"c".into()], Some("{\"k\":1}"));
        assert!(c.contains("header = \"A: b\\\"c\""));
        assert!(c.contains("request = \"POST\""));
    }
}
