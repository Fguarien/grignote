//! Paramètres de Grignote : comptes (ajout, suppression, masquage), séparations (catégories nommées
//! et ordonnées avec leurs comptes), durée de conservation de l'historique, règles d'alerte.
//!
//! Persistance : UN fichier JSON dans le volume `/params` (écriture atomique : tmp + fsync +
//! rename, copie `.prev` de la version précédente = rollback d'un geste). Jamais de secret ici : une
//! clé d'API se pose par `set-secret` (the secret store), la page n'affiche que la consigne.
//!
//! Toute la logique est PURE (valider, appliquer à la vue, évaluer les alertes) et testée ; seuls
//! `charger` et `sauver` touchent le disque.
//!
//! Qui lit quoi : grignote-web applique séparations, masques, noms et alertes à la vue à
//! chaque requête (`appliquer`) ; `the collector` (fleet-tools) lit le même fichier pour la durée
//! de conservation (élagage des fichiers jour) et pour les comptes ajoutés (source CodexBar ou
//! famille LiteLLM).

use serde_json::{json, Map, Value};
use std::path::Path;

pub const CONSERVATION_MIN: u32 = 30;
pub const CONSERVATION_MAX: u32 = 3650;
pub const CONSERVATION_DEFAUT: u32 = 365;
const MAX_CATEGORIES: usize = 12;
const MAX_COMPTES: usize = 100;
const MAX_REGLES: usize = 50;

#[derive(Clone, Debug, PartialEq)]
pub struct Categorie {
    pub id: String,
    pub nom_fr: String,
    pub nom_en: String,
    pub desc_fr: String,
    pub desc_en: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Compte {
    pub id: String,
    /// Nom d'affichage imposé ; sinon celui du relevé.
    pub nom: Option<String>,
    /// Catégorie imposée ; sinon la catégorie d'origine du relevé.
    pub categorie: Option<String>,
    pub masque: bool,
    pub supprime: bool,
    /// Ajouté à la main (absent du relevé de base) : porte sa source.
    pub personnalise: bool,
    pub codexbar: Option<String>,
    pub famille: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Regle {
    pub id: String,
    /// `tous`, `compte:<id>` ou `categorie:<id>`.
    pub cible: String,
    /// `quota_pct` (fenêtre de quota utilisée à N %) ou `depense_eur` (dépense de la période >= N €).
    pub genre: String,
    pub seuil: f64,
    pub periode: String,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parametres {
    pub revision: u64,
    pub maj: String,
    pub conservation_jours: u32,
    pub categories: Vec<Categorie>,
    pub comptes: Vec<Compte>,
    pub alertes_actives: bool,
    pub regles: Vec<Regle>,
}

fn cat(id: &str, fr: &str, en: &str, dfr: &str, den: &str) -> Categorie {
    Categorie { id: id.into(), nom_fr: fr.into(), nom_en: en.into(), desc_fr: dfr.into(), desc_en: den.into() }
}

impl Default for Parametres {
    /// Les quatre séparations d'origine : le rendu est identique tant que rien n'est changé.
    fn default() -> Self {
        Parametres {
            revision: 0,
            maj: String::new(),
            conservation_jours: CONSERVATION_DEFAUT,
            categories: vec![
                cat("cloud", "Cloud Providers", "Cloud Providers", "Infra et services facturés", "Infrastructure and billed services"),
                cat("frontier", "Frontier Model Providers", "Frontier Model Providers", "Abonnements à quotas", "Quota subscriptions"),
                cat("tokens", "Tokens Providers", "Tokens Providers", "API au jeton", "Pay-per-token APIs"),
                cat("services", "Services Providers", "Services Providers", "API métier", "Business APIs"),
            ],
            comptes: Vec::new(),
            alertes_actives: true,
            regles: Vec::new(),
        }
    }
}

// ─── validation ──────────────────────────────────────────────────────────────────────────────

fn id_valide(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 32 && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-' || *c == b'_')
}

fn source_valide(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && !s.starts_with('.') && !s.contains("..")
        && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_' | b'.'))
}

fn texte(v: &Value, cle: &str, max: usize) -> Result<String, String> {
    let s = v.get(cle).and_then(Value::as_str).unwrap_or("").trim().to_string();
    if s.chars().count() > max {
        return Err(format!("« {cle} » dépasse {max} caractères"));
    }
    if s.chars().any(|c| c.is_control()) {
        return Err(format!("« {cle} » contient un caractère de contrôle"));
    }
    Ok(s)
}

fn texte_opt(v: &Value, cle: &str, max: usize) -> Result<Option<String>, String> {
    let s = texte(v, cle, max)?;
    Ok(if s.is_empty() { None } else { Some(s) })
}

/// Lit un document JSON de paramètres ; rend la première erreur, en clair. `revision` et `maj`
/// sont posés par le serveur, jamais lus du client.
pub fn depuis_json(v: &Value) -> Result<Parametres, String> {
    let obj = v.as_object().ok_or("le document doit être un objet JSON")?;
    let mut p = Parametres::default();

    if let Some(c) = obj.get("conservation_jours") {
        let n = c.as_u64().ok_or("« conservation_jours » doit être un entier")?;
        if n < CONSERVATION_MIN as u64 || n > CONSERVATION_MAX as u64 {
            return Err(format!("« conservation_jours » doit être entre {CONSERVATION_MIN} et {CONSERVATION_MAX}"));
        }
        p.conservation_jours = n as u32;
    }

    if let Some(l) = obj.get("categories") {
        let l = l.as_array().ok_or("« categories » doit être une liste")?;
        if l.is_empty() || l.len() > MAX_CATEGORIES {
            return Err(format!("« categories » : de 1 à {MAX_CATEGORIES} séparations"));
        }
        let mut vues: Vec<Categorie> = Vec::new();
        for c in l {
            let id = texte(c, "id", 32)?;
            if !id_valide(&id) {
                return Err(format!("séparation : identifiant « {id} » invalide (a-z, 0-9, - _, 32 max)"));
            }
            if vues.iter().any(|x| x.id == id) {
                return Err(format!("séparation « {id} » en double"));
            }
            let nom_fr = texte(c, "nom_fr", 60)?;
            let nom_en = texte(c, "nom_en", 60)?;
            if nom_fr.is_empty() && nom_en.is_empty() {
                return Err(format!("séparation « {id} » : un nom (FR ou EN) est requis"));
            }
            vues.push(Categorie {
                id,
                nom_fr: if nom_fr.is_empty() { nom_en.clone() } else { nom_fr.clone() },
                nom_en: if nom_en.is_empty() { nom_fr } else { nom_en },
                desc_fr: texte(c, "desc_fr", 120)?,
                desc_en: texte(c, "desc_en", 120)?,
            });
        }
        p.categories = vues;
    }

    if let Some(l) = obj.get("comptes") {
        let l = l.as_array().ok_or("« comptes » doit être une liste")?;
        if l.len() > MAX_COMPTES {
            return Err(format!("« comptes » : {MAX_COMPTES} au plus"));
        }
        for c in l {
            let id = texte(c, "id", 32)?;
            if !id_valide(&id) {
                return Err(format!("compte : identifiant « {id} » invalide (a-z, 0-9, - _, 32 max)"));
            }
            if p.comptes.iter().any(|x| x.id == id) {
                return Err(format!("compte « {id} » en double"));
            }
            let categorie = texte_opt(c, "categorie", 32)?;
            if let Some(k) = &categorie {
                if !p.categories.iter().any(|x| &x.id == k) {
                    return Err(format!("compte « {id} » : la séparation « {k} » n'existe pas"));
                }
            }
            let personnalise = c.get("personnalise").and_then(Value::as_bool).unwrap_or(false);
            let codexbar = texte_opt(c, "codexbar", 40)?;
            let famille = texte_opt(c, "famille", 40)?;
            for (n, s) in [("codexbar", &codexbar), ("famille", &famille)] {
                if let Some(s) = s {
                    if !source_valide(s) {
                        return Err(format!("compte « {id} » : source « {n} » invalide"));
                    }
                }
            }
            let nom = texte_opt(c, "nom", 60)?;
            if personnalise && nom.is_none() {
                return Err(format!("compte ajouté « {id} » : un nom est requis"));
            }
            if personnalise && codexbar.is_none() && famille.is_none() {
                return Err(format!("compte ajouté « {id} » : une source est requise (fournisseur du catalogue ou famille LiteLLM)"));
            }
            p.comptes.push(Compte {
                id,
                nom,
                categorie,
                masque: c.get("masque").and_then(Value::as_bool).unwrap_or(false),
                supprime: c.get("supprime").and_then(Value::as_bool).unwrap_or(false),
                personnalise,
                codexbar: if personnalise { codexbar } else { None },
                famille: if personnalise { famille } else { None },
            });
        }
    }

    if let Some(a) = obj.get("alertes") {
        p.alertes_actives = a.get("actives").and_then(Value::as_bool).unwrap_or(true);
        if let Some(l) = a.get("regles") {
            let l = l.as_array().ok_or("« alertes.regles » doit être une liste")?;
            if l.len() > MAX_REGLES {
                return Err(format!("« alertes.regles » : {MAX_REGLES} au plus"));
            }
            for r in l {
                let id = texte(r, "id", 32)?;
                if !id_valide(&id) {
                    return Err(format!("règle : identifiant « {id} » invalide"));
                }
                if p.regles.iter().any(|x| x.id == id) {
                    return Err(format!("règle « {id} » en double"));
                }
                let cible = texte(r, "cible", 40)?;
                let ok_cible = cible == "tous"
                    || cible.strip_prefix("compte:").is_some_and(id_valide)
                    || cible.strip_prefix("categorie:").is_some_and(|k| p.categories.iter().any(|c| c.id == k));
                if !ok_cible {
                    return Err(format!("règle « {id} » : cible « {cible} » invalide (tous, compte:<id>, categorie:<id> existante)"));
                }
                let genre = texte(r, "genre", 20)?;
                let seuil = r.get("seuil").and_then(Value::as_f64).ok_or_else(|| format!("règle « {id} » : « seuil » doit être un nombre"))?;
                let periode = texte_opt(r, "periode", 12)?.unwrap_or_else(|| "mois".into());
                match genre.as_str() {
                    "quota_pct" if (1.0..=100.0).contains(&seuil) => {}
                    "quota_pct" => return Err(format!("règle « {id} » : un seuil de quota est entre 1 et 100 %")),
                    "depense_eur" if seuil > 0.0 && seuil <= 1_000_000.0 && seuil.is_finite() => {
                        if !["aujourdhui", "recent", "7j", "30j", "mois"].contains(&periode.as_str()) {
                            return Err(format!("règle « {id} » : période « {periode} » inconnue"));
                        }
                    }
                    "depense_eur" => return Err(format!("règle « {id} » : un seuil de dépense est entre 0 et 1 000 000 €")),
                    autre => return Err(format!("règle « {id} » : genre « {autre} » inconnu (quota_pct, depense_eur)")),
                }
                p.regles.push(Regle { id, cible, genre, seuil, periode, active: r.get("active").and_then(Value::as_bool).unwrap_or(true) });
            }
        }
    }
    Ok(p)
}

impl Parametres {
    pub fn to_json(&self) -> Value {
        json!({
            "version": 1,
            "revision": self.revision,
            "maj": self.maj,
            "conservation_jours": self.conservation_jours,
            "categories": self.categories.iter().map(|c| json!({
                "id": c.id, "nom_fr": c.nom_fr, "nom_en": c.nom_en, "desc_fr": c.desc_fr, "desc_en": c.desc_en })).collect::<Vec<_>>(),
            "comptes": self.comptes.iter().map(|c| json!({
                "id": c.id, "nom": c.nom, "categorie": c.categorie, "masque": c.masque, "supprime": c.supprime,
                "personnalise": c.personnalise, "codexbar": c.codexbar, "famille": c.famille })).collect::<Vec<_>>(),
            "alertes": { "actives": self.alertes_actives, "regles": self.regles.iter().map(|r| json!({
                "id": r.id, "cible": r.cible, "genre": r.genre, "seuil": r.seuil, "periode": r.periode, "active": r.active })).collect::<Vec<_>>() },
        })
    }

    fn compte(&self, id: &str) -> Option<&Compte> {
        self.comptes.iter().find(|c| c.id == id)
    }
}

// ─── disque ──────────────────────────────────────────────────────────────────────────────────

/// Absent → paramètres par défaut. Illisible ou invalide → erreur : l'appelant sert les valeurs par
/// défaut en le DISANT, et n'écrase pas le fichier tant que personne n'a enregistré.
pub fn charger(chemin: &Path) -> Result<Parametres, String> {
    let octets = match std::fs::read(chemin) {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Parametres::default()),
        Err(e) => return Err(format!("{} illisible : {e}", chemin.display())),
    };
    let v: Value = serde_json::from_slice(&octets).map_err(|e| format!("{} : JSON invalide ({e})", chemin.display()))?;
    let mut p = depuis_json(&v).map_err(|e| format!("{} : {e}", chemin.display()))?;
    p.revision = v.get("revision").and_then(Value::as_u64).unwrap_or(0);
    p.maj = v.get("maj").and_then(Value::as_str).unwrap_or("").to_string();
    Ok(p)
}

/// Écriture atomique : fichier voisin, fsync, rename ; l'ancienne version est gardée en `.prev`.
pub fn sauver(chemin: &Path, p: &Parametres) -> Result<(), String> {
    use std::io::Write;
    let dossier = chemin.parent().ok_or("chemin sans dossier")?;
    let tmp = dossier.join(format!(".parametres.{}.tmp", std::process::id()));
    let corps = serde_json::to_vec_pretty(&p.to_json()).map_err(|e| e.to_string())?;
    let mut f = std::fs::File::create(&tmp).map_err(|e| format!("{} : {e}", tmp.display()))?;
    f.write_all(&corps).and_then(|_| f.write_all(b"\n")).and_then(|_| f.sync_all()).map_err(|e| format!("{} : {e}", tmp.display()))?;
    drop(f);
    if chemin.exists() {
        let prev = dossier.join(format!("{}.prev", chemin.file_name().and_then(|n| n.to_str()).unwrap_or("parametres.json")));
        let _ = std::fs::copy(chemin, prev);
    }
    std::fs::rename(&tmp, chemin).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("rename → {} : {e}", chemin.display())
    })
}

// ─── application à la vue ────────────────────────────────────────────────────────────────────

fn tableau<'a>(v: &'a Value, cle: &str) -> &'a [Value] {
    v.get(cle).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn str_de<'a>(v: &'a Value, cle: &str) -> &'a str {
    v.get(cle).and_then(Value::as_str).unwrap_or("")
}

/// Carte d'un compte ajouté à la main que le relevé ne connaît pas encore (prochain passage du
/// timer, au plus 30 min) : visible tout de suite, avec ce qu'on attend.
fn carte_en_attente(c: &Compte, periodes: Option<&Value>) -> Value {
    let mut conso = Map::new();
    for (k, p) in periodes.and_then(Value::as_object).into_iter().flatten() {
        conso.insert(k.clone(), json!({ "eur": 0.0, "requetes": 0, "jetons": 0, "debut": p.get("debut"), "fin": p.get("fin") }));
    }
    json!({ "id": c.id, "nom": c.nom, "icone": Value::Null, "conso": conso, "serie": [], "plan": Value::Null,
        "erreur": Value::Null, "fenetres": [], "etat": Value::Null, "en_attente": true })
}

/// Vue effective : séparations, ordre, masques, suppressions, noms et alertes des paramètres
/// appliqués à `vue.json`. La vue d'origine n'est pas modifiée. Les comptes masqués sont listés
/// dans `masques` (la page Paramètres les montre), les supprimés disparaissent.
pub fn appliquer(vue: &Value, p: &Parametres) -> Value {
    // Tous les comptes de la vue, avec leur catégorie d'origine.
    let mut tous: Vec<(String, Value)> = Vec::new(); // (catégorie d'origine, carte)
    for c in tableau(vue, "categories") {
        for f in tableau(c, "fournisseurs") {
            tous.push((str_de(c, "id").to_string(), f.clone()));
        }
    }
    for c in p.comptes.iter().filter(|c| c.personnalise && !c.supprime) {
        if !tous.iter().any(|(_, f)| str_de(f, "id") == c.id) {
            tous.push((String::new(), carte_en_attente(c, vue.get("periodes"))));
        }
    }

    let existe = |k: &str| p.categories.iter().any(|c| c.id == k);
    let mut par_cat: Vec<Vec<Value>> = vec![Vec::new(); p.categories.len()];
    let mut non_classes: Vec<Value> = Vec::new();
    let mut masques: Vec<String> = Vec::new();
    let mut caches: Vec<String> = Vec::new(); // masqués ou supprimés : leurs alertes se taisent
    for (origine, mut carte) in tous {
        let id = str_de(&carte, "id").to_string();
        let reglage = p.compte(&id);
        if reglage.is_some_and(|c| c.supprime) {
            caches.push(id);
            continue;
        }
        if let Some(nom) = reglage.and_then(|c| c.nom.clone()) {
            carte["nom"] = json!(nom);
        }
        if reglage.is_some_and(|c| c.masque) {
            masques.push(id.clone());
            caches.push(id);
            continue;
        }
        let k = reglage.and_then(|c| c.categorie.clone()).filter(|k| existe(k)).or_else(|| Some(origine).filter(|k| existe(k)));
        match k.and_then(|k| p.categories.iter().position(|c| c.id == k)) {
            Some(i) => par_cat[i].push(carte),
            None => non_classes.push(carte),
        }
    }

    let mut categories: Vec<Value> = p.categories.iter().zip(par_cat).map(|(c, f)| json!({
        "id": c.id, "nom_fr": c.nom_fr, "nom_en": c.nom_en, "desc_fr": c.desc_fr, "desc_en": c.desc_en, "fournisseurs": f })).collect();
    if !non_classes.is_empty() {
        categories.push(json!({ "id": "autres", "nom_fr": "Non classés", "nom_en": "Unassigned",
            "desc_fr": "Comptes sans séparation", "desc_en": "Accounts without a section", "fournisseurs": non_classes }));
    }

    let mut alertes: Vec<Value> = tableau(vue, "alertes").iter()
        .filter(|a| !caches.iter().any(|c| c == str_de(a, "id"))).cloned().collect();
    let mut sortie = vue.clone();
    sortie["categories"] = json!(categories);
    if p.alertes_actives {
        alertes.extend(evaluer_regles(&categories, vue.get("periodes"), &p.regles, str_de(vue, "maj")));
    }
    sortie["alertes"] = json!(alertes);
    sortie["masques"] = json!(masques);
    sortie["parametres_revision"] = json!(p.revision);
    sortie
}

fn cible_vise(cible: &str, cat_id: &str, compte_id: &str) -> bool {
    cible == "tous" || cible.strip_prefix("compte:") == Some(compte_id) || cible.strip_prefix("categorie:") == Some(cat_id)
}

fn slug(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect()
}

/// Alertes des règles de l'utilisateur sur la vue effective. Clé stable pour un même franchissement
/// (quota : fenêtre + remise à zéro ; dépense : début de période) — l'agent de notification ne
/// notifie qu'une fois par clé, et la réémet si la situation disparaît puis revient.
pub fn evaluer_regles(categories: &[Value], periodes: Option<&Value>, regles: &[Regle], maj: &str) -> Vec<Value> {
    let mois = maj.get(..7).unwrap_or("");
    let mut a = Vec::new();
    for r in regles.iter().filter(|r| r.active) {
        for c in categories {
            let cat_id = str_de(c, "id");
            for f in tableau(c, "fournisseurs") {
                let id = str_de(f, "id");
                if !cible_vise(&r.cible, cat_id, id) {
                    continue;
                }
                let nom = f.get("nom").and_then(Value::as_str).unwrap_or(id);
                if r.genre == "quota_pct" {
                    for w in tableau(f, "fenetres") {
                        let Some(u) = w.get("utilise_pct").and_then(Value::as_f64) else { continue };
                        if u >= r.seuil {
                            let lib = str_de(w, "libelle");
                            let reset = w.get("remise").and_then(Value::as_str).unwrap_or(mois);
                            a.push(json!({ "cle": format!("r{}:{}:{}:{}", r.id, id, slug(lib), reset), "id": id, "nom": nom,
                                "utilise": (u * 10.0).round() / 10.0, "limite": r.seuil, "depassement": ((u - r.seuil) * 10.0).round() / 10.0,
                                "libelle": lib, "regle": r.id, "genre": "quota_pct",
                                "message": format!("{nom} : {lib} à {u:.0} % (seuil {:.0} %)", r.seuil) }));
                        }
                    }
                } else if r.genre == "depense_eur" {
                    if f.get("passerelle").is_some_and(|p| !p.is_null()) {
                        continue; // trafic déjà compté chez les fournisseurs
                    }
                    let Some(p) = f.get("conso").and_then(|c| c.get(&r.periode)) else { continue };
                    let Some(eur) = p.get("eur").and_then(Value::as_f64) else { continue };
                    if eur >= r.seuil {
                        let debut = p.get("debut").and_then(Value::as_str).or_else(|| periodes.and_then(|x| x.get(&r.periode)).and_then(|x| x.get("debut")).and_then(Value::as_str)).unwrap_or("");
                        a.push(json!({ "cle": format!("r{}:{}:{}:{}", r.id, id, r.periode, debut), "id": id, "nom": nom,
                            "utilise": (eur * 100.0).round() / 100.0, "limite": r.seuil, "depassement": ((eur - r.seuil) * 100.0).round() / 100.0,
                            "libelle": r.periode, "regle": r.id, "genre": "depense_eur",
                            "message": format!("{nom} : {eur:.2} € sur la période « {} » (seuil {:.2} €)", r.periode, r.seuil) }));
                    }
                }
            }
        }
    }
    a
}

// ─── catalogue et consigne de clé ────────────────────────────────────────────────────────────

/// Clés d'API par compte : jamais saisies dans la page, posées par `set-secret`. (hôte/stack, variables)
fn cles_du_compte(id: &str) -> Option<(&'static str, &'static [&'static str])> {
    Some(match id {
        "claude" => ("collector-host/grignote", &["ANTHROPIC_ADMIN_KEY"]),
        "claudeplatform" => ("collector-host/grignote", &["CLAUDEPLATFORM_COOKIE"]),
        "openrouter" => ("collector-host/grignote", &["OPENROUTER_API_KEY"]),
        "moonshot" => ("collector-host/grignote", &["MOONSHOT_API_KEY"]),
        "deepseek" => ("collector-host/grignote", &["DEEPSEEK_API_KEY"]),
        "mistral" => ("collector-host/grignote", &["MISTRAL_API_KEY", "MISTRAL_COOKIE"]),
        "xai" => ("collector-host/grignote", &["XAI_MANAGEMENT_API_KEY", "XAI_TEAM_ID"]),
        "elevenlabs" => ("collector-host/grignote", &["ELEVENLABS_API_KEY"]),
        "huggingface" => ("collector-host/grignote", &["HUGGING_FACE_HUB_TOKEN"]),
        "hetzner" => ("web-host/the collector", &["HCLOUD_TOKEN"]),
        "ovh" => ("web-host/the collector", &["OVH_AK", "OVH_AS", "OVH_CK"]),
        "infomaniak" => ("web-host/the collector", &["INFOMANIAK_TOKEN"]),
        _ => return None,
    })
}

/// Consigne affichée à la place d'un champ de saisie : la commande, sans valeur.
pub fn consigne_cle(id: &str, personnalise: bool) -> Value {
    match cles_du_compte(id) {
        Some((pile, vars)) => json!({ "requise": true, "commandes": vars.iter().map(|v| format!("printf '%s' \"$VALEUR\" | set-secret {pile} {v} --maintenant")).collect::<Vec<_>>() }),
        None if personnalise => json!({ "requise": true,
            "commandes": ["printf '%s' \"$VALEUR\" | set-secret collector-host/grignote <VARIABLE_CODEXBAR_DU_FOURNISSEUR> --maintenant"] }),
        None => json!({ "requise": false, "commandes": [] }),
    }
}

/// Liste complète des comptes pour la page Paramètres : ceux du relevé (même muets), ceux ajoutés
/// à la main, avec leur état (masqué, supprimé, séparation effective) et la consigne de clé.
pub fn catalogue(vue: &Value, p: &Parametres) -> Vec<Value> {
    let mut lignes: Vec<Value> = Vec::new();
    let mut vus: Vec<String> = Vec::new();
    for c in tableau(vue, "categories") {
        for f in tableau(c, "fournisseurs") {
            let id = str_de(f, "id").to_string();
            let r = p.compte(&id);
            let origine = str_de(c, "id");
            let effective = r.and_then(|x| x.categorie.clone()).filter(|k| p.categories.iter().any(|c| &c.id == k))
                .or_else(|| Some(origine.to_string()).filter(|k| p.categories.iter().any(|c| &c.id == k)));
            lignes.push(json!({ "id": id, "nom_releve": f.get("nom"), "nom": r.and_then(|x| x.nom.clone()), "icone": f.get("icone"),
                "categorie_origine": origine, "categorie": effective, "masque": r.is_some_and(|x| x.masque), "supprime": r.is_some_and(|x| x.supprime),
                "personnalise": false, "erreur": f.get("erreur"), "cle": consigne_cle(&id, false) }));
            vus.push(id);
        }
    }
    for c in p.comptes.iter().filter(|c| c.personnalise && !vus.contains(&c.id)) {
        let effective = c.categorie.clone().filter(|k| p.categories.iter().any(|x| &x.id == k));
        lignes.push(json!({ "id": c.id, "nom_releve": Value::Null, "nom": c.nom, "icone": Value::Null, "categorie_origine": Value::Null,
            "categorie": effective, "masque": c.masque, "supprime": c.supprime, "personnalise": true,
            "codexbar": c.codexbar, "famille": c.famille, "erreur": Value::Null, "cle": consigne_cle(&c.id, true) }));
    }
    lignes
}

/// Horodatage UTC ISO 8601 (sans crate de dates : algorithme de jour civil de Howard Hinnant).
pub fn horodatage_maintenant() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (j, reste) = ((s / 86400) as i64, s % 86400);
    let z = j + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", reste / 3600, reste % 3600 / 60, reste % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vue() -> Value {
        json!({ "maj": "2026-12-04T10:00:00Z",
            "periodes": { "mois": { "debut": "2026-12-01", "fin": "2026-12-04" } },
            "alertes": [ { "cle": "ovh:2026-12:60.00", "id": "ovh", "nom": "OVHcloud" } ],
            "categories": [
                { "id": "cloud", "fournisseurs": [
                    { "id": "hetzner", "nom": "Hetzner", "conso": { "mois": { "eur": 16.1 } }, "fenetres": [] },
                    { "id": "ovh", "nom": "OVHcloud", "conso": { "mois": { "eur": 70.0 } }, "fenetres": [] } ] },
                { "id": "frontier", "fournisseurs": [
                    { "id": "claude", "nom": "Claude", "conso": {}, "fenetres": [
                        { "libelle": "5 h", "utilise_pct": 93.0, "remise": "2026-12-04T15:00:00Z" },
                        { "libelle": "Semaine", "utilise_pct": 20.0, "remise": null } ] } ] } ] })
    }

    fn ids(v: &Value, cat: usize) -> Vec<String> {
        v["categories"][cat]["fournisseurs"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn defaut_ne_change_pas_la_vue() {
        let v = vue();
        let e = appliquer(&v, &Parametres::default());
        assert_eq!(ids(&e, 0), vec!["hetzner", "ovh"]);
        assert_eq!(ids(&e, 1), vec!["claude"]);
        assert_eq!(e["categories"].as_array().unwrap().len(), 4);
        assert_eq!(e["alertes"].as_array().unwrap().len(), 1);
        assert_eq!(e["masques"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn masque_supprime_renomme_deplace() {
        let mut p = Parametres::default();
        p.comptes.push(Compte { id: "hetzner".into(), masque: true, ..Default::default() });
        p.comptes.push(Compte { id: "ovh".into(), nom: Some("OVH AI".into()), categorie: Some("tokens".into()), ..Default::default() });
        p.comptes.push(Compte { id: "claude".into(), supprime: true, ..Default::default() });
        let e = appliquer(&vue(), &p);
        assert!(ids(&e, 0).is_empty());
        assert_eq!(ids(&e, 2), vec!["ovh"]);
        assert_eq!(e["categories"][2]["fournisseurs"][0]["nom"], "OVH AI");
        assert!(ids(&e, 1).is_empty());
        assert_eq!(e["masques"], json!(["hetzner"]));
    }

    #[test]
    fn alerte_du_compte_masque_se_tait() {
        let mut p = Parametres::default();
        p.comptes.push(Compte { id: "ovh".into(), masque: true, ..Default::default() });
        assert_eq!(appliquer(&vue(), &p)["alertes"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn compte_sans_separation_va_dans_autres() {
        let mut p = Parametres::default();
        p.categories.retain(|c| c.id != "frontier");
        let e = appliquer(&vue(), &p);
        let derniere = e["categories"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(derniere["id"], "autres");
        assert_eq!(derniere["fournisseurs"][0]["id"], "claude");
    }

    #[test]
    fn compte_ajoute_visible_avant_le_releve() {
        let mut p = Parametres::default();
        p.comptes.push(Compte { id: "perso".into(), nom: Some("Perso".into()), categorie: Some("tokens".into()), personnalise: true,
            codexbar: Some("zai".into()), ..Default::default() });
        let e = appliquer(&vue(), &p);
        assert_eq!(ids(&e, 2), vec!["perso"]);
        assert_eq!(e["categories"][2]["fournisseurs"][0]["en_attente"], true);
        assert_eq!(e["categories"][2]["fournisseurs"][0]["conso"]["mois"]["eur"], 0.0);
        assert_eq!(catalogue(&vue(), &p).last().unwrap()["id"], "perso");
    }

    #[test]
    fn regles_quota_et_depense() {
        let mut p = Parametres::default();
        p.regles.push(Regle { id: "q90".into(), cible: "tous".into(), genre: "quota_pct".into(), seuil: 90.0, periode: "mois".into(), active: true });
        p.regles.push(Regle { id: "d50".into(), cible: "categorie:cloud".into(), genre: "depense_eur".into(), seuil: 50.0, periode: "mois".into(), active: true });
        p.regles.push(Regle { id: "off".into(), cible: "tous".into(), genre: "quota_pct".into(), seuil: 1.0, periode: "mois".into(), active: false });
        let a = appliquer(&vue(), &p)["alertes"].as_array().unwrap().clone();
        assert_eq!(a.len(), 3); // alerte du relevé + quota Claude 5 h + dépense OVH
        let q = a.iter().find(|x| x["regle"] == "q90").unwrap();
        assert_eq!(q["id"], "claude");
        assert_eq!(q["cle"], "rq90:claude:5-h:2026-12-04T15:00:00Z");
        let d = a.iter().find(|x| x["regle"] == "d50").unwrap();
        assert_eq!(d["id"], "ovh");
        assert_eq!(d["cle"], "rd50:ovh:mois:2026-12-01");
        p.alertes_actives = false;
        assert_eq!(appliquer(&vue(), &p)["alertes"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn validation_refuse_le_mauvais() {
        let ok = depuis_json(&json!({ "conservation_jours": 90 })).unwrap();
        assert_eq!(ok.conservation_jours, 90);
        assert!(depuis_json(&json!({ "conservation_jours": 5 })).is_err());
        assert!(depuis_json(&json!({ "conservation_jours": 100000 })).is_err());
        assert!(depuis_json(&json!({ "categories": [] })).is_err());
        assert!(depuis_json(&json!({ "categories": [{ "id": "A b", "nom_fr": "x" }] })).is_err());
        assert!(depuis_json(&json!({ "categories": [{ "id": "a", "nom_fr": "x" }, { "id": "a", "nom_fr": "y" }] })).is_err());
        assert!(depuis_json(&json!({ "categories": [{ "id": "a" }] })).is_err());
        assert!(depuis_json(&json!({ "comptes": [{ "id": "x", "categorie": "inconnue" }] })).is_err());
        assert!(depuis_json(&json!({ "comptes": [{ "id": "x", "personnalise": true, "nom": "X" }] })).is_err());
        assert!(depuis_json(&json!({ "comptes": [{ "id": "x", "personnalise": true, "nom": "X", "codexbar": "../etc" }] })).is_err());
        assert!(depuis_json(&json!({ "alertes": { "regles": [{ "id": "r", "cible": "tous", "genre": "quota_pct", "seuil": 150 }] } })).is_err());
        assert!(depuis_json(&json!({ "alertes": { "regles": [{ "id": "r", "cible": "categorie:nope", "genre": "quota_pct", "seuil": 80 }] } })).is_err());
        assert!(depuis_json(&json!({ "alertes": { "regles": [{ "id": "r", "cible": "tous", "genre": "depense_eur", "seuil": 10, "periode": "an" }] } })).is_err());
        assert!(depuis_json(&json!({ "alertes": { "regles": [{ "id": "r", "cible": "tous", "genre": "x", "seuil": 10 }] } })).is_err());
        assert!(depuis_json(&json!([])).is_err());
        // Un secret glissé dans un champ inconnu est ignoré, jamais conservé.
        let p = depuis_json(&json!({ "comptes": [{ "id": "x", "cle_api": "sk-secret" }] })).unwrap();
        assert!(!p.to_json().to_string().contains("sk-secret"));
    }

    #[test]
    fn aller_retour_json_et_disque() {
        let mut p = Parametres::default();
        p.conservation_jours = 120;
        p.comptes.push(Compte { id: "perso".into(), nom: Some("Perso".into()), personnalise: true, famille: Some("groq".into()), masque: true, ..Default::default() });
        p.regles.push(Regle { id: "q".into(), cible: "compte:perso".into(), genre: "quota_pct".into(), seuil: 80.0, periode: "mois".into(), active: true });
        p.revision = 7;
        p.maj = "2026-12-04T10:00:00Z".into();
        let d = std::env::temp_dir().join(format!("grignote-params-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("parametres.json");
        assert_eq!(charger(&f).unwrap(), Parametres::default()); // absent = défaut
        sauver(&f, &p).unwrap();
        assert_eq!(charger(&f).unwrap(), p);
        p.revision = 8;
        sauver(&f, &p).unwrap();
        assert!(d.join("parametres.json.prev").exists());
        assert_eq!(charger(&d.join("parametres.json.prev")).unwrap().revision, 7);
        std::fs::write(&f, b"{ pas du json").unwrap();
        assert!(charger(&f).is_err());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn consigne_sans_valeur_et_horodatage() {
        let c = consigne_cle("openrouter", false);
        assert_eq!(c["requise"], true);
        assert!(c["commandes"][0].as_str().unwrap().contains("set-secret collector-host/grignote OPENROUTER_API_KEY"));
        assert_eq!(consigne_cle("gemini", false)["requise"], false);
        assert_eq!(consigne_cle("zai", true)["requise"], true);
        let h = horodatage_maintenant();
        assert_eq!(h.len(), 20);
        assert!(h.starts_with("20") && h.ends_with('Z'));
    }
}
