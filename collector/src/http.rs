//! GET HTTP par le `curl` du système. La configuration curl (URL et en-têtes, donc la clé d'API)
//! passe par l'entrée standard : jamais dans `argv`, que `ps` montre à tout le monde.

use std::io::Write;
use std::process::{Command, Stdio};

pub trait Http {
    /// GET ; rend le code HTTP et le corps, ou un message d'erreur sans secret.
    fn get(&self, url: &str, entetes: &[String]) -> Result<(u16, String), String>;
}

pub struct Curl;

/// Échappement d'une valeur entre guillemets dans une config curl (`\\`, `\"`, retours à la ligne).
fn echapper(v: &str) -> String {
    let mut r = String::with_capacity(v.len() + 4);
    for c in v.chars() {
        match c {
            '\\' | '"' => {
                r.push('\\');
                r.push(c);
            }
            '\n' | '\r' => {}
            _ => r.push(c),
        }
    }
    r
}

pub fn config_curl(url: &str, entetes: &[String]) -> String {
    let mut config = format!("url = \"{}\"\n", echapper(url));
    for h in entetes {
        config.push_str(&format!("header = \"{}\"\n", echapper(h)));
    }
    config
}

impl Http for Curl {
    fn get(&self, url: &str, entetes: &[String]) -> Result<(u16, String), String> {
        let mut enfant = Command::new("curl")
            .args(["-sS", "--max-time", "45", "-K", "-", "-w", "\n%{http_code}"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("curl introuvable : {e}"))?;
        let config = config_curl(url, entetes);
        enfant.stdin.take().ok_or("stdin de curl indisponible")?.write_all(config.as_bytes()).map_err(|e| e.to_string())?;
        let sortie = enfant.wait_with_output().map_err(|e| e.to_string())?;
        if !sortie.status.success() {
            return Err(format!("curl a échoué (code {}) : {}", sortie.status.code().unwrap_or(-1), String::from_utf8_lossy(&sortie.stderr).trim()));
        }
        let texte = String::from_utf8_lossy(&sortie.stdout).to_string();
        let (corps, code) = texte.rsplit_once('\n').unwrap_or(("", "0"));
        Ok((code.trim().parse().unwrap_or(0), corps.to_string()))
    }
}

/// Réponses enregistrées (fictives) pour les tests : aucun réseau.
#[cfg(test)]
pub mod faux {
    use super::Http;
    use std::cell::RefCell;

    pub struct Faux {
        /// (fragment d'URL, code, corps) : la première entrée dont le fragment figure dans l'URL répond.
        pub reponses: Vec<(String, u16, String)>,
        pub defaut: (u16, String),
        pub appels: RefCell<Vec<(String, Vec<String>)>>,
    }

    impl Faux {
        pub fn nouveau(defaut: (u16, &str)) -> Faux {
            Faux { reponses: Vec::new(), defaut: (defaut.0, defaut.1.to_string()), appels: RefCell::new(Vec::new()) }
        }

        pub fn avec(mut self, fragment: &str, code: u16, corps: &str) -> Faux {
            self.reponses.push((fragment.to_string(), code, corps.to_string()));
            self
        }
    }

    impl Http for Faux {
        fn get(&self, url: &str, entetes: &[String]) -> Result<(u16, String), String> {
            self.appels.borrow_mut().push((url.to_string(), entetes.to_vec()));
            for (fragment, code, corps) in &self.reponses {
                if url.contains(fragment.as_str()) {
                    return Ok((*code, corps.clone()));
                }
            }
            Ok(self.defaut.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_config_curl_echappe_et_ne_porte_pas_de_saut_de_ligne() {
        let c = config_curl("http://h.example/x", &["Authorization: Bearer a\"b\nc".to_string()]);
        assert_eq!(c, "url = \"http://h.example/x\"\nheader = \"Authorization: Bearer a\\\"bc\"\n");
    }
}
