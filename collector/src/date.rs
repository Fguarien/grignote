//! Dates civiles sans dépendance (algorithmes de Howard Hinnant, domaine public).
//! Les jours sont des jours UTC : le collecteur ne connaît pas de fuseau.

use std::time::{SystemTime, UNIX_EPOCH};

/// Nombre de jours depuis 1970-01-01.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Jour(pub i64);

impl Jour {
    pub fn de_ymd(a: i64, m: i64, j: i64) -> Jour {
        let a = if m <= 2 { a - 1 } else { a };
        let era = a.div_euclid(400);
        let yoe = a - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + j - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Jour(era * 146_097 + doe - 719_468)
    }

    pub fn ymd(self) -> (i64, i64, i64) {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        (if m <= 2 { y + 1 } else { y }, m, d)
    }

    pub fn iso(self) -> String {
        let (a, m, j) = self.ymd();
        format!("{a:04}-{m:02}-{j:02}")
    }

    /// Lit les 10 premiers caractères (`AAAA-MM-JJ`) d'une date ou d'un horodatage ISO 8601.
    pub fn lire(s: &str) -> Option<Jour> {
        let d = s.get(..10)?;
        let mut p = d.split('-');
        let a = p.next()?.parse::<i64>().ok()?;
        let m = p.next()?.parse::<i64>().ok()?;
        let j = p.next()?.parse::<i64>().ok()?;
        if p.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&j) {
            return None;
        }
        Some(Jour::de_ymd(a, m, j))
    }

    pub fn plus(self, n: i64) -> Jour {
        Jour(self.0 + n)
    }

    pub fn debut_de_mois(self) -> Jour {
        let (a, m, _) = self.ymd();
        Jour::de_ymd(a, m, 1)
    }
}

/// `AAAA-MM-JJTHH:MM:SSZ` pour un nombre de secondes depuis l'époque Unix.
pub fn iso_secondes(s: i64) -> String {
    let j = Jour(s.div_euclid(86_400));
    let r = s.rem_euclid(86_400);
    format!("{}T{:02}:{:02}:{:02}Z", j.iso(), r / 3600, (r % 3600) / 60, r % 60)
}

/// Le jour courant (UTC) et l'horodatage ISO de l'instant.
pub fn maintenant() -> (Jour, String) {
    let s = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    (Jour(s.div_euclid(86_400)), iso_secondes(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoque_et_dates_connues() {
        assert_eq!(Jour::de_ymd(1970, 1, 1), Jour(0));
        assert_eq!(Jour::de_ymd(2000, 3, 1), Jour(11_017));
        assert_eq!(Jour(0).iso(), "1970-01-01");
        assert_eq!(iso_secondes(86_400 + 3_661), "1970-01-02T01:01:01Z");
    }

    #[test]
    fn aller_retour_sur_dix_ans() {
        let debut = Jour::de_ymd(2020, 1, 1).0;
        for n in 0..3660 {
            let j = Jour(debut + n);
            let (a, m, d) = j.ymd();
            assert_eq!(Jour::de_ymd(a, m, d), j);
            assert_eq!(Jour::lire(&j.iso()), Some(j));
        }
        assert_eq!(Jour::lire("2024-02-29T10:00:00Z").map(|j| j.iso()).as_deref(), Some("2024-02-29"));
    }

    #[test]
    fn lecture_refuse_le_bruit() {
        assert_eq!(Jour::lire("hier"), None);
        assert_eq!(Jour::lire("2026-13-01"), None);
        assert_eq!(Jour::lire("2026-12"), None);
    }

    #[test]
    fn debut_de_mois_et_arithmetique() {
        let j = Jour::de_ymd(2026, 12, 5);
        assert_eq!(j.debut_de_mois().iso(), "2026-12-01");
        assert_eq!(j.plus(-5).iso(), "2026-11-30");
        assert_eq!(j.plus(27).iso(), "2027-01-01");
    }
}
