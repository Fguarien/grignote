//! scrypt (RFC 7914) écrit à la main sur le PBKDF2-HMAC-SHA256 de `ring` : c'est le hash de la
//! porte de secours d'`oidc_gate` (format `scrypt:<n>:<r>:<p>:<sel b64url>:<clé b64url>`, fabriqué
//! par `hashlib.scrypt` de Python, voir docs/break-glass.md). Vérifié contre les vecteurs
//! de la RFC et contre une sortie de `hashlib.scrypt` (tests en bas).

use std::num::NonZeroU32;

fn pbkdf2(mot: &[u8], sel: &[u8], sortie: &mut [u8]) {
    ring::pbkdf2::derive(ring::pbkdf2::PBKDF2_HMAC_SHA256, NonZeroU32::new(1).unwrap(), sel, mot, sortie);
}

fn salsa20_8(b: &mut [u32; 16]) {
    let mut x = *b;
    macro_rules! q {
        ($a:expr, $b:expr, $c:expr, $r:expr) => {
            x[$a] ^= x[$b].wrapping_add(x[$c]).rotate_left($r);
        };
    }
    for _ in 0..4 {
        q!(4, 0, 12, 7); q!(8, 4, 0, 9); q!(12, 8, 4, 13); q!(0, 12, 8, 18);
        q!(9, 5, 1, 7); q!(13, 9, 5, 9); q!(1, 13, 9, 13); q!(5, 1, 13, 18);
        q!(14, 10, 6, 7); q!(2, 14, 10, 9); q!(6, 2, 14, 13); q!(10, 6, 2, 18);
        q!(3, 15, 11, 7); q!(7, 3, 15, 9); q!(11, 7, 3, 13); q!(15, 11, 7, 18);
        q!(1, 0, 3, 7); q!(2, 1, 0, 9); q!(3, 2, 1, 13); q!(0, 3, 2, 18);
        q!(6, 5, 4, 7); q!(7, 6, 5, 9); q!(4, 7, 6, 13); q!(5, 4, 7, 18);
        q!(11, 10, 9, 7); q!(8, 11, 10, 9); q!(9, 8, 11, 13); q!(10, 9, 8, 18);
        q!(12, 15, 14, 7); q!(13, 12, 15, 9); q!(14, 13, 12, 13); q!(15, 14, 13, 18);
    }
    for i in 0..16 {
        b[i] = b[i].wrapping_add(x[i]);
    }
}

/// BlockMix de la RFC : `b` fait 32·r mots ; `y` est un tampon de même taille.
fn block_mix(b: &mut [u32], y: &mut [u32], r: usize) {
    let mut x = [0u32; 16];
    x.copy_from_slice(&b[(2 * r - 1) * 16..2 * r * 16]);
    for i in 0..2 * r {
        for k in 0..16 {
            x[k] ^= b[i * 16 + k];
        }
        salsa20_8(&mut x);
        // Y0, Y2, … d'abord, puis Y1, Y3, …
        let dest = if i % 2 == 0 { i / 2 } else { r + i / 2 };
        y[dest * 16..dest * 16 + 16].copy_from_slice(&x);
    }
    b.copy_from_slice(y);
}

#[allow(clippy::chunks_exact_to_as_chunks)]
fn ro_mix(bloc: &mut [u8], n: usize, r: usize) {
    let mots = 32 * r;
    let mut x: Vec<u32> = bloc.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let mut y = vec![0u32; mots];
    let mut v = vec![0u32; mots * n];
    for i in 0..n {
        v[i * mots..(i + 1) * mots].copy_from_slice(&x);
        block_mix(&mut x, &mut y, r);
    }
    for _ in 0..n {
        let j = (x[(2 * r - 1) * 16] as usize) & (n - 1);
        for k in 0..mots {
            x[k] ^= v[j * mots + k];
        }
        block_mix(&mut x, &mut y, r);
    }
    for (c, m) in bloc.chunks_exact_mut(4).zip(x.iter()) {
        c.copy_from_slice(&m.to_le_bytes());
    }
}

/// Paramètres refusés plutôt que subis : n puissance de 2 > 1, mémoire bornée à 64 Mio
/// (le `maxmem=2**26` de l'appel Python), r et p raisonnables.
pub fn scrypt(mot: &[u8], sel: &[u8], n: usize, r: usize, p: usize, longueur: usize) -> Result<Vec<u8>, String> {
    if n < 2 || !n.is_power_of_two() || r == 0 || p == 0 || r > 64 || p > 16 || longueur == 0 || longueur > 128 {
        return Err("paramètres scrypt hors bornes".into());
    }
    if 128usize.saturating_mul(r).saturating_mul(n) > 1 << 26 {
        return Err("scrypt : mémoire demandée au-delà de 64 Mio".into());
    }
    let taille = 128 * r;
    let mut b = vec![0u8; p * taille];
    pbkdf2(mot, sel, &mut b);
    for bloc in b.chunks_exact_mut(taille) {
        ro_mix(bloc, n, r);
    }
    let mut cle = vec![0u8; longueur];
    pbkdf2(mot, &b, &mut cle);
    Ok(cle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn vecteurs_rfc7914() {
        assert_eq!(
            hex(&scrypt(b"", b"", 16, 1, 1, 64).unwrap()),
            "77d6576238657b203b19ca42c18a0497f16b4844e3074ae8dfdffa3fede21442fcd0069ded0948f8326a753a0fc81f17e8d3e0fb2e0d3628cf35e20c38d18906"
        );
        assert_eq!(
            hex(&scrypt(b"password", b"NaCl", 1024, 8, 16, 64).unwrap()),
            "fdbabe1c9d3472007856e7190d01e9fe7c6ad7cbc8237830e77376634b3731622eaf30d92e22a3886ff109279d9830dac727afb94a83ee6d8360cbdfa2cc0640"
        );
    }

    /// Mêmes paramètres que `make_breakglass_hash` (n=2**15, r=8, p=1, 32 octets) :
    /// sortie de `hashlib.scrypt("secours-é".encode(), salt=b"0123456789abcdef", …)`.
    #[test]
    fn identique_a_hashlib() {
        assert_eq!(
            hex(&scrypt("secours-é".as_bytes(), b"0123456789abcdef", 1 << 15, 8, 1, 32).unwrap()),
            "f324270c66d24342b851b37affafd6e49c453b3239a1b75f2125c343af9d93cf"
        );
    }

    #[test]
    fn bornes() {
        assert!(scrypt(b"x", b"y", 3, 8, 1, 32).is_err());
        assert!(scrypt(b"x", b"y", 1 << 20, 8, 1, 32).is_err());
    }
}
