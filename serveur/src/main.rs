//! Relais : reçoit la position de chaque pilote et la transmet aux autres.
use commun::{
    crypto::{nouvelle_cle_hex, Coffre},
    protocole::Message,
    PORT_DEFAUT,
};
use std::{
    collections::HashMap,
    io::Write,
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

const PILOTES_MAX: usize = 16;
const ABSENCE: Duration = Duration::from_secs(10);

struct Pilote {
    adresse: SocketAddr,
    seq: u32,
    vu: Instant,
    indicatif: String,
}

struct Relais {
    coffre: Coffre,
    pilotes: HashMap<u64, Pilote>,
}

impl Relais {
    /// Traite un datagramme et renvoie ceux à émettre.
    fn traiter(&mut self, paquet: &[u8], de: SocketAddr, t: Instant) -> Vec<(SocketAddr, Vec<u8>)> {
        let Some(message) = self.coffre.ouvrir(paquet).and_then(|c| Message::decoder(&c)) else {
            return vec![];
        };
        let mut sorties = vec![];
        let session = match &message {
            Message::Etat { session, seq, t_ms, etat } => {
                let complet = self.pilotes.len() >= PILOTES_MAX;
                match self.pilotes.get_mut(session) {
                    // Doublon ou paquet arrivé en retard.
                    Some(p) if *seq <= p.seq => return vec![],
                    Some(p) => {
                        p.adresse = de;
                        p.seq = *seq;
                        p.vu = t;
                    }
                    None if complet => return vec![],
                    None => {
                        println!("+ {} ({}) depuis {de}", etat.indicatif, etat.type_avion);
                        self.pilotes.insert(
                            *session,
                            Pilote { adresse: de, seq: *seq, vu: t, indicatif: etat.indicatif.clone() },
                        );
                    }
                }
                let accuse = Message::Accuse {
                    session: *session,
                    t_ms: *t_ms,
                    pilotes: self.pilotes.len() as u8,
                };
                sorties.push((de, self.coffre.fermer(&accuse.coder())));
                *session
            }
            Message::Depart { session, seq } => {
                match self.pilotes.get(session) {
                    Some(p) if *seq > p.seq => println!("- {} est parti", p.indicatif),
                    _ => return vec![],
                }
                self.pilotes.remove(session);
                *session
            }
            Message::Accuse { .. } => return vec![],
        };
        for (id, p) in &self.pilotes {
            if *id != session {
                sorties.push((p.adresse, paquet.to_vec()));
            }
        }
        sorties
    }

    fn purger(&mut self, t: Instant) {
        self.pilotes.retain(|_, p| {
            let present = t.duration_since(p.vu) < ABSENCE;
            if !present {
                println!("- {} ne répond plus", p.indicatif);
            }
            present
        });
    }
}

fn lire_ou_creer_cle(chemin: &str) -> Result<String, String> {
    match std::fs::read_to_string(chemin) {
        Ok(cle) => Ok(cle.trim().to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let cle = nouvelle_cle_hex();
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            options
                .open(chemin)
                .and_then(|mut f| writeln!(f, "{cle}"))
                .map_err(|e| format!("{chemin} : {e}"))?;
            println!("Nouvelle clé créée dans {chemin}");
            Ok(cle)
        }
        Err(e) => Err(format!("{chemin} : {e}")),
    }
}

fn lancer() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let chemin = args.next().unwrap_or_else(|| "cle.txt".into());
    let port = match args.next() {
        Some(p) => p.parse().map_err(|_| format!("port invalide : {p}"))?,
        None => PORT_DEFAUT,
    };
    let coffre = Coffre::depuis_hex(&lire_ou_creer_cle(&chemin)?)?;
    let prise = UdpSocket::bind(("0.0.0.0", port)).map_err(|e| format!("port {port} : {e}"))?;
    prise.set_read_timeout(Some(Duration::from_secs(1))).map_err(|e| e.to_string())?;
    println!("Serveur prêt sur le port UDP {port}");

    let mut relais = Relais { coffre, pilotes: HashMap::new() };
    let mut tampon = [0u8; 1500];
    let mut purge = Instant::now();
    loop {
        if let Ok((n, de)) = prise.recv_from(&mut tampon) {
            for (vers, paquet) in relais.traiter(&tampon[..n], de, Instant::now()) {
                let _ = prise.send_to(&paquet, vers);
            }
        }
        if purge.elapsed() > Duration::from_secs(1) {
            purge = Instant::now();
            relais.purger(purge);
        }
    }
}

fn main() {
    if let Err(e) = lancer() {
        eprintln!("Erreur : {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use commun::protocole::Etat;

    #[test]
    fn relaie_aux_autres_seulement() {
        let coffre = Coffre::depuis_hex(&nouvelle_cle_hex()).unwrap();
        let mut r = Relais { coffre: coffre.clone(), pilotes: HashMap::new() };
        let t = Instant::now();
        let (a, b): (SocketAddr, SocketAddr) =
            ("10.0.0.1:1".parse().unwrap(), "10.0.0.2:2".parse().unwrap());
        let etat = |session, seq| {
            coffre.fermer(&Message::Etat { session, seq, t_ms: 0, etat: Etat::default() }.coder())
        };
        assert_eq!(r.traiter(&etat(1, 1), a, t).len(), 1); // accusé seul
        let sorties = r.traiter(&etat(2, 1), b, t);
        assert_eq!(sorties.iter().map(|s| s.0).collect::<Vec<_>>(), [b, a]);
        assert!(r.traiter(&etat(2, 1), b, t).is_empty()); // rejeu
        let autre = Coffre::depuis_hex(&nouvelle_cle_hex()).unwrap();
        assert!(r.traiter(&autre.fermer(b"x"), b, t).is_empty()); // mauvaise clé
        let depart = coffre.fermer(&Message::Depart { session: 2, seq: 2 }.coder());
        assert_eq!(r.traiter(&depart, b, t)[0].0, a);
        r.purger(t + ABSENCE);
        assert!(r.pilotes.is_empty());
    }
}
