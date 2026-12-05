//! Graphes du sous-menu d'un fournisseur (CodexBar : `PlanUtilizationHistoryChartMenuView`,
//! `QuotaBurndownChartMenuView`, `CreditsHistoryChartMenuView`, `UsageBreakdownChartMenuView`,
//! mode « Live » de `ProviderMenuChartContent`), calculés en pur depuis l'objet `usage` de `/api/barre`.

use crate::carte::*;

const HAUT: f64 = 54.0;
/// (crédits par jour, dérivés des soldes ?, unité).
pub type CreditsSerie = (Vec<(String, f64)>, bool, String);

fn entete(titre: String) -> Vec<Op> {
    vec![Op::Texte { x: PAD, y: 19.0, t: titre, taille: 13.0, poids: 0.3, coul: c(Base::Label), align: Align::G }]
}
fn pied(ops: &mut Vec<Op>, y: f64, t: String) {
    ops.push(Op::Texte { x: PAD, y, t, taille: 11.0, poids: 0.0, coul: c(Base::Secondaire), align: Align::G });
}
fn barres(ops: &mut Vec<Op>, valeurs: &[f64], max: f64, cadre: R, coul: Coul) {
    let R { x, y, w, h } = cadre;
    ops.push(Op::Ligne { x1: x, x2: x + w, y: y + h, coul: ca(Base::Separateur, 0.6) });
    let pas = w / valeurs.len().max(1) as f64;
    for (i, v) in valeurs.iter().enumerate() {
        let bh = if *v > 0.0 && max > 0.0 { (v / max * h).clamp(1.5, h) } else { 0.0 };
        if bh > 0.0 {
            ops.push(Op::Rect { r: r(x + i as f64 * pas + pas * 0.15, y + h - bh, (pas * 0.7).max(1.0), bh), rayon: 1.0, coul });
        }
    }
}
fn pour<'a, T>(l: &'a [(String, T)], id: &str) -> Option<&'a T> {
    l.iter().find(|(i, _)| i == id).map(|(_, x)| x)
}

/// Utilisation du plan : un histogramme par fenêtre, % utilisé par jour.
pub fn utilisation_plan(p: &Fournisseur, u: &Usage) -> Option<Vue> {
    let jours = pour(&u.fenetres_jours, &p.id)?;
    let mut libs: Vec<String> = vec![];
    for (_, f) in jours {
        for (l, _) in f {
            if !libs.contains(l) {
                libs.push(l.clone());
            }
        }
    }
    if libs.is_empty() {
        return None;
    }
    let mut ops = entete(format!("Utilisation du plan · {}", p.nom));
    let mut y = 30.0;
    for l in &libs {
        let serie: Vec<f64> = jours.iter().map(|(_, f)| f.iter().find(|(x, _)| x == l).map(|a| a.1).unwrap_or(0.0)).collect();
        ops.push(Op::Texte { x: PAD, y: y + 8.0, t: format!("{l} · {}% max", serie.iter().cloned().fold(0.0, f64::max).round() as i64), taille: 11.0, poids: 0.0, coul: c(Base::Label), align: Align::G });
        barres(&mut ops, &serie, 100.0, r(PAD, y + 16.0, LARGEUR - 2.0 * PAD, HAUT), teinte(p));
        y += HAUT + 30.0;
    }
    pied(&mut ops, y, format!("{} jour(s) d'échantillons", jours.len()));
    Some(Vue { h: y + 14.0, ops, zones: vec![] })
}

/// Quota restant : pour chaque fenêtre, les points relevés (100 − % utilisé) dans le temps.
pub fn burndown(p: &Fournisseur, u: &Usage) -> Option<Vue> {
    let pts = pour(&u.fenetres_points, &p.id)?;
    let mut libs: Vec<String> = vec![];
    for (l, _, _) in pts {
        if !libs.contains(l) {
            libs.push(l.clone());
        }
    }
    let (t0, t1) = (pts.iter().map(|x| x.1).min()?, pts.iter().map(|x| x.1).max()?);
    let mut ops = entete(format!("Quota restant · {}", p.nom));
    let (gx, gw) = (PAD, LARGEUR - 2.0 * PAD);
    let mut y = 30.0;
    for l in &libs {
        let mut serie: Vec<&PointFenetre> = pts.iter().filter(|x| &x.0 == l).collect();
        serie.sort_by_key(|x| x.1);
        let dernier = serie.last()?;
        ops.push(Op::Texte { x: PAD, y: y + 8.0, t: format!("{l} · {}% restant", (100.0 - dernier.2).clamp(0.0, 100.0).round() as i64), taille: 11.0, poids: 0.0, coul: c(Base::Label), align: Align::G });
        ops.push(Op::Ligne { x1: gx, x2: gx + gw, y: y + 16.0 + HAUT, coul: ca(Base::Separateur, 0.6) });
        for q in &serie {
            let fx = if t1 > t0 { (q.1 - t0) as f64 / (t1 - t0) as f64 } else { 1.0 };
            let restant = (100.0 - q.2).clamp(0.0, 100.0);
            ops.push(Op::Rect { r: r(gx + fx * (gw - 3.0), y + 16.0 + HAUT - restant / 100.0 * HAUT - 1.5, 3.0, 3.0), rayon: 1.5, coul: teinte(p) });
        }
        y += HAUT + 30.0;
    }
    pied(&mut ops, y, format!("{} relevé(s)", pts.len()));
    Some(Vue { h: y + 14.0, ops, zones: vec![] })
}

/// Consommation de crédits par jour : `credits_jour` (openrouter) ou, à défaut, baisse du solde d'un jour à l'autre.
/// Rend (série (jour, crédits), dérivée ?, unité).
pub fn credits_par_jour(p: &Fournisseur, u: &Usage) -> Option<CreditsSerie> {
    if let Some(l) = pour(&u.credits_jour, &p.id).filter(|l| !l.is_empty()) {
        let mut par: Vec<(String, f64)> = vec![];
        for (jour, _, credits, _) in l {
            match par.iter_mut().find(|x| x.0 == *jour) {
                Some(x) => x.1 += credits,
                None => par.push((jour.clone(), *credits)),
            }
        }
        par.sort_by(|a, b| a.0.cmp(&b.0));
        return Some((par, false, l[0].3.clone()));
    }
    let s = pour(&u.soldes, &p.id).filter(|l| l.len() >= 2)?;
    let mut s: Vec<&Solde> = s.iter().collect();
    s.sort_by(|a, b| a.0.cmp(&b.0));
    let serie = s.windows(2).map(|w| (w[1].0.clone(), (w[0].1 - w[1].1).max(0.0))).collect();
    Some((serie, true, s[0].2.clone()))
}
pub fn credits(p: &Fournisseur, u: &Usage) -> Option<Vue> {
    let (serie, derive, unite) = credits_par_jour(p, u)?;
    let mut ops = entete(format!("Historique de crédits · {}", p.nom));
    let vals: Vec<f64> = serie.iter().map(|x| x.1).collect();
    let max = vals.iter().cloned().fold(0.0, f64::max);
    barres(&mut ops, &vals, max, r(PAD, 34.0, LARGEUR - 2.0 * PAD, 80.0), teinte(p));
    let total: f64 = vals.iter().sum();
    pied(&mut ops, 134.0, format!("Total ({} j) : {:.2} {unite}{}", vals.len(), total, if derive { " · dérivé des soldes" } else { "" }));
    Some(Vue { h: 150.0, ops, zones: vec![] })
}

/// Répartition par service (crédits par jour, empilés) : `credits_jour` seulement.
pub fn repartition_services(p: &Fournisseur, u: &Usage) -> Option<Vue> {
    let l = pour(&u.credits_jour, &p.id).filter(|l| !l.is_empty())?;
    let mut services: Vec<String> = vec![];
    for (_, s, _, _) in l {
        if !services.contains(s) {
            services.push(s.clone());
        }
    }
    let mut ops = entete(format!("Répartition d'utilisation · {}", p.nom));
    let mut y = 32.0;
    for s in &services {
        let tot: f64 = l.iter().filter(|x| &x.1 == s).map(|x| x.2).sum();
        ops.push(Op::Texte { x: PAD, y: y + 8.0, t: format!("{} · {:.2} {}", if s.is_empty() { "—" } else { s }, tot, l[0].3), taille: 11.0, poids: 0.0, coul: c(Base::Label), align: Align::G });
        let total: f64 = l.iter().map(|x| x.2).sum::<f64>().max(0.0001);
        ops.push(Op::Rect { r: r(PAD, y + 16.0, LARGEUR - 2.0 * PAD, 6.0), rayon: 3.0, coul: ca(Base::Label, 0.08) });
        ops.push(Op::Rect { r: r(PAD, y + 16.0, ((LARGEUR - 2.0 * PAD) * tot / total).max(2.0), 6.0), rayon: 3.0, coul: teinte(p) });
        y += 34.0;
    }
    Some(Vue { h: y + 8.0, ops, zones: vec![] })
}

/// Jetons par minute sur la dernière heure (mode « Live »). `id` = id du fournisseur ou « litellm » (total).
pub fn live(id: &str, nom: &str, u: &Usage) -> Option<Vue> {
    let pts = pour(&u.live, id).filter(|l| !l.is_empty())?;
    // Référence : le point le plus récent (l'API écarte déjà un relevé de plus de 5 min).
    let now = pts.iter().map(|p| p.0).max()?;
    let mut serie = vec![0.0; 60];
    for (t, j) in pts {
        let age = (now - t) / 60;
        if (0..60).contains(&age) {
            serie[59 - age as usize] += j;
        }
    }
    let max = serie.iter().cloned().fold(0.0, f64::max);
    let mut ops = entete(format!("Jetons / min · dernière heure · {nom}"));
    barres(&mut ops, &serie, max, r(PAD, 34.0, LARGEUR - 2.0 * PAD, 80.0), c(Base::Accent));
    pied(&mut ops, 134.0, format!("Pic : {} jetons/min · total {}", max.round() as i64, serie.iter().sum::<f64>().round() as i64));
    Some(Vue { h: 150.0, ops, zones: vec![] })
}

/// Tous les graphes disponibles pour un fournisseur, empilés.
pub fn tous(p: &Fournisseur, u: &Usage) -> Vec<Vue> {
    [live(&p.id, &p.nom, u), utilisation_plan(p, u), burndown(p, u), credits(p, u), repartition_services(p, u)].into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prov(id: &str) -> Fournisseur {
        Fournisseur { id: id.into(), nom: id.to_uppercase(), ..Default::default() }
    }
    fn usage() -> Usage {
        Usage {
            fenetres_jours: vec![("claude".into(), vec![("2026-12-03".into(), vec![("Weekly".into(), 40.0), ("Session".into(), 90.0)]), ("2026-12-04".into(), vec![("Weekly".into(), 81.0)])])],
            fenetres_points: vec![("claude".into(), vec![("Weekly".into(), 1000, 40.0), ("Weekly".into(), 2000, 81.0)])],
            soldes: vec![("mistral".into(), vec![("2026-12-02".into(), 20.0, "EUR".into()), ("2026-12-03".into(), 18.5, "EUR".into()), ("2026-12-04".into(), 19.0, "EUR".into())])],
            credits_jour: vec![("openrouter".into(), vec![("2026-12-03".into(), "gpt".into(), 1.5, "USD".into()), ("2026-12-03".into(), "claude".into(), 0.5, "USD".into()), ("2026-12-04".into(), "gpt".into(), 1.0, "USD".into())])],
            live: vec![("ovh".into(), vec![(10_000, 500.0), (10_000 - 120, 300.0), (10_000 - 7200, 999.0)])],
            ..Default::default()
        }
    }
    fn textes(v: &Vue) -> Vec<String> {
        v.ops.iter().filter_map(|o| if let Op::Texte { t, .. } = o { Some(t.clone()) } else { None }).collect()
    }
    fn rects(v: &Vue) -> usize {
        v.ops.iter().filter(|o| matches!(o, Op::Rect { .. })).count()
    }

    #[test]
    fn utilisation_du_plan_par_fenetre() {
        let v = utilisation_plan(&prov("claude"), &usage()).unwrap();
        let t = textes(&v);
        assert!(t.iter().any(|x| x == "Weekly · 81% max") && t.iter().any(|x| x == "Session · 90% max"), "{t:?}");
        assert_eq!(rects(&v), 3, "trois barres non nulles (Weekly ×2, Session ×1)");
        assert!(utilisation_plan(&prov("grok"), &usage()).is_none(), "fournisseur sans historique : pas de graphe");
    }
    #[test]
    fn quota_restant_dans_le_temps() {
        let v = burndown(&prov("claude"), &usage()).unwrap();
        assert!(textes(&v).iter().any(|x| x == "Weekly · 19% restant"), "dernier relevé : 100 − 81");
        assert_eq!(rects(&v), 2);
        assert!(burndown(&prov("grok"), &usage()).is_none());
    }
    #[test]
    fn credits_declares_ou_derives_des_soldes() {
        let u = usage();
        let (s, derive, unite) = credits_par_jour(&prov("openrouter"), &u).unwrap();
        assert_eq!((s, derive, unite.as_str()), (vec![("2026-12-03".to_string(), 2.0), ("2026-12-04".to_string(), 1.0)], false, "USD"), "services additionnés par jour");
        let (s, derive, unite) = credits_par_jour(&prov("mistral"), &u).unwrap();
        assert!(derive && unite == "EUR");
        assert_eq!(s, vec![("2026-12-03".to_string(), 1.5), ("2026-12-04".to_string(), 0.0)], "baisse du solde ; une hausse (recharge) ne compte pas");
        assert!(credits_par_jour(&prov("grok"), &u).is_none());
        assert!(textes(&credits(&prov("mistral"), &u).unwrap()).iter().any(|x| x.contains("dérivé des soldes")));
        assert!(!textes(&credits(&prov("openrouter"), &u).unwrap()).iter().any(|x| x.contains("dérivé")));
    }
    #[test]
    fn repartition_par_service() {
        let v = repartition_services(&prov("openrouter"), &usage()).unwrap();
        let t = textes(&v);
        assert!(t.iter().any(|x| x.starts_with("gpt · 2.50")) && t.iter().any(|x| x.starts_with("claude · 0.50")), "{t:?}");
        assert!(repartition_services(&prov("mistral"), &usage()).is_none(), "pas de service connu hors openrouter");
    }
    #[test]
    fn jetons_par_minute_sur_la_derniere_heure() {
        let v = live("ovh", "OVH", &usage()).unwrap();
        assert!(textes(&v).iter().any(|x| x.contains("Pic : 500") && x.contains("total 800")), "le point vieux de 2 h est ignoré : {:?}", textes(&v));
        assert_eq!(rects(&v), 2);
        assert!(live("grok", "Grok", &usage()).is_none());
        assert_eq!(tous(&prov("claude"), &usage()).len(), 2, "plan + burndown");
        assert_eq!(tous(&prov("openrouter"), &usage()).len(), 2, "crédits + services");
    }
}
