//! Du JSON de `grignote-barre` (`{text, class, tooltip, panneau}`) aux entrées du menu, pour une
//! période. Pur : testé partout, le rendu AppKit (mac.rs) ne fait que dessiner ces entrées.
use serde_json::Value;

pub const PERIODES: [(&str, &str); 4] =
    [("aujourdhui", "Aujourd'hui"), ("7j", "7 jours"), ("30j", "30 jours"), ("mois", "Ce mois")];

#[derive(Debug, Clone, PartialEq)]
pub enum Entree {
    Titre(String),
    Info(String),
    Total(String),
    Alerte(String),
    Section(String),
    Ligne { nom: String, valeur: String, alerte: bool },
    Jauge { barre: String, texte: String, alerte: bool },
    Separateur,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Modele {
    pub titre: String,
    pub alerte: bool,
    pub entrees: Vec<Entree>,
}

/// Jauge en dix segments (« ▰▰▰▱▱▱▱▱▱▱ »).
pub fn barre(part: f64) -> String {
    let n = (part.clamp(0.0, 1.0) * 10.0).round() as usize;
    "▰".repeat(n) + &"▱".repeat(10 - n)
}

fn visible(v: &Value, periode: &str) -> bool {
    v.get("visible").and_then(|m| m.get(periode)).and_then(|b| b.as_bool()) != Some(false)
}

pub fn libelle_periode(periode: &str) -> &str {
    PERIODES.iter().find(|p| p.0 == periode).map(|p| p.1).unwrap_or(periode)
}

pub fn modele(v: &Value, periode: &str) -> Modele {
    let titre = v["text"].as_str().unwrap_or("—").to_string();
    let classe = v["class"].as_str().unwrap_or("ok");
    let alerte = matches!(classe, "alerte" | "erreur");
    let mut e = Vec::new();
    let Some(p) = v.get("panneau").filter(|p| p.is_object()) else {
        e.push(Entree::Titre("Grignote".into()));
        let t = v["tooltip"].as_str().unwrap_or("Relevé indisponible").to_string();
        e.push(if classe == "erreur" { Entree::Alerte(t) } else { Entree::Info(t) });
        return Modele { titre, alerte, entrees: e };
    };
    e.push(Entree::Titre(format!("Dépenses · {}", libelle_periode(periode))));
    if let Some(s) = p["statut"].as_str().filter(|s| !s.is_empty()) {
        e.push(Entree::Info(s.into()));
    }
    e.push(Entree::Total(p["totaux"][periode].as_str().unwrap_or("—").into()));
    if let Some(f) = p["factures"][periode].as_str().filter(|s| !s.is_empty()) {
        e.push(Entree::Info(f.into()));
    }
    for a in p["alertes"].as_array().into_iter().flatten().filter_map(|a| a.as_str()) {
        e.push(Entree::Alerte(a.into()));
    }
    for c in p["categories"].as_array().into_iter().flatten().filter(|c| visible(c, periode)) {
        e.push(Entree::Separateur);
        e.push(Entree::Section(c["libelle"].as_str().unwrap_or("").into()));
        for l in c["lignes"].as_array().into_iter().flatten().filter(|l| visible(l, periode)) {
            let j = &l["jauge"];
            let depasse = j["depasse"].as_bool() == Some(true);
            e.push(Entree::Ligne {
                nom: l["nom"].as_str().unwrap_or("?").into(),
                valeur: l["conso"][periode].as_str().unwrap_or("—").into(),
                alerte: depasse,
            });
            if let Some(t) = j["texte"].as_str().filter(|t| !t.is_empty()) {
                let b = if t == "relevé indisponible" { String::new() } else { j["part"].as_f64().map(barre).unwrap_or_default() };
                e.push(Entree::Jauge { barre: b, texte: t.into(), alerte: depasse });
            }
        }
    }
    Modele { titre, alerte, entrees: e }
}

/// Rendu texte (sous-commande `apercu`, tests) : ce que montre le menu, ligne à ligne.
pub fn texte(m: &Modele) -> String {
    let mut o = vec![format!("[barre] {}{}", m.titre, if m.alerte { " (rouge)" } else { "" })];
    for e in &m.entrees {
        o.push(match e {
            Entree::Titre(t) => format!("## {t}"),
            Entree::Info(t) => format!("   {t}"),
            Entree::Total(t) => format!("   TOTAL {t}"),
            Entree::Alerte(t) => format!("!! {t}"),
            Entree::Section(t) => format!("-- {t}"),
            Entree::Ligne { nom, valeur, alerte } => format!("   {nom} : {valeur}{}", if *alerte { " !" } else { "" }),
            Entree::Jauge { barre, texte, .. } => format!("      {}{texte}", if barre.is_empty() { String::new() } else { format!("{barre} ") }),
            Entree::Separateur => "   ----".into(),
        });
    }
    o.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn exemple() -> Value {
        json!({"text": "89,17 €", "class": "ok", "tooltip": "…", "panneau": {
            "statut": "À jour · relevé 10:42", "alertes": ["OVH : palier dépassé"],
            "totaux": {"aujourdhui": "17,01 €", "7j": "176 €", "30j": "549 €", "mois": "89,17 €"},
            "factures": {"aujourdhui": "", "7j": "Facturé 222 €", "30j": "Facturé 237 €", "mois": "Facturé 164 €"},
            "categories": [
                {"id": "cloud", "libelle": "Cloud · services", "visible": {"aujourdhui": false, "7j": true, "30j": true, "mois": false},
                 "lignes": [{"nom": "Hetzner", "conso": {"aujourdhui": "0 €", "7j": "43,77 €", "30j": "43,77 €", "mois": "0 €"}, "jauge": null,
                             "visible": {"aujourdhui": false, "7j": true, "30j": true, "mois": false}}]},
                {"id": "frontier", "libelle": "Abonnements IA", "visible": {"aujourdhui": true, "7j": true, "30j": true, "mois": true},
                 "lignes": [
                    {"nom": "Claude", "conso": {"aujourdhui": "6,07 €", "7j": "42,51 €", "30j": "182 €", "mois": "24,29 €"},
                     "jauge": {"depasse": false, "part": 0.3, "texte": "Semaine 30 %"}, "visible": {"mois": true}},
                    {"nom": "Gemini", "conso": {"mois": "0 €"}, "jauge": {"depasse": false, "part": 0.0, "texte": "relevé indisponible"}, "visible": {"mois": true}},
                    {"nom": "OVH", "conso": {"mois": "70 €"}, "jauge": {"depasse": true, "part": 1.0, "texte": "70 € sur 50 €"}, "visible": {"mois": true}}]}]}})
    }

    #[test]
    fn mois_masque_le_cloud_a_zero() {
        let m = modele(&exemple(), "mois");
        assert_eq!(m.titre, "89,17 €");
        assert!(!m.alerte);
        assert_eq!(m.entrees[0], Entree::Titre("Dépenses · Ce mois".into()));
        assert!(m.entrees.contains(&Entree::Total("89,17 €".into())));
        assert!(m.entrees.contains(&Entree::Info("Facturé 164 €".into())));
        assert!(m.entrees.contains(&Entree::Alerte("OVH : palier dépassé".into())));
        assert!(!m.entrees.contains(&Entree::Section("Cloud · services".into())));
        assert!(m.entrees.contains(&Entree::Jauge { barre: "▰▰▰▱▱▱▱▱▱▱".into(), texte: "Semaine 30 %".into(), alerte: false }));
        assert!(m.entrees.contains(&Entree::Jauge { barre: String::new(), texte: "relevé indisponible".into(), alerte: false }));
        assert!(m.entrees.contains(&Entree::Ligne { nom: "OVH".into(), valeur: "70 €".into(), alerte: true }));
    }

    #[test]
    fn sept_jours_montre_le_cloud_et_pas_de_facture_vide() {
        let m = modele(&exemple(), "7j");
        assert!(m.entrees.contains(&Entree::Ligne { nom: "Hetzner".into(), valeur: "43,77 €".into(), alerte: false }));
        let a = modele(&exemple(), "aujourdhui");
        assert!(!a.entrees.iter().any(|e| matches!(e, Entree::Info(t) if t.starts_with("Facturé"))));
    }

    #[test]
    fn erreur_sans_panneau() {
        let m = modele(&json!({"text": "—", "class": "erreur", "tooltip": "curl : délai dépassé"}), "mois");
        assert!(m.alerte);
        assert_eq!(m.entrees[1], Entree::Alerte("curl : délai dépassé".into()));
        let attente = modele(&json!({"text": "…", "class": "ok", "tooltip": "Relevé en cours"}), "mois");
        assert_eq!(attente.entrees[1], Entree::Info("Relevé en cours".into()));
    }

    #[test]
    fn barre_bornee() {
        assert_eq!(barre(0.0), "▱▱▱▱▱▱▱▱▱▱");
        assert_eq!(barre(1.7), "▰▰▰▰▰▰▰▰▰▰");
        assert_eq!(barre(0.55), "▰▰▰▰▰▰▱▱▱▱");
    }
}
