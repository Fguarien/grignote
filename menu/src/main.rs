//! grignote-menu : Grignote dans la barre des menus du Mac, remplaçant de CodexBar,
//! dont il reprend le design (Peter Steinberger, MIT) avec les données de Grignote (`/api/barre`).
//!
//! - sans argument : l'app (macOS) — total du mois dans la barre, menu par période ;
//! - `apercu [période]` : le menu en texte, à partir de `grignote-barre` (ou d'un JSON sur stdin
//!   avec `-`), pour vérifier sans écran ;
//! - `capture <dossier> [--json <fichier>]` (macOS) : rend le menu hors écran en PNG, clair et sombre ;
//! - `relais` : un tour du relais Claude (trousseau → usage OAuth → POST Grignote), pour essai ;
//! - `bundle <dossier> [--barre <chemin>] [--install]` : assemble/installe `Grignote Menu.app`.
// Les modules purs (alertes, fenêtre, textes…) ne sont appelés que par l'app macOS : sous Linux (CI),
// ils sont compilés et testés, mais rien ne les appelle.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod alertes;
mod bundle;
mod carte;
mod conditions;
mod config;
mod effets;
mod erreurs;
mod fenetre;
mod gen;
mod graphes;
mod modele;
mod relais;
mod tableau;
mod statut;
mod reglages;
mod textes;
mod textes_extra;
#[cfg(target_os = "macos")]
mod dessin;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
mod objc;

use std::io::Read;

fn apercu(args: &[String]) -> Result<(), String> {
    let periode = args.iter().find(|a| *a != "-").map(String::as_str).unwrap_or("mois");
    let brut = if args.iter().any(|a| a == "-") {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).map_err(|e| e.to_string())?;
        s
    } else {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let barre = std::env::var("GRIGNOTE_BARRE").unwrap_or_else(|_| exe.with_file_name("grignote-barre").to_string_lossy().into_owned());
        let o = std::process::Command::new(&barre).output().map_err(|e| format!("{barre} : {e}"))?;
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    let v: serde_json::Value = serde_json::from_str(&brut).map_err(|e| format!("JSON illisible : {e}"))?;
    println!("{}", modele::texte(&modele::modele(&v, periode)));
    Ok(())
}

fn main() {
    #[cfg(target_os = "macos")]
    mac::charger_config();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("apercu") => apercu(&args[1..]),
        Some("bundle") => bundle::bundle(&args[1..]),
        Some("gen-textes") => gen::lancer(&args[1..]),
        Some("relais") => {
            println!("{:?}", relais::cycle());
            Ok(())
        }
        #[cfg(target_os = "macos")]
        Some("capture") => mac::capture(&args[1..]),
        Some(x) => Err(format!("commande inconnue : {x} (apercu, bundle, capture, ou rien pour l'app)")),
        None => {
            #[cfg(target_os = "macos")]
            {
                mac::run();
                Ok(())
            }
            #[cfg(not(target_os = "macos"))]
            {
                Err("l'app n'existe que sous macOS (apercu fonctionne partout)".to_string())
            }
        }
    };
    if let Err(e) = r {
        eprintln!("grignote-menu : {e}");
        std::process::exit(1);
    }
}
