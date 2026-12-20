//! Relais : reçoit la position de chaque pilote et la transmet aux autres.
mod carte;
mod meteo;
mod notam;
mod plan;
mod plaques;

use commun::{
    crypto::{nouvelle_cle_hex, Coffre},
    protocole::{Etat, Message},
    suivi::decalage_m,
    PORT_DEFAUT,
};
use std::{
    collections::{HashMap, VecDeque},
    io::Write,
    net::{SocketAddr, UdpSocket},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const PILOTES_MAX: usize = 16;
const ABSENCE: Duration = Duration::from_secs(10);
const PAS_TRACE_M: f64 = 150.0;
const SAUT_M: f64 = 10_000.0;
const TRACE_MAX: usize = 3000;

struct Pilote {
    adresse: SocketAddr,
    seq: u32,
    vu: Instant,
    /// Identifiant affiché sur la carte, sans lien avec la session.
    numero: u32,
    etat: Etat,
    /// Chemin parcouru, pour la carte.
    trace: VecDeque<(f64, f64)>,
}

impl Pilote {
    fn suivre(&mut self, etat: &Etat) {
        let ici = (etat.lat, etat.lon);
        let parcouru = self.trace.back().map_or(f64::INFINITY, |d| {
            let (n, e) = decalage_m(*d, ici);
            n.hypot(e)
        });
        // Un nouveau vol commence ailleurs : on efface l'ancien chemin.
        if parcouru > SAUT_M {
            self.trace.clear();
        }
        if parcouru > PAS_TRACE_M {
            if self.trace.len() >= TRACE_MAX {
                self.trace.pop_front();
            }
            self.trace.push_back(ici);
        }
        self.etat = etat.clone();
    }
}

struct Relais {
    coffre: Coffre,
    pilotes: HashMap<u64, Pilote>,
    numero: u32,
}

impl Relais {
    fn nouveau(coffre: Coffre) -> Relais {
        Relais { coffre, pilotes: HashMap::new(), numero: 0 }
    }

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
                        p.suivre(etat);
                    }
                    None if complet => return vec![],
                    None => {
                        println!("+ {} ({}) depuis {de}", etat.indicatif, etat.type_avion);
                        self.numero += 1;
                        let mut p = Pilote {
                            adresse: de,
                            seq: *seq,
                            vu: t,
                            numero: self.numero,
                            etat: Etat::default(),
                            trace: VecDeque::new(),
                        };
                        p.suivre(etat);
                        self.pilotes.insert(*session, p);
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
                    Some(p) if *seq > p.seq => println!("- {} est parti", p.etat.indicatif),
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
                println!("- {} ne répond plus", p.etat.indicatif);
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

    let relais = Arc::new(Mutex::new(Relais::nouveau(coffre)));
    let donnees = std::path::Path::new(&chemin).parent().unwrap_or(std::path::Path::new(""));
    let plaques = plaques::Plaques::ouvrir(donnees)
        .map_err(|e| eprintln!("Cartes d'aéroport indisponibles : {e}"))
        .ok();
    if let Some(p) = &plaques {
        println!("Code de la carte (cartes d'aéroport et plan de vol) : {}", p.code());
    }
    carte::servir(port, carte::Site { relais: relais.clone(), plaques, meteo: meteo::Meteo::default(), notam: notam::Notam::default() });
    let mut tampon = [0u8; 1500];
    let mut purge = Instant::now();
    loop {
        if let Ok((n, de)) = prise.recv_from(&mut tampon) {
            let sorties = relais.lock().unwrap().traiter(&tampon[..n], de, Instant::now());
            for (vers, paquet) in sorties {
                let _ = prise.send_to(&paquet, vers);
            }
        }
        if purge.elapsed() > Duration::from_secs(1) {
            purge = Instant::now();
            relais.lock().unwrap().purger(purge);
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

    #[test]
    fn relaie_aux_autres_seulement() {
        let coffre = Coffre::depuis_hex(&nouvelle_cle_hex()).unwrap();
        let mut r = Relais::nouveau(coffre.clone());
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
