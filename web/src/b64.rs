//! Base64 écrit à la main (RFC 4648) : alphabet standard avec bourrage (en-tête Basic) et
//! alphabet URL sans bourrage (cookie, PKCE, JWT). Le décodeur accepte les deux alphabets et
//! ignore le bourrage, comme `base64.urlsafe_b64decode(s + "=" * …)` côté Python.

const STD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn encoder(d: &[u8], t: &[u8; 64], bourrage: bool) -> String {
    let mut s = String::with_capacity(d.len().div_ceil(3) * 4);
    for bloc in d.chunks(3) {
        let b = [bloc[0], *bloc.get(1).unwrap_or(&0), *bloc.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let utiles = bloc.len() + 1;
        for i in 0..4 {
            if i < utiles {
                s.push(t[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else if bourrage {
                s.push('=');
            }
        }
    }
    s
}

pub fn std(d: &[u8]) -> String {
    encoder(d, STD, true)
}

pub fn url(d: &[u8]) -> String {
    encoder(d, URL, false)
}

fn valeur(c: u8) -> Option<u32> {
    Some(match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' | b'-' => 62,
        b'/' | b'_' => 63,
        _ => return None,
    } as u32)
}

pub fn decoder(s: &str) -> Option<Vec<u8>> {
    let s = s.trim_end_matches('=');
    let mut sortie = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for c in s.bytes() {
        acc = (acc << 6) | valeur(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            sortie.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    // 6 bits restants = un caractère de trop : entrée tronquée, refusée.
    if bits >= 6 {
        return None;
    }
    Some(sortie)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vecteurs_rfc4648() {
        for (clair, attendu) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(std(clair.as_bytes()), attendu);
            assert_eq!(decoder(attendu).unwrap(), clair.as_bytes());
            assert_eq!(url(clair.as_bytes()), attendu.trim_end_matches('='));
        }
        assert_eq!(url(&[0xfb, 0xff]), "-_8");
        assert_eq!(decoder("-_8").unwrap(), vec![0xfb, 0xff]);
        assert!(decoder("a").is_none());
        assert!(decoder("a*b=").is_none());
    }
}
