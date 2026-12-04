//! Fuseaux horaires pour `?fuseau=<IANA>` : sans crate ni base tzdata dans l'image, une table fermée de
//! fuseaux courants avec leurs règles d'heure d'été (UE, États-Unis, Australie du sud-est) ou un décalage fixe.
//! Un nom hors table est refusé (400) : mieux qu'un décalage deviné.

use crate::usage::{jour_texte, ordinal};

#[derive(Clone, Copy)]
enum Regle {
    Fixe(i64),
    /// Règle UE : dernier dimanche de mars 01:00 UTC -> dernier dimanche d'octobre 01:00 UTC ; décalage standard.
    Ue(i64),
    /// Règle US : 2e dimanche de mars 02:00 local -> 1er dimanche de novembre 02:00 local.
    Us(i64),
    /// Hémisphère sud (Australie du sud-est) : 1er dimanche d'octobre 02:00 -> 1er dimanche d'avril 03:00 (heure d'été).
    Au(i64),
}

pub const DEFAUT: &str = "Europe/Brussels";

const TABLE: &[(&str, Regle)] = &[
    ("UTC", Regle::Fixe(0)), ("Etc/UTC", Regle::Fixe(0)), ("GMT", Regle::Fixe(0)),
    ("Europe/Brussels", Regle::Ue(3600)), ("Europe/Paris", Regle::Ue(3600)), ("Europe/Berlin", Regle::Ue(3600)),
    ("Europe/Amsterdam", Regle::Ue(3600)), ("Europe/Madrid", Regle::Ue(3600)), ("Europe/Rome", Regle::Ue(3600)),
    ("Europe/Zurich", Regle::Ue(3600)), ("Europe/Vienna", Regle::Ue(3600)), ("Europe/Luxembourg", Regle::Ue(3600)),
    ("Europe/Stockholm", Regle::Ue(3600)), ("Europe/Oslo", Regle::Ue(3600)), ("Europe/Copenhagen", Regle::Ue(3600)),
    ("Europe/Warsaw", Regle::Ue(3600)), ("Europe/Prague", Regle::Ue(3600)),
    ("Europe/London", Regle::Ue(0)), ("Europe/Dublin", Regle::Ue(0)), ("Europe/Lisbon", Regle::Ue(0)),
    ("Europe/Athens", Regle::Ue(7200)), ("Europe/Helsinki", Regle::Ue(7200)), ("Europe/Kyiv", Regle::Ue(7200)),
    ("Europe/Moscow", Regle::Fixe(10800)), ("Europe/Istanbul", Regle::Fixe(10800)),
    ("America/New_York", Regle::Us(-18000)), ("America/Toronto", Regle::Us(-18000)),
    ("America/Chicago", Regle::Us(-21600)), ("America/Denver", Regle::Us(-25200)),
    ("America/Los_Angeles", Regle::Us(-28800)), ("America/Vancouver", Regle::Us(-28800)),
    ("America/Phoenix", Regle::Fixe(-25200)), ("America/Sao_Paulo", Regle::Fixe(-10800)),
    ("America/Argentina/Buenos_Aires", Regle::Fixe(-10800)), ("America/Mexico_City", Regle::Fixe(-21600)),
    ("Asia/Tokyo", Regle::Fixe(32400)), ("Asia/Seoul", Regle::Fixe(32400)), ("Asia/Shanghai", Regle::Fixe(28800)),
    ("Asia/Hong_Kong", Regle::Fixe(28800)), ("Asia/Singapore", Regle::Fixe(28800)), ("Asia/Kolkata", Regle::Fixe(19800)),
    ("Asia/Dubai", Regle::Fixe(14400)), ("Asia/Bangkok", Regle::Fixe(25200)),
    ("Australia/Sydney", Regle::Au(36000)), ("Australia/Melbourne", Regle::Au(36000)), ("Australia/Brisbane", Regle::Fixe(36000)),
    ("Pacific/Auckland", Regle::Fixe(46800)), ("Africa/Johannesburg", Regle::Fixe(7200)), ("Africa/Cairo", Regle::Fixe(7200)),
];

/// Noms acceptés, pour le message du 400.
pub fn pris_en_charge() -> Vec<&'static str> {
    TABLE.iter().map(|x| x.0).collect()
}

pub fn valide(nom: &str) -> bool {
    TABLE.iter().any(|x| x.0 == nom)
}

/// n-ième dimanche (n >= 1) du mois, ou le dernier (n = 0), en numéro de jour.
fn dimanche(annee: i64, mois: i64, n: i64) -> i64 {
    if n == 0 {
        let fin = ordinal(&format!("{annee:04}-{mois:02}-31")).or_else(|| ordinal(&format!("{annee:04}-{mois:02}-30"))).unwrap_or(0);
        return fin - (fin + 4).rem_euclid(7); // 1970-01-01 = jeudi
    }
    let d1 = ordinal(&format!("{annee:04}-{mois:02}-01")).unwrap_or(0);
    let premier = d1 + (7 - (d1 + 4).rem_euclid(7)).rem_euclid(7);
    premier + 7 * (n - 1)
}

fn decalage(r: Regle, t: i64) -> i64 {
    let annee: i64 = jour_texte(t.div_euclid(86400))[..4].parse().unwrap_or(1970);
    match r {
        Regle::Fixe(o) => o,
        Regle::Ue(o) => {
            let debut = dimanche(annee, 3, 0) * 86400 + 3600;
            let fin = dimanche(annee, 10, 0) * 86400 + 3600;
            if t >= debut && t < fin { o + 3600 } else { o }
        }
        Regle::Us(o) => {
            let debut = dimanche(annee, 3, 2) * 86400 + 7200 - o;
            let fin = dimanche(annee, 11, 1) * 86400 + 7200 - (o + 3600);
            if t >= debut && t < fin { o + 3600 } else { o }
        }
        Regle::Au(o) => {
            let debut = dimanche(annee, 10, 1) * 86400 + 7200 - o;
            let fin = dimanche(annee, 4, 1) * 86400 + 7200 - o; // 03:00 heure d'été = 02:00 standard
            if t >= debut || t < fin { o + 3600 } else { o }
        }
    }
}

/// Jour calendaire (`YYYY-MM-DD`) de l'instant `t` (epoch s) dans le fuseau ; `None` si le fuseau est hors table.
pub fn jour_local(t: i64, nom: &str) -> Option<String> {
    let r = TABLE.iter().find(|x| x.0 == nom)?.1;
    Some(jour_texte((t + decalage(r, t)).div_euclid(86400)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(jour: &str, h: i64, m: i64) -> i64 {
        ordinal(jour).unwrap() * 86400 + h * 3600 + m * 60
    }

    #[test]
    fn los_angeles_bascule_de_jour_par_rapport_a_bruxelles() {
        // 2026-12-05 03:00 UTC+1 = 02:00 UTC = 2026-12-04 18:00 PST : Bruxelles a changé de jour, Los Angeles pas.
        let x = t("2026-12-05", 2, 0);
        assert_eq!(jour_local(x, "Europe/Brussels").unwrap(), "2026-12-05");
        assert_eq!(jour_local(x, "America/Los_Angeles").unwrap(), "2026-12-04");
        // 08:00 UTC = 00:00 PST : Los Angeles rattrape.
        assert_eq!(jour_local(t("2026-12-05", 8, 0), "America/Los_Angeles").unwrap(), "2026-12-05");
        assert_eq!(jour_local(t("2026-12-05", 7, 59), "America/Los_Angeles").unwrap(), "2026-12-04");
    }

    #[test]
    fn heure_d_ete_us_et_ue_n_ont_pas_les_memes_dates() {
        // 2026-03-15 : les États-Unis sont déjà en heure d'été (depuis le 8 mars), l'UE pas encore (29 mars).
        let x = t("2026-03-15", 7, 30); // 00:30 PDT, 08:30 CET
        assert_eq!(jour_local(x, "America/Los_Angeles").unwrap(), "2026-03-15");
        assert_eq!(jour_local(t("2026-03-15", 6, 59), "America/Los_Angeles").unwrap(), "2026-03-14", "PDT : minuit à 07:00 UTC");
        assert_eq!(jour_local(t("2026-07-01", 22, 30), "Europe/Brussels").unwrap(), "2026-07-02");
        assert_eq!(jour_local(t("2026-07-01", 21, 0), "Europe/Brussels").unwrap(), "2026-07-01");
        assert_eq!(jour_local(t("2026-07-01", 15, 0), "Australia/Sydney").unwrap(), "2026-07-02", "hiver austral +10");
        assert_eq!(jour_local(t("2026-12-31", 14, 0), "Australia/Sydney").unwrap(), "2027-01-01", "été austral +11");
    }

    #[test]
    fn fuseau_inconnu_refuse() {
        assert!(!valide("Mars/Olympus"));
        assert!(jour_local(0, "Mars/Olympus").is_none());
        assert!(valide(DEFAUT));
    }
}
