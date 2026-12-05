//! grignote-collector : collecteur générique minimal pour Grignote.
//!
//! Lit LiteLLM (`/spend/logs`) et OpenRouter (`/credits`, `/activity`), écrit le `vue.json` que
//! l'appli web sert (schéma : docs/vue-schema.md). Une exécution = une collecte (cron, timer
//! systemd) ; `--every <secondes>` reste en boucle (conteneur). Les clés d'API viennent de
//! variables d'environnement, jamais d'un fichier ni de la ligne de commande.

mod config;
mod date;
mod demo;
mod http;
mod litellm;
mod modele;
mod openrouter;
mod vue;

use config::Config;
use date::Jour;
use http::Http;
use modele::Fournisseur;
use serde_json::Value;
use std::time::Duration;

fn aide() -> String {
    format!(
        "grignote-collector {} : écrit le vue.json de Grignote depuis LiteLLM et OpenRouter.\n\n\
         Usage : grignote-collector [--config collector.toml] [--out vue.json] [--every SECONDES] [--demo]\n\n\
         \x20 --config FICHIER   fichier TOML (sinon GRIGNOTE_COLLECTOR_CONFIG, sinon l'environnement seul)\n\
         \x20 --out FICHIER      chemin de vue.json (sinon GRIGNOTE_VUE, sinon `sortie` du fichier, sinon ./vue.json)\n\
         \x20 --every N          reste en boucle, une collecte toutes les N secondes (sinon : une seule)\n\
         \x20 --demo             données entièrement fictives, aucun accès réseau\n\
         \x20 --version, --help\n\n\
         Environnement : LITELLM_BASE_URL, LITELLM_API_KEY, OPENROUTER_API_KEY, OPENROUTER_BASE_URL,\n\
         GRIGNOTE_VUE, GRIGNOTE_USD_PAR_EUR. Code de sortie : 0 tout va bien, 1 une source a échoué\n\
         (le vue.json est écrit quand même, la source en erreur le dit), 2 configuration invalide.",
        env!("CARGO_PKG_VERSION")
    )
}

#[derive(Debug, Default)]
struct Args {
    config: Option<String>,
    out: Option<String>,
    every: Option<u64>,
    demo: bool,
    aide: bool,
    version: bool,
}

fn lire_args(a: &[String]) -> Result<Args, String> {
    let mut r = Args::default();
    let mut it = a.iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--config" => r.config = Some(it.next().ok_or("--config attend un fichier")?.clone()),
            "--out" => r.out = Some(it.next().ok_or("--out attend un fichier")?.clone()),
            "--every" => {
                let n = it.next().ok_or("--every attend un nombre de secondes")?;
                r.every = Some(n.parse::<u64>().ok().filter(|n| *n >= 10).ok_or("--every : au moins 10 secondes")?);
            }
            "--demo" => r.demo = true,
            "--help" | "-h" => r.aide = true,
            "--version" => r.version = true,
            autre => return Err(format!("option inconnue : {autre}")),
        }
    }
    Ok(r)
}

/// Une collecte : les fournisseurs, puis `vue.json`. Rend `(vue, tout_va_bien)`.
fn produire(cfg: &Config, demo: bool, http: &dyn Http, t: Jour, maj: &str, env: &dyn Fn(&str) -> Option<String>) -> (Value, bool) {
    let fournisseurs: Vec<Fournisseur> = if demo {
        demo::fournisseurs(t)
    } else {
        let mut v = Vec::new();
        if let Some(s) = &cfg.litellm {
            match env(&s.cle_env) {
                Some(cle) => v.push(litellm::recuperer(http, &s.base_url, &cle, t)),
                None => v.push(Fournisseur::en_erreur("litellm", "LiteLLM", format!("variable d'environnement {} absente", s.cle_env))),
            }
        }
        if let Some(s) = &cfg.openrouter {
            match env(&s.cle_env) {
                Some(cle) => v.push(openrouter::recuperer(http, &s.base_url, &cle, t)),
                None => v.push(Fournisseur::en_erreur("openrouter", "OpenRouter", format!("variable d'environnement {} absente", s.cle_env))),
            }
        }
        v
    };
    let ok = fournisseurs.iter().all(|f| f.erreur.is_none());
    (vue::assembler(&fournisseurs, t, maj, cfg.usd_par_eur), ok)
}

/// Écriture atomique : le serveur web ne lit jamais un fichier à moitié écrit.
fn ecrire(chemin: &str, vue: &Value) -> Result<(), String> {
    let tmp = format!("{chemin}.tmp");
    let corps = serde_json::to_string_pretty(vue).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, corps).map_err(|e| format!("{tmp} : {e}"))?;
    std::fs::rename(&tmp, chemin).map_err(|e| format!("{chemin} : {e}"))
}

fn cycle(cfg: &Config, demo: bool, env: &dyn Fn(&str) -> Option<String>) -> i32 {
    let (t, maj) = date::maintenant();
    let (vue, ok) = produire(cfg, demo, &http::Curl, t, &maj, env);
    if let Err(e) = ecrire(&cfg.sortie, &vue) {
        eprintln!("grignote-collector : écriture impossible : {e}");
        return 1;
    }
    let cartes = vue["categories"][0]["fournisseurs"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    println!("grignote-collector : {} écrit, {} fournisseur(s)", cfg.sortie, cartes.len());
    for c in cartes {
        if let Some(e) = c["erreur"].as_str() {
            eprintln!("grignote-collector : {} : {e}", c["nom"].as_str().unwrap_or("?"));
        }
    }
    i32::from(!ok)
}

fn run(args: &[String]) -> i32 {
    let a = match lire_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("grignote-collector : {e}\n\n{}", aide());
            return 2;
        }
    };
    if a.aide {
        println!("{}", aide());
        return 0;
    }
    if a.version {
        println!("grignote-collector {}", env!("CARGO_PKG_VERSION"));
        return 0;
    }
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let chemin = a.config.clone().or_else(|| env("GRIGNOTE_COLLECTOR_CONFIG"));
    let texte = match chemin {
        Some(p) => match std::fs::read_to_string(&p) {
            Ok(t) => Some(t),
            Err(e) => {
                eprintln!("grignote-collector : {p} illisible : {e}");
                return 2;
            }
        },
        None => None,
    };
    let mut cfg = match config::charger(texte.as_deref(), &env) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("grignote-collector : configuration invalide : {e}");
            return 2;
        }
    };
    if let Some(o) = &a.out {
        cfg.sortie = o.clone();
    }
    if !a.demo && cfg.litellm.is_none() && cfg.openrouter.is_none() {
        eprintln!("grignote-collector : aucune source configurée (section [litellm] ou [openrouter], ou variables d'environnement) ; --demo pour des données fictives");
        return 2;
    }
    loop {
        let rc = cycle(&cfg, a.demo, &env);
        match a.every {
            Some(s) => std::thread::sleep(Duration::from_secs(s)),
            None => return rc,
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(run(&args));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Source;
    use crate::http::faux::Faux;
    use serde_json::json;
    use std::collections::BTreeSet;

    type Chemin = (&'static str, fn(&Value) -> Value);

    const T: Jour = Jour(20_792); // 2026-12-05
    const CLE: &str = "cle-de-test-ne-doit-jamais-sortir";

    fn cfg_deux_sources() -> Config {
        Config {
            sortie: "x".to_string(),
            usd_par_eur: 1.08,
            litellm: Some(Source { base_url: "http://litellm.example.org:4000".to_string(), cle_env: "LITELLM_API_KEY".to_string() }),
            openrouter: Some(Source { base_url: "https://openrouter.example.org/api/v1".to_string(), cle_env: "OPENROUTER_API_KEY".to_string() }),
        }
    }

    fn env_avec_cles(k: &str) -> Option<String> {
        if k == "LITELLM_API_KEY" || k == "OPENROUTER_API_KEY" {
            Some(CLE.to_string())
        } else {
            None
        }
    }

    fn faux() -> Faux {
        Faux::nouveau((200, "[]"))
            .avec("start_date=2026-12-04&", 200, include_str!("../fixtures/litellm_spend_logs_2026-12-04.json"))
            .avec("/credits", 200, include_str!("../fixtures/openrouter_credits.json"))
            .avec("/activity", 200, include_str!("../fixtures/openrouter_activity.json"))
    }

    #[test]
    fn collecte_complete_sur_reponses_enregistrees() {
        let http = faux();
        let (v, ok) = produire(&cfg_deux_sources(), false, &http, T, "2026-12-05T10:00:00Z", &env_avec_cles);
        assert!(ok);
        let cartes = v["categories"][0]["fournisseurs"].as_array().unwrap();
        assert_eq!(cartes.len(), 2);
        assert_eq!(cartes[0]["id"], "litellm");
        assert_eq!(cartes[1]["id"], "openrouter");
        assert_eq!(cartes[1]["etat"]["restant"], 18.4);
        // LiteLLM : 0,0123 + 0,0198 + 0,0004 + 0,0001 = 0,0326 $ le 4 décembre ; hier = « recent ».
        assert_eq!(cartes[0]["conso"]["recent"]["requetes"], 4);
        assert_eq!(cartes[0]["conso"]["recent"]["echecs"], 1);
        // OpenRouter : 0,6 + 0,3 $ le 4 décembre.
        assert_eq!(cartes[1]["conso"]["recent"]["eur"], 0.83);
    }

    #[test]
    fn la_cle_ne_figure_ni_dans_la_vue_ni_dans_les_urls() {
        let http = faux();
        let (v, _) = produire(&cfg_deux_sources(), false, &http, T, "x", &env_avec_cles);
        assert!(!serde_json::to_string(&v).unwrap().contains(CLE));
        assert!(http.appels.borrow().iter().all(|(url, _)| !url.contains(CLE)));
        assert!(http.appels.borrow().iter().all(|(_, h)| h.len() == 1 && h[0].starts_with("Authorization: Bearer ")));
    }

    #[test]
    fn une_cle_absente_est_dite_et_l_autre_source_continue() {
        let http = faux();
        let env = |k: &str| if k == "OPENROUTER_API_KEY" { Some(CLE.to_string()) } else { None };
        let (v, ok) = produire(&cfg_deux_sources(), false, &http, T, "x", &env);
        assert!(!ok);
        let cartes = v["categories"][0]["fournisseurs"].as_array().unwrap();
        assert_eq!(cartes[0]["erreur"], "variable d'environnement LITELLM_API_KEY absente");
        assert!(cartes[1]["erreur"].is_null());
        assert!(http.appels.borrow().iter().all(|(u, _)| !u.contains("spend/logs")), "pas d'appel sans clé");
    }

    #[test]
    fn le_mode_demo_n_appelle_pas_le_reseau() {
        let http = Faux::nouveau((500, "boom"));
        let cfg = Config { sortie: "x".to_string(), usd_par_eur: 1.08, litellm: None, openrouter: None };
        let (v, ok) = produire(&cfg, true, &http, T, "x", &|_| None);
        assert!(ok);
        assert!(http.appels.borrow().is_empty());
        assert_eq!(v["categories"][0]["fournisseurs"].as_array().unwrap().len(), 2);
    }

    fn cles(v: &Value) -> BTreeSet<String> {
        v.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
    }

    /// Garde de contrat : les champs que le web attend d'une carte OpenRouter (exemple du dépôt)
    /// existent tous dans ce que le collecteur écrit.
    #[test]
    fn la_sortie_couvre_les_champs_de_l_exemple_du_web() {
        let exemple: Value = serde_json::from_str(include_str!("../../web/examples/vue.json")).unwrap();
        let carte_ex = exemple["categories"].as_array().unwrap().iter().flat_map(|c| c["fournisseurs"].as_array().unwrap().iter()).find(|f| f["id"] == "openrouter").unwrap().clone();
        let (v, _) = produire(&cfg_deux_sources(), true, &faux(), T, "x", &env_avec_cles);
        let carte = v["categories"][0]["fournisseurs"][1].clone();
        let chemins: [Chemin; 9] = [
            ("racine", |c: &Value| c.clone()),
            ("conso", |c: &Value| c["conso"].clone()),
            ("conso.30j", |c: &Value| c["conso"]["30j"].clone()),
            ("historique[0]", |c: &Value| c["historique"][0].clone()),
            ("historique[0].modeles[0]", |c: &Value| c["historique"][0]["modeles"][0].clone()),
            ("serie[0]", |c: &Value| c["serie"][0].clone()),
            ("modeles[0]", |c: &Value| c["modeles"][0].clone()),
            ("jetons_30j", |c: &Value| c["jetons_30j"].clone()),
            ("etat", |c: &Value| c["etat"].clone()),
        ];
        for (nom, f) in chemins.iter() {
            let (attendu, obtenu) = (cles(&f(&carte_ex)), cles(&f(&carte)));
            assert!(attendu.is_subset(&obtenu), "{nom} : champs manquants {:?}", attendu.difference(&obtenu).collect::<Vec<_>>());
        }
        assert!(cles(&carte["solde"]).is_superset(&cles(&carte_ex["solde"])));
        let (attendu, obtenu) = (cles(&exemple), cles(&v));
        assert!(attendu.is_subset(&obtenu), "racine : {:?}", attendu.difference(&obtenu).collect::<Vec<_>>());
        for p in ["aujourdhui", "recent", "7j", "30j", "mois"] {
            assert!(cles(&exemple["periodes"][p]).is_subset(&cles(&v["periodes"][p])), "periodes.{p}");
        }
    }

    #[test]
    fn arguments() {
        let a = lire_args(&["--config".into(), "c.toml".into(), "--every".into(), "60".into(), "--demo".into()]).unwrap();
        assert_eq!((a.config.as_deref(), a.every, a.demo), (Some("c.toml"), Some(60), true));
        assert!(lire_args(&["--every".into(), "1".into()]).unwrap_err().contains("10 secondes"));
        assert!(lire_args(&["--config".into()]).is_err());
        assert!(lire_args(&["--key".into(), "x".into()]).unwrap_err().contains("inconnue"));
    }

    #[test]
    fn ecriture_atomique() {
        let dir = std::env::temp_dir().join(format!("grignote-collector-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let chemin = dir.join("vue.json");
        ecrire(chemin.to_str().unwrap(), &json!({"a": 1})).unwrap();
        assert_eq!(std::fs::read_to_string(&chemin).unwrap().replace([' ', '\n'], ""), "{\"a\":1}");
        assert!(!dir.join("vue.json.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
