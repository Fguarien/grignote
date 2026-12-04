//! Relais d'un poste (le Mac) : `POST /api/poste/releve` dépose ce que le CodexBar du poste voit
//! (compte, plan, fenêtres Session/Weekly, crédits de remise, renouvellement) et que le serve de collector-host
//! ne voit pas. Authentification par jeton porteur (`GRIGNOTE_POSTE_TOKEN`, comparaison en temps constant) ;
//! le filtre d'IP est dans Caddy. Le dépôt est écrit atomiquement ; il est fusionné dans la vue pour le
//! fournisseur `id` tant que son `maj` a moins de 30 minutes (au-delà, la donnée du serve reprend la main).

use crate::codexbar::iso_en_secondes;
use serde_json::{json, Map, Value};
use std::path::Path;

pub const PEREMPTION_S: i64 = 30 * 60;

/// Jeton valide : en-tête `Authorization: Bearer <jeton>` égal au secret, en temps constant.
pub fn jeton_valide(entete: Option<&str>, secret: &str) -> bool {
    let Some(h) = entete else { return false };
    let Some(t) = h.strip_prefix("Bearer ").or_else(|| h.strip_prefix("bearer ")) else { return false };
    !secret.is_empty() && ring::constant_time::verify_slices_are_equal(t.trim().as_bytes(), secret.as_bytes()).is_ok()
}

fn texte(v: &Value, k: &str, max: usize) -> Result<Option<String>, String> {
    match v.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.chars().count() <= max && !s.chars().any(|c| c.is_control()) => Ok(Some(s.clone())),
        _ => Err(format!("`{k}` : texte de {max} caractères au plus attendu")),
    }
}

fn iso(v: &Value, k: &str) -> Result<Option<String>, String> {
    match v.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if iso_en_secondes(s).is_some() => Ok(Some(s.clone())),
        _ => Err(format!("`{k}` : horodatage ISO 8601 UTC attendu")),
    }
}

fn nombre(v: &Value, k: &str, lo: f64, hi: f64) -> Result<Option<f64>, String> {
    match v.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(x) => match x.as_f64() {
            Some(n) if n.is_finite() && n >= lo && n <= hi => Ok(Some(n)),
            _ => Err(format!("`{k}` : nombre entre {lo} et {hi} attendu")),
        },
    }
}

/// Valide le corps et en reconstruit une version assainie (champs connus seulement).
pub fn valider(corps: &[u8]) -> Result<Value, String> {
    let v: Value = serde_json::from_slice(corps).map_err(|e| format!("JSON illisible : {e}"))?;
    let source = texte(&v, "source", 40)?.ok_or("`source` requise")?;
    let maj = iso(&v, "maj")?.ok_or("`maj` requise")?;
    let liste = v.get("fournisseurs").and_then(|x| x.as_array()).ok_or("`fournisseurs` : tableau requis")?;
    if liste.len() > 40 {
        return Err("`fournisseurs` : 40 entrées au plus".into());
    }
    let mut sortie = Vec::new();
    for f in liste {
        let id = texte(f, "id", 40)?.ok_or("`id` requis")?;
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'_' || b == b'-') {
            return Err(format!("`id` invalide : {id}"));
        }
        let fens = f.get("fenetres").and_then(|x| x.as_array()).ok_or(format!("{id} : `fenetres` : tableau requis"))?;
        if fens.len() > 12 {
            return Err(format!("{id} : 12 fenêtres au plus"));
        }
        let mut ws = Vec::new();
        for w in fens {
            let libelle = texte(w, "libelle", 60)?.ok_or(format!("{id} : `libelle` requis"))?;
            let utilise = nombre(w, "utilise_pct", 0.0, 100.0)?.ok_or(format!("{id} : `utilise_pct` requis"))?;
            let mut o = Map::new();
            o.insert("libelle".into(), json!(libelle));
            o.insert("utilise_pct".into(), json!(utilise));
            if let Some(r) = iso(w, "remise")? {
                o.insert("remise".into(), json!(r));
            }
            if let Some(d) = nombre(w, "duree_min", 1.0, 525_600.0)? {
                o.insert("duree_min".into(), json!(d as i64));
            }
            ws.push(Value::Object(o));
        }
        let mut o = Map::new();
        o.insert("id".into(), json!(id));
        o.insert("fenetres".into(), json!(ws));
        if let Some(c) = texte(f, "compte", 120)? {
            o.insert("compte".into(), json!(c));
        }
        if let Some(p) = texte(f, "plan", 60)? {
            o.insert("plan".into(), json!(p));
        }
        if let Some(r) = iso(f, "renouvellement")? {
            o.insert("renouvellement".into(), json!(r));
        }
        // Contrat v2 (facultatif) : libellé, coût, lignes de détail, erreur.
        if let Some(n) = texte(f, "nom", 60)?.filter(|n| !n.is_empty()) {
            o.insert("nom".into(), json!(n));
        }
        if let Some(e) = texte(f, "erreur", 300)?.filter(|e| !e.is_empty()) {
            o.insert("erreur".into(), json!(e));
        }
        if let Some(s) = f.get("solde").filter(|s| !s.is_null()) {
            let t = texte(s, "texte", 160)?.filter(|t| !t.is_empty()).ok_or(format!("{id} : `solde.texte` requis"))?;
            let mut k = Map::new();
            k.insert("texte".into(), json!(t));
            if let Some(m) = nombre(s, "montant", -1e9, 1e9)? {
                k.insert("montant".into(), json!(m));
            }
            if let Some(d) = texte(s, "devise", 8)? {
                k.insert("devise".into(), json!(d));
            }
            o.insert("solde".into(), Value::Object(k));
        }
        if let Some(c) = f.get("cout").filter(|c| !c.is_null()) {
            let utilise = nombre(c, "utilise", 0.0, 1e9)?.ok_or(format!("{id} : `cout.utilise` requis"))?;
            let mut k = Map::new();
            k.insert("utilise".into(), json!(utilise));
            if let Some(l) = nombre(c, "limite", 0.0, 1e9)? {
                k.insert("limite".into(), json!(l));
            }
            if let Some(d) = texte(c, "devise", 8)? {
                k.insert("devise".into(), json!(d));
            }
            if let Some(d) = texte(c, "periode", 40)? {
                k.insert("periode".into(), json!(d));
            }
            o.insert("cout".into(), Value::Object(k));
        }
        if let Some(ls) = f.get("lignes").filter(|l| !l.is_null()) {
            let ls = ls.as_array().ok_or(format!("{id} : `lignes` : tableau attendu"))?;
            if ls.len() > 20 {
                return Err(format!("{id} : 20 lignes au plus"));
            }
            let mut sortie_l = Vec::new();
            for l in ls {
                let libelle = texte(l, "libelle", 80)?.ok_or(format!("{id} : ligne sans `libelle`"))?;
                let mut k = Map::new();
                k.insert("libelle".into(), json!(libelle));
                if let Some(v) = texte(l, "valeur", 120)? {
                    k.insert("valeur".into(), json!(v));
                }
                if let Some(s) = texte(l, "secondaire", 120)? {
                    k.insert("secondaire".into(), json!(s));
                }
                sortie_l.push(Value::Object(k));
            }
            o.insert("lignes".into(), json!(sortie_l));
        }
        if let Some(c) = f.get("credits_remise").filter(|c| !c.is_null()) {
            let dispo = nombre(c, "disponibles", 0.0, 1000.0)?.ok_or(format!("{id} : `credits_remise.disponibles` requis"))?;
            let delais = c.get("delais").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]);
            if delais.len() > 20 || delais.iter().any(|d| d.as_str().and_then(iso_en_secondes).is_none()) {
                return Err(format!("{id} : `credits_remise.delais` : 20 horodatages ISO au plus"));
            }
            o.insert("credits_remise".into(), json!({ "disponibles": dispo as i64, "delais": delais }));
        }
        sortie.push(Value::Object(o));
    }
    Ok(json!({ "source": source, "maj": maj, "fournisseurs": sortie }))
}

pub fn ecrire(chemin: &Path, doc: &Value) -> Result<(), String> {
    use std::io::Write;
    let dossier = chemin.parent().ok_or("chemin sans dossier")?;
    let tmp = dossier.join(format!(".poste.{}.tmp", std::process::id()));
    let mut f = std::fs::File::create(&tmp).map_err(|e| format!("{} : {e}", tmp.display()))?;
    f.write_all(&serde_json::to_vec(doc).map_err(|e| e.to_string())?).and_then(|_| f.sync_all()).map_err(|e| format!("{} : {e}", tmp.display()))?;
    drop(f);
    std::fs::rename(&tmp, chemin).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("rename → {} : {e}", chemin.display())
    })
}

pub fn lire(chemin: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(chemin).ok()?).ok()
}

/// Fusionne le dépôt dans la vue (avant `codexbar::enrichir`, qui calcule le rythme des fenêtres).
/// Sans effet si le dépôt est périmé (`maj` de plus de 30 min) ou daté du futur de plus de 5 min.
pub fn fusionner(vue: &mut Value, poste: &Value, maintenant: i64) {
    let Some(maj) = poste.get("maj").and_then(|x| x.as_str()).and_then(iso_en_secondes) else { return };
    if maintenant - maj > PEREMPTION_S || maj - maintenant > 300 {
        return;
    }
    let maj_txt = poste.get("maj").cloned().unwrap_or(Value::Null);
    let source = poste.get("source").cloned().unwrap_or(Value::Null);
    let Some(entrees) = poste.get("fournisseurs").and_then(|x| x.as_array()) else { return };
    let Some(cats) = vue.get_mut("categories").and_then(|x| x.as_array_mut()) else { return };
    for e in entrees {
        let Some(id) = e.get("id").and_then(|x| x.as_str()) else { continue };
        // OpenCode n'est plus utilisé (Fred, 2026-12-04) : un relais qui l'envoie encore n'en refait pas une carte.
        if id.starts_with("opencode") {
            continue;
        }
        let mut trouve = false;
        for c in cats.iter_mut() {
            let Some(fs) = c.get_mut("fournisseurs").and_then(|x| x.as_array_mut()) else { continue };
            for f in fs.iter_mut().filter(|f| f.get("id").and_then(|x| x.as_str()) == Some(id)) {
                trouve = true;
                appliquer_entree(f, e, false, &maj_txt, &source);
            }
        }
        if !trouve {
            // Id absent du relevé serveur : la carte est créée (catégorie « frontier », ou la première ;
            // les réglages la déplacent ensuite comme n'importe quelle carte).
            let mut f = json!({"id": id, "nom": e.get("nom").cloned().unwrap_or_else(|| json!(id)),
                "fenetres": [], "conso": {}, "etat": Value::Null, "erreur": Value::Null, "source": "mac"});
            appliquer_entree(&mut f, e, true, &maj_txt, &source);
            let i = cats.iter().position(|c| c.get("id").and_then(|x| x.as_str()) == Some("frontier")).unwrap_or(0);
            if let Some(fs) = cats.get_mut(i).and_then(|c| c.get_mut("fournisseurs")).and_then(|x| x.as_array_mut()) {
                fs.push(f);
            }
        }
    }
}

/// Dépose une entrée du poste sur une carte. Contrat v1 (compte, plan, fenêtres, crédits, renouvellement) :
/// le poste remplace. Contrat v2 (nom, coût, lignes, erreur) : le serveur prime, le poste ne comble
/// que les champs absents ; sur une carte créée par le poste il pose tout.
fn appliquer_entree(f: &mut Value, e: &Value, creee: bool, maj: &Value, source: &Value) {
    for k in ["compte", "plan", "renouvellement", "credits_remise"] {
        if let Some(x) = e.get(k).filter(|x| !x.is_null()) {
            f[k] = x.clone();
        }
    }
    let ws: Vec<Value> = e.get("fenetres").and_then(|x| x.as_array()).map(|a| a.iter().map(|w| {
        let u = w.get("utilise_pct").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let mut o = w.clone();
        o["restant_pct"] = json!(100.0 - u);
        o["genre"] = json!("poste");
        o
    }).collect()).unwrap_or_default();
    let muette = f.get("fenetres").and_then(|x| x.as_array()).is_none_or(|a| a.is_empty()) && f.get("etat").is_none_or(|x| x.is_null())
        && f.get("solde").is_none_or(|x| x.is_null()); // une carte qui a un solde (ex. crédit API) n'est pas « en erreur »
    if !ws.is_empty() {
        f["fenetres"] = json!(ws);
        f["erreur"] = Value::Null;
    }
    if creee || muette {
        if let Some(x) = e.get("erreur").filter(|x| !x.is_null()).filter(|_| ws.is_empty()) {
            f["erreur"] = x.clone();
        }
    }
    if f.get("nom").is_none_or(|x| x.is_null()) {
        if let Some(n) = e.get("nom") {
            f["nom"] = n.clone();
        }
    }
    for k in ["cout", "lignes", "solde"] {
        if f.get(k).is_none_or(|x| x.is_null()) {
            if let Some(x) = e.get(k).filter(|x| !x.is_null()) {
                f[k] = x.clone();
            }
        }
    }
    // Un coût borné se lit comme un budget (« utilisé / limite »), si le serveur n'en a pas.
    if f.get("etat").is_none_or(|x| x.is_null()) {
        if let Some(c) = e.get("cout") {
            if let (Some(u), Some(l)) = (c.get("utilise").and_then(|x| x.as_f64()), c.get("limite").and_then(|x| x.as_f64())) {
                f["etat"] = json!({"utilise": u, "limite": l, "restant": l - u,
                    "libelle": c.get("periode").cloned().unwrap_or(Value::Null), "source": "poste"});
            }
        }
    }
    f["maj"] = maj.clone();
    f["poste"] = source.clone();
    let _ = creee;
}

// ── Historique des fenêtres du poste (burndown intra-jour) ──────────────────────────────────────────

/// Écart minimal entre deux points d'une même fenêtre.
pub const POINT_MIN_S: i64 = 300;
/// Au-delà de cette taille, le fichier est réécrit sans ses plus vieilles lignes.
const HIST_MAX_OCTETS: u64 = 40 * 1024 * 1024;
/// Fenêtre de lecture pour dédoublonner : la fin du fichier suffit (les points sont ajoutés dans l'ordre).
const HIST_QUEUE_OCTETS: u64 = 128 * 1024;

fn ligne_t(l: &str) -> Option<i64> {
    serde_json::from_str::<Value>(l).ok()?.get("t")?.as_i64()
}

fn queue(chemin: &Path) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(chemin) else { return String::new() };
    let n = f.metadata().map(|m| m.len()).unwrap_or(0);
    let debut = n.saturating_sub(HIST_QUEUE_OCTETS);
    let mut b = Vec::new();
    if f.seek(SeekFrom::Start(debut)).is_err() || f.read_to_end(&mut b).is_err() {
        return String::new();
    }
    let s = String::from_utf8_lossy(&b).into_owned();
    // Une lecture partielle commence au milieu d'une ligne : on la saute.
    if debut > 0 { s.split_once('\n').map(|x| x.1.to_string()).unwrap_or_default() } else { s }
}

/// Ajoute un point `{t,id,libelle,utilise_pct}` par fenêtre du dépôt valide, au plus un toutes les 5 min par
/// (id, libelle), puis borne le fichier : lignes plus vieilles que `conservation_s` retirées, taille plafonnée.
/// Renvoie le nombre de points ajoutés. Appelé sous le verrou de l'état.
pub fn historique_ajouter(chemin: &Path, doc: &Value, maintenant: i64, conservation_s: i64) -> Result<usize, String> {
    use std::io::Write;
    let mut dernier: std::collections::HashMap<(String, String), i64> = std::collections::HashMap::new();
    for l in queue(chemin).lines() {
        if let Ok(v) = serde_json::from_str::<Value>(l) {
            if let (Some(t), Some(i), Some(w)) = (v["t"].as_i64(), v["id"].as_str(), v["libelle"].as_str()) {
                let e = dernier.entry((i.to_string(), w.to_string())).or_insert(t);
                *e = (*e).max(t);
            }
        }
    }
    let mut neufs = String::new();
    let mut n = 0;
    for f in doc["fournisseurs"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let id = f["id"].as_str().unwrap_or("");
        for w in f["fenetres"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            let (Some(lib), Some(u)) = (w["libelle"].as_str(), w["utilise_pct"].as_f64()) else { continue };
            if dernier.get(&(id.to_string(), lib.to_string())).is_some_and(|t| maintenant - t < POINT_MIN_S) {
                continue;
            }
            neufs.push_str(&json!({ "t": maintenant, "id": id, "libelle": lib, "utilise_pct": u }).to_string());
            neufs.push('\n');
            n += 1;
        }
    }
    if let Some(d) = chemin.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if n > 0 {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(chemin).map_err(|e| format!("{} : {e}", chemin.display()))?;
        f.write_all(neufs.as_bytes()).map_err(|e| format!("{} : {e}", chemin.display()))?;
    }
    // Bornage : première ligne trop vieille, ou fichier trop gros.
    let premiere = std::fs::File::open(chemin).ok().and_then(|f| {
        use std::io::BufRead;
        let mut s = String::new();
        std::io::BufReader::new(f).read_line(&mut s).ok().map(|_| s)
    });
    let vieux = premiere.as_deref().and_then(ligne_t).is_some_and(|t| t < maintenant - conservation_s);
    let gros = std::fs::metadata(chemin).map(|m| m.len() > HIST_MAX_OCTETS).unwrap_or(false);
    if vieux || gros {
        let tout = std::fs::read_to_string(chemin).map_err(|e| format!("{} : {e}", chemin.display()))?;
        let mut lignes: Vec<&str> = tout.lines().filter(|l| ligne_t(l).is_some_and(|t| t >= maintenant - conservation_s)).collect();
        if gros {
            let coupe = lignes.len() / 4;
            lignes.drain(..coupe);
        }
        let tmp = chemin.with_extension("tmp");
        std::fs::write(&tmp, lignes.iter().map(|l| format!("{l}\n")).collect::<String>()).map_err(|e| format!("{} : {e}", tmp.display()))?;
        std::fs::rename(&tmp, chemin).map_err(|e| format!("rename → {} : {e}", chemin.display()))?;
    }
    Ok(n)
}

/// Points du fichier (ordre du fichier), lignes illisibles ignorées.
pub fn historique_lire(chemin: &Path) -> Vec<Value> {
    std::fs::read_to_string(chemin).map(|s| s.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|v| v["t"].is_i64()).collect()).unwrap_or_default()
}

/// Jour calendaire Europe/Brussels (heure d'été UE : dernier dimanche de mars 01:00 UTC → dernier dimanche d'octobre 01:00 UTC).
pub fn jour_bruxelles(t: i64) -> String {
    let dernier_dimanche = |annee: i64, mois: i64| -> i64 {
        let fin = crate::usage::ordinal(&format!("{annee:04}-{mois:02}-31")).unwrap_or(0);
        fin - (fin + 4).rem_euclid(7) // 1970-01-01 = jeudi : (z+4)%7 = 0 pour un dimanche
    };
    let annee: i64 = crate::usage::jour_texte(t.div_euclid(86400))[..4].parse().unwrap_or(1970);
    let debut = dernier_dimanche(annee, 3) * 86400 + 3600;
    let fin = dernier_dimanche(annee, 10) * 86400 + 3600;
    let decalage = if t >= debut && t < fin { 7200 } else { 3600 };
    crate::usage::jour_texte((t + decalage).div_euclid(86400))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAJ: &str = "2026-12-04T12:00:00Z";

    fn doc_fenetres(p: f64) -> Value {
        json!({ "source": "mac", "maj": MAJ, "fournisseurs": [{ "id": "claude", "fenetres": [{ "libelle": "Weekly", "utilise_pct": p }] }] })
    }

    fn dossier_test(nom: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("grignote-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("poste-historique.jsonl")
    }

    #[test]
    fn historique_un_point_par_fenetre_toutes_les_5_minutes() {
        let f = dossier_test("dedoublonnage");
        assert_eq!(historique_ajouter(&f, &doc_fenetres(10.0), 1_000_000, 86400).unwrap(), 1);
        assert_eq!(historique_ajouter(&f, &doc_fenetres(11.0), 1_000_100, 86400).unwrap(), 0, "moins de 5 min");
        assert_eq!(historique_ajouter(&f, &doc_fenetres(12.0), 1_000_300, 86400).unwrap(), 1, "5 min pile");
        let pts = historique_lire(&f);
        assert_eq!(pts.len(), 2);
        assert_eq!(pts[1]["utilise_pct"], 12.0);
        assert_eq!(pts[1]["id"], "claude");
    }

    #[test]
    fn historique_borne_par_la_conservation() {
        let f = dossier_test("bornage");
        historique_ajouter(&f, &doc_fenetres(1.0), 1_000_000, 3600).unwrap();
        historique_ajouter(&f, &doc_fenetres(2.0), 1_001_000, 3600).unwrap();
        assert_eq!(historique_lire(&f).len(), 2);
        // 2 h plus tard : les deux anciens points sortent de la conservation d'1 h.
        historique_ajouter(&f, &doc_fenetres(3.0), 1_000_000 + 7300, 3600).unwrap();
        let pts = historique_lire(&f);
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0]["utilise_pct"], 3.0);
    }

    #[test]
    fn jour_bruxelles_gere_l_heure_d_ete() {
        // 2026-12-04 23:30 UTC = 2026-12-05 00:30 (hiver, +1). 2026-07-01 22:30 UTC = 2026-07-02 00:30 (été, +2).
        assert_eq!(jour_bruxelles(crate::usage::ordinal("2026-12-04").unwrap() * 86400 + 23 * 3600 + 1800), "2026-12-05");
        assert_eq!(jour_bruxelles(crate::usage::ordinal("2026-07-01").unwrap() * 86400 + 22 * 3600 + 1800), "2026-07-02");
        assert_eq!(jour_bruxelles(crate::usage::ordinal("2026-07-01").unwrap() * 86400 + 21 * 3600), "2026-07-01");
    }

    fn corps() -> Vec<u8> {
        json!({"source": "mac-pro", "maj": MAJ, "fournisseurs": [{"id": "claude", "compte": "a@b.c", "plan": "Max 20x",
            "fenetres": [{"libelle": "Session", "utilise_pct": 2.0, "remise": "2026-12-04T15:00:00Z", "duree_min": 300},
                         {"libelle": "Weekly", "utilise_pct": 32.0, "remise": "2026-12-06T08:00:00Z", "duree_min": 10080}],
            "credits_remise": {"disponibles": 3, "delais": ["2026-12-10T00:00:00Z"]}, "renouvellement": "2027-01-01T00:00:00Z"}]})
            .to_string().into_bytes()
    }

    #[test]
    fn une_carte_avec_solde_n_est_pas_mise_en_erreur_par_le_poste() {
        let mut f = json!({"id": "perplexity", "fenetres": [], "etat": null, "erreur": null,
            "solde": {"texte": "Crédit API : 9,74 $", "montant": 9.74, "devise": "USD"}});
        let e = json!({"id": "perplexity", "fenetres": [], "erreur": "Chrome cookie access needs Keychain permission"});
        appliquer_entree(&mut f, &e, false, &json!(MAJ), &json!("mac-pro"));
        assert!(f["erreur"].is_null());
        assert_eq!(f["solde"]["montant"], 9.74);
        let mut g = json!({"id": "x", "fenetres": [], "etat": null, "erreur": null});
        appliquer_entree(&mut g, &e, false, &json!(MAJ), &json!("mac-pro"));
        assert!(g["erreur"].is_string());
    }

    #[test]
    fn jeton_en_temps_constant() {
        assert!(jeton_valide(Some("Bearer s3cret"), "s3cret"));
        assert!(!jeton_valide(Some("Bearer s3cre"), "s3cret"));
        assert!(!jeton_valide(Some("Bearer s3cret"), ""));
        assert!(!jeton_valide(Some("s3cret"), "s3cret"));
        assert!(!jeton_valide(None, "s3cret"));
    }

    #[test]
    fn validation_accepte_le_contrat_et_refuse_le_reste() {
        let ok = valider(&corps()).unwrap();
        assert_eq!(ok["fournisseurs"][0]["fenetres"][1]["duree_min"], 10080);
        assert_eq!(ok["fournisseurs"][0]["credits_remise"]["disponibles"], 3);
        assert!(valider(b"pas du json").is_err());
        for mauvais in [
            json!({"source": "m", "maj": "hier", "fournisseurs": []}),
            json!({"source": "m", "maj": MAJ}),
            json!({"source": "m", "maj": MAJ, "fournisseurs": [{"id": "../x", "fenetres": []}]}),
            json!({"source": "m", "maj": MAJ, "fournisseurs": [{"id": "claude"}]}),
            json!({"source": "m", "maj": MAJ, "fournisseurs": [{"id": "claude", "fenetres": [{"libelle": "W", "utilise_pct": 140.0}]}]}),
            json!({"source": "m", "maj": MAJ, "fournisseurs": [{"id": "claude", "fenetres": [{"libelle": "W", "utilise_pct": 1.0, "remise": "x"}]}]}),
        ] {
            assert!(valider(mauvais.to_string().as_bytes()).is_err(), "{mauvais}");
        }
    }

    fn vue() -> Value {
        json!({"categories": [{"id": "frontier", "fournisseurs": [
            {"id": "claude", "nom": "Claude", "plan": "Admin API", "erreur": "x", "fenetres": [], "conso": {}},
            {"id": "grok", "nom": "Grok", "fenetres": []}]}]})
    }

    #[test]
    fn fusion_remplace_et_calcule_le_rythme() {
        let doc = valider(&corps()).unwrap();
        let now = iso_en_secondes("2026-12-04T12:10:00Z").unwrap();
        let mut v = vue();
        fusionner(&mut v, &doc, now);
        crate::codexbar::enrichir(&mut v, now);
        let c = &v["categories"][0]["fournisseurs"][0];
        assert_eq!(c["compte"], "a@b.c");
        assert_eq!(c["plan"], "Max 20x");
        assert_eq!(c["credits_remise"]["disponibles"], 3);
        assert_eq!(c["renouvellement"], "2027-01-01T00:00:00Z");
        assert_eq!(c["fenetres"].as_array().unwrap().len(), 2);
        assert_eq!(c["fenetres"][1]["restant_pct"], 68.0);
        assert_eq!(c["fenetres"][1]["duree_min"], 10080);
        assert!(c["fenetres"][1]["attendu_pct"].as_f64().is_some());
        assert!(c["fenetres"][1]["ecart_pct"].as_f64().is_some());
        assert!(c["fenetres"][1]["remise_dans_s"].as_i64().unwrap() > 0);
        assert!(c["erreur"].is_null());
        assert_eq!(c["maj"], MAJ);
        assert!(v["categories"][0]["fournisseurs"][1]["fenetres"].as_array().unwrap().is_empty());
    }

    #[test]
    fn depot_perime_ignore() {
        let doc = valider(&corps()).unwrap();
        let mut v = vue();
        fusionner(&mut v, &doc, iso_en_secondes("2026-12-04T12:31:00Z").unwrap());
        assert_eq!(v["categories"][0]["fournisseurs"][0]["plan"], "Admin API");
        let mut v2 = vue();
        fusionner(&mut v2, &doc, iso_en_secondes("2026-12-04T12:29:00Z").unwrap());
        assert_eq!(v2["categories"][0]["fournisseurs"][0]["plan"], "Max 20x");
    }

    fn corps_v2() -> Value {
        valider(json!({"source": "mac-pro", "maj": MAJ, "fournisseurs": [
            {"id": "perplexity", "nom": "Perplexity", "fenetres": [], "cout": {"utilise": 3.5, "limite": 50.0, "devise": "USD", "periode": "mois"},
             "lignes": [{"libelle": "Crédits", "valeur": "46,50 $", "secondaire": "recharge auto"}]},
            {"id": "kimi", "fenetres": [], "erreur": "cookie absent"},
            {"id": "grok", "nom": "Autre nom", "fenetres": [], "erreur": "poste", "lignes": [{"libelle": "L", "valeur": "1"}]}]})
            .to_string().as_bytes()).unwrap()
    }

    #[test]
    fn v2_cree_les_cartes_absentes_et_le_serveur_prime() {
        let now = iso_en_secondes("2026-12-04T12:05:00Z").unwrap();
        let mut v = vue();
        fusionner(&mut v, &corps_v2(), now);
        let fs = v["categories"][0]["fournisseurs"].as_array().unwrap();
        let get = |id: &str| fs.iter().find(|f| f["id"] == id).unwrap().clone();
        let p = get("perplexity");
        assert_eq!(p["source"], "mac");
        assert_eq!(p["nom"], "Perplexity");
        assert_eq!(p["etat"]["limite"], 50.0);
        assert_eq!(p["lignes"][0]["valeur"], "46,50 $");
        assert_eq!(get("kimi")["nom"], "kimi");
        assert_eq!(get("kimi")["erreur"], "cookie absent");
        // carte serveur existante : nom du serveur gardé, lignes comblées, pas de « source »
        let g = get("grok");
        assert_eq!(g["nom"], "Grok");
        assert_eq!(g["lignes"][0]["libelle"], "L");
        assert!(g.get("source").is_none());
        crate::codexbar::enrichir(&mut v, now);
    }

    #[test]
    fn solde_comble_le_vide_et_opencode_ignore() {
        let doc = valider(json!({"source": "m", "maj": MAJ, "fournisseurs": [
            {"id": "deepseek", "fenetres": [], "solde": {"texte": "$1.00", "montant": 1.0, "devise": "USD"}},
            {"id": "opencode", "fenetres": []}, {"id": "opencodego", "fenetres": []}]}).to_string().as_bytes()).unwrap();
        let mut v = json!({"categories": [{"id": "tokens", "fournisseurs": [
            {"id": "deepseek", "nom": "DeepSeek", "fenetres": [], "solde": null}]}]});
        fusionner(&mut v, &doc, iso_en_secondes("2026-12-04T12:01:00Z").unwrap());
        let fs = v["categories"][0]["fournisseurs"].as_array().unwrap();
        assert_eq!(fs.len(), 1);
        assert_eq!(fs[0]["solde"]["montant"], 1.0);
        assert!(valider(json!({"source": "m", "maj": MAJ, "fournisseurs": [{"id": "x", "fenetres": [], "solde": {"montant": 1}}]}).to_string().as_bytes()).is_err());
    }

    #[test]
    fn v2_validation() {
        for mauvais in [
            json!({"id": "x", "fenetres": [], "cout": {"limite": 3}}),
            json!({"id": "x", "fenetres": [], "lignes": [{"valeur": "v"}]}),
            json!({"id": "x", "fenetres": [], "lignes": "non"}),
            json!({"id": "x", "fenetres": [], "erreur": 5}),
        ] {
            let c = json!({"source": "m", "maj": MAJ, "fournisseurs": [mauvais]});
            assert!(valider(c.to_string().as_bytes()).is_err(), "{c}");
        }
    }

    #[test]
    fn ecriture_atomique_aller_retour() {
        let d = std::env::temp_dir().join(format!("poste-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("poste.json");
        let doc = valider(&corps()).unwrap();
        ecrire(&f, &doc).unwrap();
        assert_eq!(lire(&f).unwrap(), doc);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
