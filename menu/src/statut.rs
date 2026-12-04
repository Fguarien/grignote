//! « Vérifier l'état des fournisseurs » (Réglages › Général) : interroge les pages d'état des
//! fournisseurs qui en publient une au format Statuspage (`/api/v2/status.json`) et rend les
//! incidents à montrer dans l'icône et le menu. Sans réglage activé, rien n'est appelé.
use serde_json::Value;

/// (ids de fournisseurs Grignote, nom, URL de l'API d'état)
pub const SOURCES: &[(&[&str], &str, &str)] = &[
    (&["claude", "claudeplatform"], "Claude", "https://status.claude.com/api/v2/status.json"),
    (&["mistral"], "Mistral", "https://status.mistral.ai/api/v2/status.json"),
];

/// (indicateur, description) d'une réponse Statuspage : `none`, `minor`, `major`, `critical`, `maintenance`.
pub fn analyser(brut: &str) -> Option<(String, String)> {
    let v: Value = serde_json::from_str(brut).ok()?;
    let s = &v["status"];
    Some((s["indicator"].as_str()?.to_string(), s["description"].as_str().unwrap_or("").to_string()))
}

/// Lignes d'incident à afficher (« Claude : Partial System Outage »), vide si tout va bien.
pub fn incidents(releve: &[(String, String, String)]) -> Vec<String> {
    releve.iter().filter(|(_, ind, _)| ind != "none").map(|(nom, ind, desc)| format!("{nom} : {}", if desc.is_empty() { ind.as_str() } else { desc.as_str() })).collect()
}

/// Un tour : (nom, indicateur, description) pour chaque source qui répond.
pub fn releve() -> Vec<(String, String, String)> {
    let mut out = vec![];
    for (_, nom, url) in SOURCES {
        let Ok(o) = std::process::Command::new("curl").args(["-sS", "-f", "-m", "10", url]).output() else { continue };
        if !o.status.success() {
            continue;
        }
        if let Some((i, d)) = analyser(&String::from_utf8_lossy(&o.stdout)) {
            out.push((nom.to_string(), i, d));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuspage() {
        assert_eq!(analyser(r#"{"page":{},"status":{"indicator":"none","description":"All Systems Operational"}}"#), Some(("none".into(), "All Systems Operational".into())));
        assert_eq!(analyser("pas du json"), None);
        assert_eq!(analyser(r#"{"status":{}}"#), None);
    }
    #[test]
    fn incidents_seulement_si_pas_none() {
        let r = vec![("Claude".to_string(), "none".to_string(), "All Systems Operational".to_string()), ("Mistral".to_string(), "minor".to_string(), "Minor Service Outage".to_string()), ("X".to_string(), "major".to_string(), String::new())];
        assert_eq!(incidents(&r), vec!["Mistral : Minor Service Outage".to_string(), "X : major".to_string()]);
        assert!(incidents(&r[..1]).is_empty());
    }
}
