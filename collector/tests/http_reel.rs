//! Chemin HTTP réel : le binaire compilé appelle le vrai `curl` sur un serveur local qui rend des
//! réponses fictives (aucun réseau externe). Ignoré si `curl` ou `date` manquent.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;

fn disponible(programme: &str) -> bool {
    Command::new(programme).arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
}

fn param(requete: &str, nom: &str) -> Option<String> {
    let (_, q) = requete.split_once('?')?;
    q.split('&').find_map(|p| p.strip_prefix(&format!("{nom}=")).map(str::to_string))
}

fn repondre(mut flux: TcpStream, hier: &str, entetes_vus: &std::sync::Mutex<Vec<String>>) {
    let mut tampon = [0u8; 4096];
    let n = flux.read(&mut tampon).unwrap_or(0);
    let texte = String::from_utf8_lossy(&tampon[..n]).to_string();
    let premiere = texte.lines().next().unwrap_or("").to_string();
    let chemin = premiere.split_whitespace().nth(1).unwrap_or("").to_string();
    for l in texte.lines().filter(|l| l.to_lowercase().starts_with("authorization:")) {
        entetes_vus.lock().unwrap().push(l.to_string());
    }
    let corps = if chemin.starts_with("/spend/logs") {
        let jour = param(&chemin, "start_date").unwrap_or_default();
        format!(r#"[{{"spend":0.01,"prompt_tokens":100,"completion_tokens":50,"startTime":"{jour}T10:00:00+00:00","model":"acme-large-1","status":"success"}}]"#)
    } else if chemin.starts_with("/credits") {
        r#"{"data":{"total_credits":50.0,"total_usage":31.6}}"#.to_string()
    } else if chemin.starts_with("/activity") {
        format!(r#"{{"data":[{{"date":"{hier}","model":"demo/coder-32b","usage":0.5,"requests":5,"prompt_tokens":10,"completion_tokens":5,"reasoning_tokens":0}}]}}"#)
    } else {
        String::new()
    };
    let (code, corps) = if corps.is_empty() { ("404 Not Found", "{}".to_string()) } else { ("200 OK", corps) };
    let _ = write!(flux, "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corps}", corps.len());
}

#[test]
fn le_binaire_collecte_par_le_vrai_curl() {
    if !disponible("curl") || !disponible("date") {
        eprintln!("curl ou date absent : test ignoré");
        return;
    }
    let hier = Command::new("date").args(["-u", "-d", "yesterday", "+%F"]).output().unwrap();
    let hier = String::from_utf8_lossy(&hier.stdout).trim().to_string();
    assert_eq!(hier.len(), 10, "date -u -d yesterday : {hier}");

    let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = ecoute.local_addr().unwrap().port();
    let vus = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let vus_serveur = vus.clone();
    std::thread::spawn(move || {
        for flux in ecoute.incoming().flatten() {
            repondre(flux, &hier, &vus_serveur);
        }
    });

    let dir = std::env::temp_dir().join(format!("grignote-collector-http-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sortie = dir.join("vue.json");
    let cle = "cle-de-test-http";
    let r = Command::new(env!("CARGO_BIN_EXE_grignote-collector"))
        .args(["--out", sortie.to_str().unwrap()])
        .env("LITELLM_BASE_URL", format!("http://127.0.0.1:{port}"))
        .env("LITELLM_API_KEY", cle)
        .env("OPENROUTER_BASE_URL", format!("http://127.0.0.1:{port}"))
        .env("OPENROUTER_API_KEY", cle)
        .env_remove("GRIGNOTE_VUE")
        .output()
        .unwrap();
    assert!(r.status.success(), "stdout: {} stderr: {}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr));

    let vue: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&sortie).unwrap()).unwrap();
    let cartes = vue["categories"][0]["fournisseurs"].as_array().unwrap();
    assert_eq!(cartes.len(), 2);
    assert_eq!(cartes[0]["conso"]["30j"]["requetes"], 30); // une ligne par jour, 30 jours
    assert_eq!(cartes[0]["jetons_30j"]["entree"], 3000);
    assert_eq!(cartes[1]["etat"]["restant"], 18.4);
    assert_eq!(cartes[1]["conso"]["30j"]["requetes"], 5);
    assert!(cartes.iter().all(|c| c["erreur"].is_null()));
    let entetes = vus.lock().unwrap();
    assert_eq!(entetes.len(), 32, "30 appels LiteLLM + crédit + activité");
    assert!(entetes.iter().all(|h| h.ends_with(cle)), "la clé arrive en en-tête, par la config curl");
    assert!(!String::from_utf8_lossy(&r.stdout).contains(cle) && !String::from_utf8_lossy(&r.stderr).contains(cle));
    let _ = std::fs::remove_dir_all(&dir);
}
