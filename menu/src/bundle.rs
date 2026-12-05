//! `grignote-menu bundle <dossier> [--barre <grignote-barre>] [--install]` : assemble
//! `Grignote Menu.app` (exécutable principal = ce binaire, `grignote-barre` en Helpers), signature
//! ad hoc. `--install` : copie dans ~/Applications et pose l'agent de connexion (LaunchAgent).
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const APP: &str = "Grignote Menu.app";
/// Identifiant du bundle quand `GRIGNOTE_BUNDLE_ID` n'est pas fixée à la compilation.
pub const ID_PUBLIC: &str = "io.github.fguarien.grignote-menu";
/// Identifiant du bundle : variable de compilation `GRIGNOTE_BUNDLE_ID`, sinon `ID_PUBLIC`. Il fixe le domaine
/// des préférences, le label du LaunchAgent et l'exigence désignée : le changer fait repartir l'app de zéro.
pub const ID: &str = identifiant(option_env!("GRIGNOTE_BUNDLE_ID"));
pub const fn identifiant(var: Option<&'static str>) -> &'static str {
    match var {
        Some(v) if !v.is_empty() => v,
        _ => ID_PUBLIC,
    }
}

pub fn info_plist(version: &str) -> String {
    info_plist_pour(ID, version)
}
pub fn info_plist_pour(id: &str, version: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>CFBundleName</key><string>Grignote Menu</string>\n  <key>CFBundleIdentifier</key><string>{id}</string>\n  <key>CFBundleExecutable</key><string>grignote-menu</string>\n  <key>CFBundlePackageType</key><string>APPL</string>\n  <key>CFBundleShortVersionString</key><string>{version}</string>\n  <key>CFBundleVersion</key><string>{version}</string>\n  <key>LSMinimumSystemVersion</key><string>12.0</string>\n  <key>LSUIElement</key><true/>\n  <key>NSHighResolutionCapable</key><true/>\n</dict>\n</plist>\n")
}

/// Agent de connexion : lance l'app à l'ouverture de session et la relance si elle tombe (pas
/// après « Quitter », qui sort en 0).
#[cfg(test)]
pub fn launch_agent(exe: &str) -> String {
    launch_agent_demarrage(exe, true)
}

/// Même agent, avec « Lancer à l'ouverture de session » (Réglages › Général) : désactivé, il ne
/// porte ni `RunAtLoad` ni `KeepAlive` (un `KeepAlive` démarrerait le job au chargement, même sans
/// `RunAtLoad`) ; le fichier reste en place, et la bascule le réécrit.
pub fn launch_agent_demarrage(exe: &str, actif: bool) -> String {
    let (run, keep) = if actif { ("<key>RunAtLoad</key><true/>", "<key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>") } else { ("<key>RunAtLoad</key><false/>", "") };
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key><string>{ID}</string>\n  <key>ProgramArguments</key><array><string>{exe}</string></array>\n  {run}\n  {keep}\n  <key>ProcessType</key><string>Interactive</string>\n</dict>\n</plist>\n")
}

/// L'agent lance-t-il l'app à l'ouverture de session ? (lecture du plist, sans launchctl)
pub fn demarrage_depuis_plist(plist: &str) -> bool {
    let compact: String = plist.split_whitespace().collect();
    compact.contains("<key>RunAtLoad</key><true/>")
}
/// Chemin de l'agent de connexion de l'utilisateur.
pub fn chemin_agent() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("GRIGNOTE_AGENT_PLIST") {
        return Some(PathBuf::from(p)); // essais : ne touche pas l'agent réel
    }
    std::env::var("HOME").ok().map(|h| Path::new(&h).join(format!("Library/LaunchAgents/{ID}.plist")))
}
/// Pose « Lancer à l'ouverture de session » : réécrit le plist de l'agent (sans bootout, qui tuerait
/// l'app qui l'appelle). Rend l'état relu dans le fichier.
pub fn poser_demarrage(actif: bool) -> Result<bool, String> {
    let agent = chemin_agent().ok_or("HOME absent")?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    ecrire_agent(&agent, &exe.to_string_lossy(), actif)
}
pub fn demarrage_actif() -> bool {
    chemin_agent().map(|p| lire_agent(&p)).unwrap_or(false)
}
pub fn ecrire_agent(agent: &Path, exe: &str, actif: bool) -> Result<bool, String> {
    fs::write(agent, launch_agent_demarrage(exe, actif)).map_err(|e| format!("{} : {e}", agent.display()))?;
    Ok(lire_agent(agent))
}
pub fn lire_agent(agent: &Path) -> bool {
    fs::read_to_string(agent).map(|s| demarrage_depuis_plist(&s)).unwrap_or(false)
}

fn copie_exec(src: &Path, dst: &Path) -> Result<(), String> {
    fs::copy(src, dst).map_err(|e| format!("copie {} : {e}", src.display()))?;
    fs::set_permissions(dst, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

fn lance(cmd: &mut Command) -> Result<(), String> {
    let o = cmd.output().map_err(|e| format!("{cmd:?} : {e}"))?;
    if o.status.success() { Ok(()) } else { Err(format!("{cmd:?} : {}", String::from_utf8_lossy(&o.stderr).trim())) }
}

/// Identité de signature stable : certificat auto-signé « Grignote Local Signing » dans un trousseau
/// dédié (sans lien avec le trousseau de connexion, donc utilisable en SSH). Le mot de passe du trousseau
/// ne protège qu'une clé locale sans valeur : il n'est pas un secret du parc.
const NOM_IDENTITE: &str = "Grignote Local Signing";
const MDP_TROUSSEAU: &str = "grignote";

fn trousseau(home: &str) -> PathBuf {
    Path::new(home).join(".grignote-signing/grignote-signing.keychain-db")
}

/// Arguments de `codesign` : identité stable si le trousseau existe, sinon adhoc (le cdhash change à
/// chaque build, ce qui invalide les règles des pare-feux applicatifs).
pub fn args_signature(trousseau: Option<&Path>) -> Vec<String> {
    match trousseau {
        Some(k) => vec!["--force".into(), "--keychain".into(), k.display().to_string(), "-s".into(), NOM_IDENTITE.into()],
        None => vec!["--force".into(), "-s".into(), "-".into()],
    }
}

/// Crée (une seule fois) le certificat et son trousseau ; rend le trousseau déverrouillé, ou `None`.
fn identite_stable(home: &str) -> Option<PathBuf> {
    let k = trousseau(home);
    let dir = k.parent()?.to_path_buf();
    let sec = |a: &[&str]| Command::new("security").args(a).output().map(|o| o.status.success()).unwrap_or(false);
    let kc = k.display().to_string();
    if !k.exists() {
        fs::create_dir_all(&dir).ok()?;
        let cnf = dir.join("ext.cnf");
        fs::write(&cnf, "[req]\ndistinguished_name=dn\nx509_extensions=v3\nprompt=no\n[dn]\nCN=Grignote Local Signing\n[v3]\nbasicConstraints=critical,CA:false\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=critical,codeSigning\n").ok()?;
        let (kp, cp, p12) = (dir.join("k.pem"), dir.join("c.pem"), dir.join("c.p12"));
        let ok = Command::new("/usr/bin/openssl").args(["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout"]).arg(&kp).arg("-out").arg(&cp).args(["-days", "3650", "-config"]).arg(&cnf).output().map(|o| o.status.success()).unwrap_or(false)
            && Command::new("/usr/bin/openssl").args(["pkcs12", "-export", "-inkey"]).arg(&kp).arg("-in").arg(&cp).arg("-out").arg(&p12).args(["-passout", &format!("pass:{MDP_TROUSSEAU}")]).output().map(|o| o.status.success()).unwrap_or(false)
            && sec(&["create-keychain", "-p", MDP_TROUSSEAU, &kc])
            && sec(&["set-keychain-settings", &kc])
            && sec(&["unlock-keychain", "-p", MDP_TROUSSEAU, &kc])
            && sec(&["import", &p12.display().to_string(), "-k", &kc, "-P", MDP_TROUSSEAU, "-T", "/usr/bin/codesign"]);
        let _ = sec(&["set-key-partition-list", "-S", "apple-tool:,apple:", "-s", "-k", MDP_TROUSSEAU, &kc]);
        for f in [kp, cp, p12, cnf] {
            let _ = fs::remove_file(f);
        }
        if !ok {
            let _ = fs::remove_file(&k);
            return None;
        }
    }
    if !sec(&["unlock-keychain", "-p", MDP_TROUSSEAU, &kc]) {
        return None;
    }
    // codesign ne trouve l'identité que si le trousseau est dans la liste de recherche de l'utilisateur.
    let liste = Command::new("security").args(["list-keychains", "-d", "user"]).output().ok()?;
    let texte = String::from_utf8_lossy(&liste.stdout).to_string();
    let mut chemins: Vec<String> = texte.lines().map(|l| l.trim().trim_matches('"').to_string()).filter(|l| !l.is_empty()).collect();
    if !chemins.contains(&kc) {
        chemins.insert(0, kc.clone());
        let mut a = vec!["list-keychains".to_string(), "-d".into(), "user".into(), "-s".into()];
        a.extend(chemins);
        let a: Vec<&str> = a.iter().map(String::as_str).collect();
        if !sec(&a) {
            return None;
        }
    }
    Some(k)
}

pub fn bundle(args: &[String]) -> Result<(), String> {
    let mut dossier: Option<PathBuf> = None;
    let mut barre: Option<PathBuf> = None;
    let mut installer = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--install" => installer = true,
            "--barre" => barre = it.next().map(PathBuf::from),
            d if dossier.is_none() && !d.starts_with('-') => dossier = Some(PathBuf::from(d)),
            x => return Err(format!("argument inconnu : {x}")),
        }
    }
    let dossier = dossier.ok_or("usage : grignote-menu bundle <dossier> [--barre <chemin>] [--install]")?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let barre = barre.unwrap_or_else(|| exe.with_file_name("grignote-barre"));
    if !barre.is_file() {
        return Err(format!("grignote-barre introuvable : {}", barre.display()));
    }
    let app = dossier.join(APP);
    let _ = fs::remove_dir_all(&app);
    for d in ["Contents/MacOS", "Contents/Helpers"] {
        fs::create_dir_all(app.join(d)).map_err(|e| e.to_string())?;
    }
    fs::write(app.join("Contents/Info.plist"), info_plist(env!("CARGO_PKG_VERSION"))).map_err(|e| e.to_string())?;
    copie_exec(&exe, &app.join("Contents/MacOS/grignote-menu"))?;
    copie_exec(&barre, &app.join("Contents/Helpers/grignote-barre"))?;
    let stable = std::env::var("HOME").ok().and_then(|h| identite_stable(&h));
    if stable.is_none() {
        eprintln!("avertissement : identité « {NOM_IDENTITE} » indisponible, signature adhoc (le cdhash change à chaque build)");
    }
    let sig = args_signature(stable.as_deref());
    lance(Command::new("codesign").args(&sig).arg(app.join("Contents/Helpers/grignote-barre")))?;
    lance(Command::new("codesign").args(&sig).arg(&app))?;
    if let Ok(o) = Command::new("codesign").args(["-d", "-r-"]).arg(&app).output() {
        println!("exigence désignée : {}", String::from_utf8_lossy(&o.stderr).lines().find(|l| l.trim_start_matches(|c: char| c == '#' || c.is_whitespace()).starts_with("designated")).unwrap_or("?"));
    }
    println!("assemblé : {}", app.display());
    if !installer {
        return Ok(());
    }
    let home = std::env::var("HOME").map_err(|_| "HOME absent")?;
    let cible = Path::new(&home).join("Applications").join(APP);
    let agent = Path::new(&home).join(format!("Library/LaunchAgents/{ID}.plist"));
    let uid = String::from_utf8_lossy(&Command::new("id").arg("-u").output().map_err(|e| e.to_string())?.stdout).trim().to_string();
    let domaine = format!("gui/{uid}");
    let _ = Command::new("launchctl").args(["bootout", &format!("{domaine}/{ID}")]).output();
    let _ = fs::remove_dir_all(&cible);
    fs::create_dir_all(cible.parent().unwrap()).map_err(|e| e.to_string())?;
    lance(Command::new("ditto").arg(&app).arg(&cible))?;
    // Le choix « Lancer à l'ouverture de session » de l'utilisateur survit à la réinstallation.
    let garde_desactive = fs::read_to_string(&agent).map(|s| !demarrage_depuis_plist(&s)).unwrap_or(false);
    fs::write(&agent, launch_agent_demarrage(&cible.join("Contents/MacOS/grignote-menu").to_string_lossy(), !garde_desactive)).map_err(|e| e.to_string())?;
    lance(Command::new("launchctl").args(["bootstrap", &domaine]).arg(&agent))?;
    println!("installé : {} (agent {})", cible.display(), agent.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plists() {
        let v = env!("CARGO_PKG_VERSION");
        let i = info_plist(v);
        assert!(i.contains(&format!("<key>CFBundleShortVersionString</key><string>{v}</string>")));
        assert!(i.contains(&format!("<key>CFBundleVersion</key><string>{v}</string>")));
        assert!(i.contains("<key>LSUIElement</key><true/>"));
        assert!(i.contains(&format!("<string>{ID}</string>")), "l'Info.plist porte l'identifiant compilé");
        assert!(i.contains("<key>CFBundleExecutable</key><string>grignote-menu</string>"));
        let a = launch_agent("/Users/x/Applications/Grignote Menu.app/Contents/MacOS/grignote-menu");
        assert!(a.contains("<string>/Users/x/Applications/Grignote Menu.app/Contents/MacOS/grignote-menu</string>"));
        assert!(a.contains("<key>SuccessfulExit</key><false/>"));
    }

    #[test]
    fn demarrage_a_la_connexion() {
        let exe = "/Users/x/Applications/Grignote Menu.app/Contents/MacOS/grignote-menu";
        let on = launch_agent_demarrage(exe, true);
        let off = launch_agent_demarrage(exe, false);
        assert!(demarrage_depuis_plist(&on) && !demarrage_depuis_plist(&off));
        assert!(off.contains("<key>RunAtLoad</key><false/>") && !off.contains("KeepAlive"), "{off}");
        assert_eq!(launch_agent(exe), on);
        assert!(!demarrage_depuis_plist("<plist></plist>"));
        // Aller-retour par le disque (HOME isolé).
        let dossier = std::env::temp_dir().join(format!("gm-agent-{}", std::process::id()));
        fs::create_dir_all(&dossier).unwrap();
        let agent = dossier.join("agent.plist");
        assert!(!lire_agent(&agent), "aucun fichier : désactivé");
        assert_eq!(ecrire_agent(&agent, exe, true), Ok(true));
        assert!(lire_agent(&agent));
        assert_eq!(ecrire_agent(&agent, exe, false), Ok(false));
        assert!(!lire_agent(&agent));
        let _ = fs::remove_dir_all(&dossier);
    }
}

#[cfg(test)]
mod tests_version {
    use super::*;

    #[test]
    fn identifiant_du_bundle_variable_de_compilation_ou_defaut_neutre() {
        assert_eq!(identifiant(None), "io.github.fguarien.grignote-menu", "défaut public neutre");
        assert_eq!(identifiant(Some("")), ID_PUBLIC, "variable vide = défaut");
        assert_eq!(identifiant(Some("org.exemple.local")), "org.exemple.local", "variable fixée = utilisée");
        assert_eq!(ID, identifiant(option_env!("GRIGNOTE_BUNDLE_ID")), "ID = la variable vue à la compilation");
        // Les deux fabrications donnent un Info.plist qui porte leur identifiant, et lui seul.
        for (id, autre) in [(ID_PUBLIC, "org.exemple.local"), ("org.exemple.local", ID_PUBLIC)] {
            let p = info_plist_pour(id, "1.0.0");
            assert!(p.contains(&format!("<key>CFBundleIdentifier</key><string>{id}</string>")) && !p.contains(autre));
        }
        assert_eq!(info_plist("1.0.0"), info_plist_pour(ID, "1.0.0"));
    }

    #[test]
    fn version_du_bundle_egale_cargo_toml_et_le_changelog_la_documente() {
        let cargo = include_str!("../Cargo.toml");
        let v = cargo.lines().find_map(|l| l.strip_prefix("version = ")).map(|s| s.trim().trim_matches('"').to_string()).expect("version dans Cargo.toml");
        assert_eq!(v, env!("CARGO_PKG_VERSION"));
        // Le bundle écrit exactement cette version dans Info.plist (la fonction appelée par `bundle`).
        let plist = info_plist(env!("CARGO_PKG_VERSION"));
        assert!(plist.contains(&format!("<key>CFBundleShortVersionString</key><string>{v}</string>")));
        assert!(plist.contains(&format!("<key>CFBundleVersion</key><string>{v}</string>")));
        let notes = include_str!("../CHANGELOG.md");
        assert!(notes.contains(&format!("## {v} (")), "CHANGELOG.md sans section pour {v}");
    }
}

#[cfg(test)]
mod tests_signature {
    use super::*;

    #[test]
    fn signature_stable_si_le_trousseau_existe_sinon_adhoc() {
        let k = Path::new("/h/.grignote-signing/x.keychain-db");
        let stable = args_signature(Some(k));
        assert!(stable.windows(2).any(|w| w[0] == "-s" && w[1] == NOM_IDENTITE));
        assert!(stable.contains(&"--keychain".to_string()) && stable.contains(&k.display().to_string()));
        let adhoc = args_signature(None);
        assert_eq!(adhoc, vec!["--force", "-s", "-"]);
        assert_eq!(trousseau("/h"), Path::new("/h/.grignote-signing/grignote-signing.keychain-db"));
    }
}
