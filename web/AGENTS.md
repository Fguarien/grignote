# AGENTS.md — grignote

- Appli en **lecture seule** : elle ne collecte rien. Toute nouvelle donnée se branche dans
  `the collector` (fleet-tools, `src/vue.rs`), jamais ici.
- `src/oidc_gate.rs` est une copie VENDORÉE de grignote (v4) : ne pas la modifier ici. Un correctif
  se fait dans grignote, puis se recopie avec le même numéro de version.
- Rust, crates à version exacte déjà admises par `quarantaine-crates` ; jamais de `cargo build` sur
  un hôte de production : le Dockerfile construit et teste.
- Aucune donnée réelle dans le dépôt (`data/` ignoré).
