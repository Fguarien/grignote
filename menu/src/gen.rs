//! `grignote-menu gen-textes <Resources de CodexBar> <src>` : régénère `src/textes.rs` — pour chaque
//! `k("clé")` des sources de la fenêtre Réglages, le texte anglais et français des
//! `Localizable.strings` de CodexBar 0.85.0 (Peter Steinberger, MIT), sinon `textes_extra.rs`.
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// `"clé" = "valeur";` → table (séquences `\"`, `\n`, `\\` décodées).
pub fn lire_strings(brut: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for l in brut.lines() {
        let l = l.trim();
        if !l.starts_with('"') || !l.ends_with(';') {
            continue;
        }
        let Some((cle, reste)) = guillemets(l) else { continue };
        let reste = reste.trim_start();
        let Some(reste) = reste.strip_prefix('=') else { continue };
        if let Some((val, _)) = guillemets(reste.trim_start()) {
            m.insert(cle, val);
        }
    }
    m
}
/// Premier littéral entre guillemets de `s` (qui commence par `"`) et le reste de la ligne.
fn guillemets(s: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut it = s.char_indices().skip(1);
    while let Some((i, ch)) = it.next() {
        match ch {
            '\\' => match it.next()?.1 {
                'n' => out.push('\n'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                x => {
                    out.push('\\');
                    out.push(x)
                }
            },
            '"' => return Some((out, &s[i + 1..])),
            x => out.push(x),
        }
    }
    None
}
/// Clés des appels `k("…")` et `t("…")` d'un source.
pub fn cles_du_source(src: &str) -> Vec<String> {
    let mut v = vec![];
    for aiguille in ["k(\"", "t(\""] {
        let mut reste = src;
        while let Some(i) = reste.find(aiguille) {
            let avant = reste[..i].chars().last();
            let apres = &reste[i + 2..];
            if !avant.map(|c| c.is_alphanumeric() || c == '_').unwrap_or(false) {
                if let Some((cle, _)) = guillemets(apres) {
                    if !v.contains(&cle) {
                        v.push(cle);
                    }
                }
            }
            reste = &reste[i + 3..];
        }
    }
    v
}
fn rust(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}
/// Contenu de `textes.rs` ; `manque` reçoit les clés introuvables.
pub fn generer(cles: &[String], en: &HashMap<String, String>, fr: &HashMap<String, String>, extra: &[(&str, &str, &str)], manque: &mut Vec<String>) -> String {
    let mut cles: Vec<&String> = cles.iter().collect();
    cles.sort();
    let mut o = String::from("// Généré par `grignote-menu gen-textes` — NE PAS ÉDITER. Textes de CodexBar 0.85.0 (Peter Steinberger,\n// MIT), Localizable.strings en/fr, plus les textes propres à Grignote (textes_extra.rs).\npub static TEXTES: &[(&str, &str, &str)] = &[\n");
    for k in cles {
        let (e, f) = match extra.iter().find(|x| x.0 == k) {
            Some(x) => (x.1.to_string(), x.2.to_string()),
            None if !k.chars().any(|c| c.is_alphabetic()) => (k.to_string(), k.to_string()), // « 50 % » : pas de traduction
            None => match en.get(k) {
                Some(e) => (e.clone(), fr.get(k).cloned().unwrap_or_else(|| e.clone())),
                None => {
                    manque.push(k.clone());
                    continue;
                }
            },
        };
        o.push_str(&format!("    (\"{}\", \"{}\", \"{}\"),\n", rust(k), rust(&e), rust(&f)));
    }
    o.push_str("];\n\n/// Texte de `cle` (français si `fr`) ; une clé inconnue se rend telle quelle, jamais de panique.\npub fn cherche(cle: &str, fr: bool) -> &str {\n    match TEXTES.binary_search_by(|(k, _, _)| (*k).cmp(cle)) {\n        Ok(i) => {\n            if fr {\n                TEXTES[i].2\n            } else {\n                TEXTES[i].1\n            }\n        }\n        Err(_) => cle,\n    }\n}\n");
    o
}
pub fn lancer(args: &[String]) -> Result<(), String> {
    let (res, src) = match (args.first(), args.get(1)) {
        (Some(a), Some(b)) => (Path::new(a), Path::new(b)),
        _ => return Err("usage : gen-textes <Resources de CodexBar> <dossier src>".into()),
    };
    let lire = |p: std::path::PathBuf| fs::read_to_string(&p).map_err(|e| format!("{} : {e}", p.display()));
    let en = lire_strings(&lire(res.join("en.lproj/Localizable.strings"))?);
    let fr = lire_strings(&lire(res.join("fr.lproj/Localizable.strings"))?);
    let mut cles: Vec<String> = vec![];
    for f in ["reglages.rs", "fenetre.rs", "alertes.rs"] {
        if let Ok(s) = fs::read_to_string(src.join(f)) {
            for k in cles_du_source(&s) {
                if !cles.contains(&k) {
                    cles.push(k);
                }
            }
        }
    }
    let mut manque = vec![];
    let contenu = generer(&cles, &en, &fr, crate::textes_extra::EXTRA, &mut manque);
    fs::write(src.join("textes.rs"), contenu).map_err(|e| e.to_string())?;
    println!("{} clés, {} manquantes", cles.len(), manque.len());
    for m in &manque {
        println!("MANQUE {m}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_et_cles() {
        let m = lire_strings("/* c */\n\"a\" = \"un \\\"deux\\\"\\nx\";\n\"b b\" = \"v\";\n");
        assert_eq!(m["a"], "un \"deux\"\nx");
        assert_eq!(m["b b"], "v");
        let ks = cles_du_source("let x = k(\"a\"); let y = ok(\"z\"); k(\"b b\"); self.t(\"c\"); fmt(\"d\")");
        assert_eq!(ks, vec!["a".to_string(), "b b".to_string(), "c".to_string()]);
    }
    #[test]
    fn generation_tri_extra_et_manque() {
        let en = HashMap::from([("b".to_string(), "Bee".to_string())]);
        let fr = HashMap::from([("b".to_string(), "Abeille".to_string())]);
        let mut manque = vec![];
        let s = generer(&["z".into(), "b".into(), "q".into()], &en, &fr, &[("z", "Zed", "Zède")], &mut manque);
        assert_eq!(manque, vec!["q".to_string()]);
        assert!(s.find("(\"b\"").unwrap() < s.find("(\"z\"").unwrap());
        assert!(s.contains("(\"z\", \"Zed\", \"Zède\")") && s.contains("(\"b\", \"Bee\", \"Abeille\")"));
    }
}
