//! Chaque datagramme est chiffré et authentifié avec la clé du groupe :
//! sans la clé, on ne peut ni lire les positions ni en envoyer.
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    XChaCha20Poly1305, XNonce,
};

const NONCE: usize = 24;

#[derive(Clone)]
pub struct Coffre(XChaCha20Poly1305);

impl Coffre {
    pub fn depuis_hex(hex: &str) -> Result<Self, String> {
        let hex = hex.trim().as_bytes();
        if hex.len() != 64 || !hex.iter().all(u8::is_ascii_hexdigit) {
            return Err("la clé doit contenir 64 caractères hexadécimaux".into());
        }
        let mut cle = [0u8; 32];
        for (octet, paire) in cle.iter_mut().zip(hex.chunks(2)) {
            *octet = u8::from_str_radix(std::str::from_utf8(paire).unwrap(), 16).unwrap();
        }
        Ok(Self(XChaCha20Poly1305::new(&cle.into())))
    }

    pub fn fermer(&self, clair: &[u8]) -> Vec<u8> {
        let nonce: [u8; NONCE] = aleatoire();
        let mut sortie = nonce.to_vec();
        sortie.extend(
            self.0
                .encrypt(XNonce::from_slice(&nonce), clair)
                .expect("message trop long"),
        );
        sortie
    }

    pub fn ouvrir(&self, paquet: &[u8]) -> Option<Vec<u8>> {
        if paquet.len() <= NONCE {
            return None;
        }
        let (nonce, chiffre) = paquet.split_at(NONCE);
        self.0.decrypt(XNonce::from_slice(nonce), chiffre).ok()
    }
}

pub fn aleatoire<const N: usize>() -> [u8; N] {
    let mut octets = [0u8; N];
    getrandom::getrandom(&mut octets).expect("générateur aléatoire indisponible");
    octets
}

pub fn nouvelle_cle_hex() -> String {
    aleatoire::<32>().iter().map(|o| format!("{o:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour_et_mauvaise_cle() {
        let a = Coffre::depuis_hex(&nouvelle_cle_hex()).unwrap();
        let b = Coffre::depuis_hex(&nouvelle_cle_hex()).unwrap();
        let mut paquet = a.fermer(b"bonjour");
        assert_eq!(a.ouvrir(&paquet).unwrap(), b"bonjour");
        assert!(b.ouvrir(&paquet).is_none());
        *paquet.last_mut().unwrap() ^= 1;
        assert!(a.ouvrir(&paquet).is_none());
        assert!(a.ouvrir(&[0; 10]).is_none());
        assert!(Coffre::depuis_hex("abc").is_err());
    }
}
