//! `grignote-menu bundle <dossier> [--barre <grignote-barre>] [--install]` : assemble
//! `Grignote Menu.app` (exécutable principal = ce binaire, `grignote-barre` en Helpers), signature
//! ad hoc. `--install` : copie dans ~/Applications et pose l'agent de connexion (LaunchAgent).
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const APP: &str = "Grignote Menu.app";
/// Identifiant public, neutre : celui d'une installation sans `installation.toml`.
pub const ID_PUBLIC: &str = "io.github.fguarien.grignote-menu";

/// Fichier local, hors dépôt, qui fixe l'identifiant du bundle d'UNE installation :
/// `~/Library/Application Support/Grignote/installation.toml`, ligne `bundle_id = "…"`.
pub fn chemin_installation(home: &Path) -> PathBuf {
    home.join("Library/Application Support/Grignote/installation.toml")
}

/// Valeur de `bundle_id` dans le contenu du fichier (une ligne `bundle_id = "…"`, `#` = commentaire).
pub fn lire_bundle_id(contenu: &str) -> Option<String> {
    contenu.lines().find_map(|l| {
        let (k, v) = l.split("#").next()?.split_once('=')?;
        let v = v.trim().trim_matches('"').trim_matches('\'').trim();
        (k.trim() == "bundle_id" && !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')).then(|| v.to_string())
    })
}

/// Identifiants Grignote déjà installés : celui de l'app de `~/Applications` et les labels des
/// LaunchAgents `*.grignote-menu`.
pub fn ids_installes(home: &Path) -> Vec<String> {
    let mut v = vec![];
    if let Ok(x) = fs::read_to_string(home.join("Applications").join(APP).join("Contents/Info.plist")) {
        v.extend(id_depuis_info_plist(&x));
    }
    if let Ok(d) = fs::read_dir(home.join("Library/LaunchAgents")) {
        for e in d.flatten() {
            if let Some(n) = e.file_name().to_string_lossy().strip_suffix(".plist") {
                if n.ends_with(".grignote-menu") && !v.iter().any(|x| x == n) {
                    v.push(n.to_string());
                }
            }
        }
    }
    v
}

/// `CFBundleIdentifier` d'un Info.plist.
pub fn id_depuis_info_plist(xml: &str) -> Option<String> {
    let c: String = xml.split_whitespace().collect::<Vec<_>>().join("");
    let d = c.split("<key>CFBundleIdentifier</key><string>").nth(1)?;
    d.split("</string>").next().map(str::to_string).filter(|x| !x.is_empty())
}

/// Identifiant à écrire au bundling. Le fichier d'installation prime ; sans fichier, une app Grignote déjà
/// installée sous un autre identifiant fait REFUSER le bundling (sinon une seconde app, sans les préférences,
/// le LaunchAgent ni la règle de pare-feu de la première) ; sinon l'identifiant public.
pub fn choisir_id(fichier: Option<&str>, installes: &[String], chemin: &Path) -> Result<String, String> {
    if let Some(c) = fichier {
        return lire_bundle_id(c).ok_or_else(|| format!("{} existe mais n'a pas de ligne `bundle_id = \"…\"` valide", chemin.display()));
    }
    let autres: Vec<&String> = installes.iter().filter(|i| i.as_str() != ID_PUBLIC).collect();
    if autres.is_empty() {
        return Ok(ID_PUBLIC.to_string());
    }
    let id = autres[0];
    Err(format!(
        "une app Grignote est déjà installée sous l'identifiant « {id} » et {} n'existe pas : bundler avec l'identifiant public \
         ({ID_PUBLIC}) fabriquerait une seconde app (autres préférences, autre LaunchAgent, autre règle de pare-feu). \
         Pour garder l'installation actuelle : mkdir -p \"{}\" && printf 'bundle_id = \"{id}\"\\n' > \"{}\"",
        chemin.display(),
        chemin.parent().map(|p| p.display().to_string()).unwrap_or_default(),
        chemin.display()
    ))
}

/// Identifiant de l'app en cours d'exécution : celui de son Info.plist (écrit au bundling), sinon le public
/// (lancée hors bundle, essais).
pub fn id_courant() -> String {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent()?.parent().map(|c| c.join("Info.plist")))
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|x| id_depuis_info_plist(&x))
            .unwrap_or_else(|| ID_PUBLIC.to_string())
    })
    .clone()
}

pub fn info_plist(id: &str, version: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>CFBundleName</key><string>Grignote Menu</string>\n  <key>CFBundleIdentifier</key><string>{id}</string>\n  <key>CFBundleExecutable</key><string>grignote-menu</string>\n  <key>CFBundlePackageType</key><string>APPL</string>\n  <key>CFBundleShortVersionString</key><string>{version}</string>\n  <key>CFBundleVersion</key><string>{version}</string>\n  <key>LSMinimumSystemVersion</key><string>12.0</string>\n  <key>LSUIElement</key><true/>\n  <key>NSHighResolutionCapable</key><true/>\n</dict>\n</plist>\n")
}

/// Agent de connexion : lance l'app à l'ouverture de session et la relance si elle tombe (pas
/// après « Quitter », qui sort en 0).
#[cfg(test)]
pub fn launch_agent(exe: &str) -> String {
    launch_agent_demarrage(ID_PUBLIC, exe, true)
}

/// Même agent, avec « Lancer à l'ouverture de session » (Réglages › Général) : désactivé, il ne
/// porte ni `RunAtLoad` ni `KeepAlive` (un `KeepAlive` démarrerait le job au chargement, même sans
/// `RunAtLoad`) ; le fichier reste en place, et la bascule le réécrit.
pub fn launch_agent_demarrage(id: &str, exe: &str, actif: bool) -> String {
    let (run, keep) = if actif { ("<key>RunAtLoad</key><true/>", "<key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>") } else { ("<key>RunAtLoad</key><false/>", "") };
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key><string>{id}</string>\n  <key>ProgramArguments</key><array><string>{exe}</string></array>\n  {run}\n  {keep}\n  <key>ProcessType</key><string>Interactive</string>\n</dict>\n</plist>\n")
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
    std::env::var("HOME").ok().map(|h| Path::new(&h).join(format!("Library/LaunchAgents/{}.plist", id_courant())))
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
    fs::write(agent, launch_agent_demarrage(&id_courant(), exe, actif)).map_err(|e| format!("{} : {e}", agent.display()))?;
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
    let home_id = std::env::var("HOME").map(PathBuf::from).map_err(|_| "HOME absent")?;
    let chemin_inst = chemin_installation(&home_id);
    let id = choisir_id(fs::read_to_string(&chemin_inst).ok().as_deref(), &ids_installes(&home_id), &chemin_inst)?;
    println!("identifiant du bundle : {id}");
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
    fs::write(app.join("Contents/Info.plist"), info_plist(&id, env!("CARGO_PKG_VERSION"))).map_err(|e| e.to_string())?;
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
        let sortie = format!("{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        println!("exigence désignée : {}", sortie.lines().find(|l| l.trim_start_matches(|c: char| c == '#' || c.is_whitespace()).starts_with("designated")).unwrap_or("?").trim());
    }
    println!("assemblé : {}", app.display());
    if !installer {
        return Ok(());
    }
    let home = std::env::var("HOME").map_err(|_| "HOME absent")?;
    let cible = Path::new(&home).join("Applications").join(APP);
    let agent = Path::new(&home).join(format!("Library/LaunchAgents/{id}.plist"));
    let uid = String::from_utf8_lossy(&Command::new("id").arg("-u").output().map_err(|e| e.to_string())?.stdout).trim().to_string();
    let domaine = format!("gui/{uid}");
    let _ = Command::new("launchctl").args(["bootout", &format!("{domaine}/{id}")]).output();
    let _ = fs::remove_dir_all(&cible);
    fs::create_dir_all(cible.parent().unwrap()).map_err(|e| e.to_string())?;
    lance(Command::new("ditto").arg(&app).arg(&cible))?;
    // Le choix « Lancer à l'ouverture de session » de l'utilisateur survit à la réinstallation.
    let garde_desactive = fs::read_to_string(&agent).map(|s| !demarrage_depuis_plist(&s)).unwrap_or(false);
    fs::write(&agent, launch_agent_demarrage(&id, &cible.join("Contents/MacOS/grignote-menu").to_string_lossy(), !garde_desactive)).map_err(|e| e.to_string())?;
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
        let i = info_plist(ID_PUBLIC, v);
        assert!(i.contains(&format!("<key>CFBundleShortVersionString</key><string>{v}</string>")));
        assert!(i.contains(&format!("<key>CFBundleVersion</key><string>{v}</string>")));
        assert!(i.contains("<key>LSUIElement</key><true/>"));
        assert!(i.contains(&format!("<string>{ID_PUBLIC}</string>")), "l'Info.plist porte l'identifiant donné");
        assert!(i.contains("<key>CFBundleExecutable</key><string>grignote-menu</string>"));
        let a = launch_agent("/Users/x/Applications/Grignote Menu.app/Contents/MacOS/grignote-menu");
        assert!(a.contains("<string>/Users/x/Applications/Grignote Menu.app/Contents/MacOS/grignote-menu</string>"));
        assert!(a.contains("<key>SuccessfulExit</key><false/>"));
    }

    #[test]
    fn demarrage_a_la_connexion() {
        let exe = "/Users/x/Applications/Grignote Menu.app/Contents/MacOS/grignote-menu";
        let on = launch_agent_demarrage(ID_PUBLIC, exe, true);
        let off = launch_agent_demarrage(ID_PUBLIC, exe, false);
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
    fn identifiant_du_bundle_fichier_d_installation_defaut_public_ou_refus() {
        let chemin = Path::new("/h/Library/Application Support/Grignote/installation.toml");
        let installe = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Fichier présent : son identifiant, qu'une app soit installée ou non, même différent.
        assert_eq!(choisir_id(Some("# poste de Fred\nbundle_id = \"org.exemple.local\"\n"), &installe(&[]), chemin).unwrap(), "org.exemple.local");
        assert_eq!(choisir_id(Some("bundle_id = \"org.exemple.local\""), &installe(&["autre.grignote-menu"]), chemin).unwrap(), "org.exemple.local");
        // Fichier présent mais sans identifiant valide : erreur, jamais un repli silencieux.
        assert!(choisir_id(Some("bundle_id = \"a b\"\n"), &installe(&[]), chemin).is_err());
        assert!(choisir_id(Some(""), &installe(&[]), chemin).is_err());
        // Absent et rien d'installé (ou seulement l'identifiant public) : défaut public.
        assert_eq!(choisir_id(None, &installe(&[]), chemin).unwrap(), ID_PUBLIC);
        assert_eq!(choisir_id(None, &installe(&[ID_PUBLIC]), chemin).unwrap(), ID_PUBLIC);
        // Absent et un autre identifiant déjà installé : refus, qui dit comment créer le fichier.
        let e = choisir_id(None, &installe(&["eu.exemple.grignote-menu"]), chemin).unwrap_err();
        assert!(e.contains("eu.exemple.grignote-menu") && e.contains("installation.toml") && e.contains("bundle_id = \"eu.exemple.grignote-menu\""), "{e}");
        // Info.plist et agent portent l'identifiant choisi, et lui seul.
        for (id, autre) in [(ID_PUBLIC, "org.exemple.local"), ("org.exemple.local", ID_PUBLIC)] {
            let p = info_plist(id, "1.0.0");
            assert!(p.contains(&format!("<key>CFBundleIdentifier</key><string>{id}</string>")) && !p.contains(autre));
            assert_eq!(id_depuis_info_plist(&p).as_deref(), Some(id));
            let a = launch_agent_demarrage(id, "/x", true);
            assert!(a.contains(&format!("<key>Label</key><string>{id}</string>")) && !a.contains(autre));
        }
    }

    #[test]
    fn ids_installes_lit_l_app_et_les_agents_sur_le_disque() {
        let d = std::env::temp_dir().join(format!("grignote-ids-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        assert!(ids_installes(&d).is_empty(), "rien d'installé");
        fs::create_dir_all(d.join("Applications").join(APP).join("Contents")).unwrap();
        fs::write(d.join("Applications").join(APP).join("Contents/Info.plist"), info_plist("eu.exemple.grignote-menu", "1.0.0")).unwrap();
        fs::create_dir_all(d.join("Library/LaunchAgents")).unwrap();
        fs::write(d.join("Library/LaunchAgents/eu.exemple.grignote-menu.plist"), "x").unwrap();
        fs::write(d.join("Library/LaunchAgents/autre.chose.plist"), "x").unwrap();
        assert_eq!(ids_installes(&d), vec!["eu.exemple.grignote-menu".to_string()]);
        let chemin = chemin_installation(&d);
        assert!(choisir_id(None, &ids_installes(&d), &chemin).is_err(), "refus sur le disque réel");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn version_du_bundle_egale_cargo_toml_et_le_changelog_la_documente() {
        let cargo = include_str!("../Cargo.toml");
        let v = cargo.lines().find_map(|l| l.strip_prefix("version = ")).map(|s| s.trim().trim_matches('"').to_string()).expect("version dans Cargo.toml");
        assert_eq!(v, env!("CARGO_PKG_VERSION"));
        // Le bundle écrit exactement cette version dans Info.plist (la fonction appelée par `bundle`).
        let plist = info_plist(ID_PUBLIC, env!("CARGO_PKG_VERSION"));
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
