//! Relais : reçoit la position de chaque pilote et la transmet aux autres.
mod carte;
mod meteo;
mod notam;
mod plan;
mod plaques;
mod vents;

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
const PROCEDURES_VALABLES: Duration = Duration::from_secs(3600);
/// Un plan oublié ne doit pas arriver dans le simulateur le lendemain.
const ENVOI_VALABLE: Duration = Duration::from_secs(6 * 3600);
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
    /// Pour un simulateur qui sait charger les plans : le dernier reçu et ce qu'il en a fait.
    plan: Option<(u64, String)>,
}

/// Plan de vol envoyé aux simulateurs.
struct Envoi {
    numero: u64,
    points: String,
    quand: Instant,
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
    envoi: Option<Envoi>,
    procedures: HashMap<String, Procedures>,
}

/// Pistes, SID et STAR d'un aérodrome, données par un simulateur du groupe et gardées en mémoire seulement.
struct Procedures {
    demande: Instant,
    /// Par simulateur : leurs données peuvent différer, on ne mélange pas les morceaux.
    parties: HashMap<u64, Vec<Option<String>>>,
}

impl Procedures {
    fn texte(&self) -> Option<String> {
        self.parties.values().filter_map(|p| p.iter().cloned().collect::<Option<String>>()).max_by_key(String::len)
    }
}

impl Relais {
    fn nouveau(coffre: Coffre) -> Relais {
        Relais { coffre, pilotes: HashMap::new(), numero: 0, envoi: None, procedures: HashMap::new() }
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
                            plan: None,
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
            Message::DemandePlan { session, connu, bilan } => {
                let Some(p) = self.pilotes.get_mut(session) else { return vec![] };
                p.plan = Some((*connu, bilan.clone()));
                let plan = self.envoi.as_ref().filter(|e| e.numero != *connu).map(|e| Message::Plan {
                    session: *session,
                    numero: e.numero,
                    points: e.points.clone(),
                });
                let voulues = self.procedures.iter().filter(|(_, p)| p.texte().is_none()).map(|(terrain, _)| {
                    Message::DemandeProcedures { session: *session, terrain: terrain.clone() }
                });
                return plan.into_iter().chain(voulues).map(|m| (de, self.coffre.fermer(&m.coder()))).collect();
            }
            Message::Procedures { session, terrain, partie, total, texte } => {
                let connu = self.pilotes.contains_key(session) && partie < total;
                if let Some(p) = self.procedures.get_mut(terrain).filter(|_| connu) {
                    let parties = p.parties.entry(*session).or_default();
                    parties.resize(*total as usize, None);
                    parties[*partie as usize] = Some(texte.clone());
                }
                return vec![];
            }
            Message::Accuse { .. } | Message::Plan { .. } | Message::DemandeProcedures { .. } => return vec![],
        };
        for (id, p) in &self.pilotes {
            if *id != session {
                sorties.push((p.adresse, paquet.to_vec()));
            }
        }
        sorties
    }

    fn purger(&mut self, t: Instant) {
        self.procedures.retain(|_, p| {
            t.duration_since(p.demande) < if p.texte().is_some() { PROCEDURES_VALABLES } else { ABSENCE }
        });
        self.envoi.take_if(|e| t.duration_since(e.quand) > ENVOI_VALABLE);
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
    carte::servir(port, carte::Site { relais: relais.clone(), plaques, meteo: meteo::Meteo::default(), notam: notam::Notam::default(), vents: vents::Vents::default() });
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
        let demande = |session, connu, bilan: &str| {
            coffre.fermer(&Message::DemandePlan { session, connu, bilan: bilan.into() }.coder())
        };
        assert!(r.traiter(&demande(2, 0, ""), b, t).is_empty()); // rien à envoyer
        r.envoi = Some(Envoi { numero: 9, points: "1 2 LFMP".into(), quand: t });
        let sorties = r.traiter(&demande(2, 0, ""), b, t);
        assert_eq!(sorties[0].0, b);
        assert_eq!(
            Message::decoder(&coffre.ouvrir(&sorties[0].1).unwrap()),
            Some(Message::Plan { session: 2, numero: 9, points: "1 2 LFMP".into() })
        );
        assert!(r.traiter(&demande(2, 9, "fait"), b, t).is_empty()); // déjà reçu
        assert_eq!(r.pilotes[&2].plan, Some((9, "fait".into())));
        assert!(r.traiter(&demande(5, 0, ""), b, t).is_empty()); // session inconnue
        r.procedures.insert("LFMP".into(), Procedures { demande: t, parties: HashMap::new() });
        let sorties = r.traiter(&demande(2, 9, "fait"), b, t);
        assert_eq!(
            Message::decoder(&coffre.ouvrir(&sorties[0].1).unwrap()),
            Some(Message::DemandeProcedures { session: 2, terrain: "LFMP".into() })
        );
        for (partie, texte) in [(1, "33\n"), (0, "P 15,")] {
            assert_eq!(r.procedures["LFMP"].texte(), None);
            let m = Message::Procedures { session: 2, terrain: "LFMP".into(), partie, total: 2, texte: texte.into() };
            assert!(r.traiter(&coffre.fermer(&m.coder()), b, t).is_empty());
        }
        assert_eq!(r.procedures["LFMP"].texte().unwrap(), "P 15,33\n");
        assert!(r.traiter(&demande(2, 9, "fait"), b, t).is_empty());
        let depart = coffre.fermer(&Message::Depart { session: 2, seq: 2 }.coder());
        assert_eq!(r.traiter(&depart, b, t)[0].0, a);
        r.purger(t + ABSENCE);
        assert!(r.pilotes.is_empty() && r.envoi.is_some());
        r.purger(t + ENVOI_VALABLE * 2);
        assert!(r.envoi.is_none());
    }
}
