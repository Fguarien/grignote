//! `grignote-menu bundle <dossier> [--barre <grignote-barre>] [--install]` : assemble
//! `Grignote Menu.app` (exécutable principal = ce binaire, `grignote-barre` en Helpers), signature
//! ad hoc. `--install` : copie dans ~/Applications et pose l'agent de connexion (LaunchAgent).
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const APP: &str = "Grignote Menu.app";
pub const ID: &str = "io.github.fguarien.grignote-menu";

pub fn info_plist(version: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>CFBundleName</key><string>Grignote Menu</string>\n  <key>CFBundleIdentifier</key><string>{ID}</string>\n  <key>CFBundleExecutable</key><string>grignote-menu</string>\n  <key>CFBundlePackageType</key><string>APPL</string>\n  <key>CFBundleShortVersionString</key><string>{version}</string>\n  <key>CFBundleVersion</key><string>{version}</string>\n  <key>LSMinimumSystemVersion</key><string>12.0</string>\n  <key>LSUIElement</key><true/>\n  <key>NSHighResolutionCapable</key><true/>\n</dict>\n</plist>\n")
}

/// Agent de connexion : lance l'app à l'ouverture de session et la relance si elle tombe (pas
/// après « Quitter », qui sort en 0).
pub fn launch_agent(exe: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key><string>{ID}</string>\n  <key>ProgramArguments</key><array><string>{exe}</string></array>\n  <key>RunAtLoad</key><true/>\n  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>\n  <key>ProcessType</key><string>Interactive</string>\n</dict>\n</plist>\n")
}

fn copie_exec(src: &Path, dst: &Path) -> Result<(), String> {
    fs::copy(src, dst).map_err(|e| format!("copie {} : {e}", src.display()))?;
    fs::set_permissions(dst, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

fn lance(cmd: &mut Command) -> Result<(), String> {
    let o = cmd.output().map_err(|e| format!("{cmd:?} : {e}"))?;
    if o.status.success() { Ok(()) } else { Err(format!("{cmd:?} : {}", String::from_utf8_lossy(&o.stderr).trim())) }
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
    lance(Command::new("codesign").args(["--force", "-s", "-"]).arg(app.join("Contents/Helpers/grignote-barre")))?;
    lance(Command::new("codesign").args(["--force", "-s", "-"]).arg(&app))?;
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
    fs::write(&agent, launch_agent(&cible.join("Contents/MacOS/grignote-menu").to_string_lossy())).map_err(|e| e.to_string())?;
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
        assert!(i.contains("<string>io.github.fguarien.grignote-menu</string>"));
        assert!(i.contains("<key>CFBundleExecutable</key><string>grignote-menu</string>"));
        let a = launch_agent("/Users/x/Applications/Grignote Menu.app/Contents/MacOS/grignote-menu");
        assert!(a.contains("<string>/Users/x/Applications/Grignote Menu.app/Contents/MacOS/grignote-menu</string>"));
        assert!(a.contains("<key>SuccessfulExit</key><false/>"));
    }
}
