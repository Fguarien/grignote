//! Messages d'erreur à l'affichage : jamais le nom d'un autre outil ni une consigne qui renvoie à son
//! interface. Les erreurs connues deviennent des phrases Grignote (FR/EN) ; les autres perdent les
//! consignes (« Update … or report this », « … in the provider menu ») et le nom est remplacé.

/// (fragment en minuscules, français, anglais)
const CONNUES: &[(&str, &str, &str)] = &[
    ("not logged in", "Non connecté.", "Not signed in."),
    ("session expired", "Session expirée.", "Session expired."),
    ("token expired", "Jeton expiré.", "Token expired."),
    ("credentials expired", "Identifiants expirés.", "Credentials expired."),
    ("credentials are currently unavailable", "Identifiants indisponibles.", "Credentials unavailable."),
    ("unrecognized response", "Réponse du fournisseur non reconnue.", "Unrecognized provider response."),
    ("cookie decryption is disabled", "Déchiffrement des cookies désactivé sur ce Mac.", "Cookie decryption is disabled on this Mac."),
    ("cannot read safari cookies", "Cookies Safari illisibles : accès complet au disque requis.", "Safari cookies unreadable: Full Disk Access required."),
    ("keychain access was denied", "Accès au trousseau refusé.", "Keychain access denied."),
    ("no available fetch strategy", "Aucune méthode de relevé disponible.", "No reading method available."),
];

/// Une phrase qui renvoie à l'interface d'un autre outil est retirée.
fn consigne(bas: &str) -> bool {
    bas.contains("report this")
        || bas.contains("provider menu")
        || bas.contains("click refresh")
        || (bas.contains("codexbar")
            && ["update", "open ", "settings", "menu", "refresh", "reinstall", "enable", "allow", "choose", "check ", "re-grant"].iter().any(|m| bas.contains(m)))
}

fn nom(s: &str) -> String {
    s.replace("CodexBarCLI", "Grignote").replace("CodexBar", "Grignote").replace("Codexbar", "Grignote").replace("codexbar", "Grignote")
}

pub fn nettoyer(msg: &str, fr: bool) -> String {
    let mut phrases: Vec<String> = vec![];
    let mut cur = String::new();
    let chars: Vec<char> = msg.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if *c == '\n' {
            if !cur.trim().is_empty() {
                phrases.push(std::mem::take(&mut cur));
            }
            cur.clear();
            continue;
        }
        cur.push(*c);
        if matches!(c, '.' | '!' | '?') && chars.get(i + 1).is_none_or(|n| n.is_whitespace()) {
            phrases.push(std::mem::take(&mut cur));
        }
    }
    if !cur.trim().is_empty() {
        phrases.push(cur);
    }
    let mut sortie: Vec<String> = vec![];
    for p in phrases {
        let bas = p.to_lowercase();
        if let Some((_, f, e)) = CONNUES.iter().find(|k| bas.contains(k.0)) {
            let t = if fr { f } else { e }.to_string();
            if !sortie.contains(&t) {
                sortie.push(t);
            }
        } else if !consigne(&bas) {
            let t = nom(p.trim());
            if !t.is_empty() {
                sortie.push(t);
            }
        }
    }
    let r = sortie.join(" ").trim().to_string();
    if r.is_empty() {
        if fr { "Relevé indisponible." } else { "Reading unavailable." }.into()
    } else {
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connues_en_phrases_grignote() {
        assert_eq!(nettoyer("Not logged in", true), "Non connecté.");
        assert_eq!(nettoyer("Not logged in", false), "Not signed in.");
        assert_eq!(nettoyer("Chatbox AI returned an unrecognized response. Update CodexBar and try again.", true), "Réponse du fournisseur non reconnue.");
    }
    #[test]
    fn consignes_retirees_nom_remplace() {
        let m = nettoyer("Claude OAuth token expired. CodexBar CLI does not launch Claude to refresh credentials. Update CodexBar or report this.", true);
        assert!(!m.to_lowercase().contains("codexbar") && !m.contains("report this"), "{m}");
        let m = nettoyer("Quota lookup failed. Enable it in the provider menu.", true);
        assert_eq!(m, "Quota lookup failed.");
        assert_eq!(nettoyer("CodexBarCLI : code 1 boom", true), "Grignote : code 1 boom");
        assert_eq!(nettoyer("Update CodexBar or report this.", true), "Relevé indisponible.");
        assert_eq!(nettoyer("Update CodexBar or report this.", false), "Reading unavailable.");
        assert_eq!(nettoyer("TypeSafe session expired.", true), "Session expirée.");
        assert_eq!(nettoyer("plain", true), "plain");
    }
    #[test]
    fn jamais_codexbar_dans_la_sortie() {
        for e in ["CodexBar can't show its menu bar icon", "Another CodexBar process is changing managed accounts. Try again after it finishes.", "Cached by the CodexBar app (the keychain was unavailable here). Click Refresh to re-grant CodexBar access.", "Check Full Disk Access for CodexBar."] {
            for fr in [true, false] {
                assert!(!nettoyer(e, fr).to_lowercase().contains("codexbar"), "{e}");
            }
        }
    }
    #[test]
    fn aucun_texte_affichable_ne_cite_codexbar_hors_licence() {
        for (k, en, fr) in crate::textes::TEXTES {
            for t in [en, fr] {
                let cite = t.to_lowercase().contains("codexbar");
                assert!(!cite || *k == "acknowledgements_codexbar", "{k} : {t}");
            }
        }
        let n = crate::textes::TEXTES.iter().filter(|(_, e, f)| e.to_lowercase().contains("codexbar") || f.to_lowercase().contains("codexbar")).count();
        assert_eq!(n, 1, "la mention de licence, une seule fois");
    }
}
