//! Ce que les sources rendent, avant assemblage de `vue.json`.

use crate::date::Jour;

/// Fenêtre d'historique du `vue.json` (jours, aujourd'hui compris).
pub const JOURS: i64 = 30;

/// Une ligne de consommation : un modèle, un jour.
#[derive(Clone, Debug)]
pub struct Ligne {
    pub jour: Jour,
    pub modele: String,
    /// Dépense en dollars US (les deux sources facturent en USD).
    pub usd: f64,
    pub entree: u64,
    pub sortie: u64,
    pub cache_lu: u64,
    pub cache_ecrit: u64,
    pub raisonnement: u64,
    pub requetes: u64,
    pub echecs: u64,
}

impl Ligne {
    pub fn nouvelle(jour: Jour, modele: &str) -> Ligne {
        Ligne { jour, modele: modele.to_string(), usd: 0.0, entree: 0, sortie: 0, cache_lu: 0, cache_ecrit: 0, raisonnement: 0, requetes: 0, echecs: 0 }
    }
}

/// Crédit prépayé restant (OpenRouter).
#[derive(Clone, Debug)]
pub struct Solde {
    pub utilise: f64,
    pub limite: f64,
    pub restant: f64,
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct Fournisseur {
    pub id: String,
    pub nom: String,
    pub icone: String,
    pub lignes: Vec<Ligne>,
    pub erreur: Option<String>,
    pub solde: Option<Solde>,
}

impl Fournisseur {
    pub fn nouveau(id: &str, nom: &str) -> Fournisseur {
        Fournisseur { id: id.to_string(), nom: nom.to_string(), icone: format!("icons/{id}.svg"), lignes: Vec::new(), erreur: None, solde: None }
    }

    pub fn en_erreur(id: &str, nom: &str, erreur: String) -> Fournisseur {
        let mut f = Fournisseur::nouveau(id, nom);
        f.erreur = Some(erreur);
        f
    }
}
