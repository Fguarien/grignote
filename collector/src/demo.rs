//! Mode `--demo` : données entièrement fictives (modèles et montants inventés), déterministes,
//! sans aucun accès réseau. Sert à voir l'appli tourner avant de brancher une vraie source.

use crate::date::Jour;
use crate::modele::{Fournisseur, Ligne, Solde, JOURS};

/// Générateur xorshift64 : toujours la même suite pour la même graine.
struct Alea(u64);

impl Alea {
    fn suivant(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Entier dans `[a, b]`.
    fn entre(&mut self, a: u64, b: u64) -> u64 {
        a + self.suivant() % (b - a + 1)
    }
}

/// (modèle, requêtes par jour min/max, jetons d'entrée par requête, de sortie, USD par million d'entrée / de sortie)
type Modele = (&'static str, (u64, u64), (u64, u64), (u64, u64), (f64, f64));

const LITELLM: [Modele; 3] = [
    ("acme-large-1", (20, 60), (1500, 4000), (300, 900), (3.0, 15.0)),
    ("acme-small-1", (80, 200), (400, 1200), (100, 400), (0.15, 0.6)),
    ("acme-embed-1", (30, 90), (200, 800), (0, 0), (0.02, 0.0)),
];

const OPENROUTER: [Modele; 2] = [("demo/coder-32b", (10, 40), (3000, 9000), (500, 1500), (0.9, 0.9)), ("demo/llama-70b", (5, 25), (1500, 5000), (300, 1000), (0.6, 0.8))];

fn fournisseur(id: &str, nom: &str, modeles: &[Modele], t: Jour, graine: u64) -> Fournisseur {
    let mut f = Fournisseur::nouveau(id, nom);
    let mut a = Alea(graine);
    for n in 0..JOURS {
        let jour = t.plus(-n);
        // Week-end : trois fois moins. Le 1970-01-01 était un jeudi ; lundi = 0 donne (jours + 3) % 7.
        let creux = matches!((jour.0 + 3).rem_euclid(7), 5 | 6);
        for (modele, req, entree, sortie, prix) in modeles {
            let mut requetes = a.entre(req.0, req.1);
            if creux {
                requetes = requetes / 3 + 1;
            }
            let mut l = Ligne::nouvelle(jour, modele);
            l.requetes = requetes;
            l.entree = requetes * a.entre(entree.0, entree.1);
            l.sortie = requetes * a.entre(sortie.0, sortie.1);
            l.echecs = if a.entre(0, 9) == 0 { 1 } else { 0 };
            l.usd = (l.entree as f64 * prix.0 + l.sortie as f64 * prix.1) / 1_000_000.0;
            f.lignes.push(l);
        }
    }
    f
}

pub fn fournisseurs(t: Jour) -> Vec<Fournisseur> {
    let litellm = fournisseur("litellm", "LiteLLM", &LITELLM, t, 0x5eed_0001);
    let mut openrouter = fournisseur("openrouter", "OpenRouter", &OPENROUTER, t, 0x5eed_0002);
    openrouter.solde = Some(Solde { utilise: 31.6, limite: 50.0, restant: 18.4, source: "démo (fictif)".to_string() });
    vec![litellm, openrouter]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministe_et_non_vide() {
        let t = Jour(20_792);
        let a = fournisseurs(t);
        let b = fournisseurs(t);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].lignes.len(), 30 * 3);
        assert_eq!(a[1].lignes.len(), 30 * 2);
        for (x, y) in a.iter().zip(b.iter()) {
            assert!(x.lignes.iter().zip(y.lignes.iter()).all(|(p, q)| p.usd == q.usd && p.entree == q.entree && p.modele == q.modele));
        }
        assert!(a[0].lignes.iter().map(|l| l.usd).sum::<f64>() > 1.0);
        assert!(a[0].erreur.is_none() && a[1].erreur.is_none());
    }

    #[test]
    fn la_demo_ne_cite_que_des_noms_inventes() {
        let texte = serde_json::to_string(&crate::vue::assembler(&fournisseurs(Jour(20_792)), Jour(20_792), "x", 1.08)).unwrap();
        for interdit in ["gpt-", "claude", "gemini", "mistral", "llama-4"] {
            assert!(!texte.contains(interdit), "nom réel dans la démo : {interdit}");
        }
        assert!(texte.contains("acme-large-1") && texte.contains("demo/coder-32b"));
    }
}
