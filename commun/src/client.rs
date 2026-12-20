//! Connexion au serveur, dans un fil séparé pour ne jamais bloquer le simulateur.
use crate::{
    crypto::{aleatoire, Coffre},
    protocole::{Etat, Message, LONG_MAX},
    suivi::Suivi,
};
use std::{
    collections::HashMap,
    net::{ToSocketAddrs, UdpSocket},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const PERIODE: Duration = Duration::from_millis(50);
const ABSENCE_S: f64 = 8.0;
const PERIODE_PLAN: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Partage {
    local: Option<Etat>,
    distants: HashMap<u64, Suivi>,
    dernier_accuse: Option<f64>,
    latence_ms: f64,
    erreur: Option<String>,
    plans: Option<Plans>,
}

/// Réception des plans de vol, pour un simulateur qui sait les charger.
#[derive(Default)]
struct Plans {
    connu: u64,
    bilan: String,
    nouveau: Option<String>,
    /// Aérodromes dont le groupe veut les procédures, puis les réponses à envoyer.
    terrains: Vec<String>,
    reponses: Vec<(String, String)>,
}

pub struct Client {
    partage: Arc<Mutex<Partage>>,
    arret: Arc<AtomicBool>,
    fil: Option<JoinHandle<()>>,
    debut: Instant,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Liaison {
    Connexion,
    /// Latence aller-retour avec le serveur, en millisecondes.
    Etablie(u32),
    Erreur(String),
}

impl Client {
    /// `serveur` s'écrit `hote` ou `hote:port`.
    pub fn connecter(serveur: &str, cle: &str) -> Result<Client, String> {
        let coffre = Coffre::depuis_hex(cle)?;
        let adresse = if serveur.contains(':') {
            serveur.to_string()
        } else {
            format!("{serveur}:{}", crate::PORT_DEFAUT)
        };
        let partage = Arc::new(Mutex::new(Partage::default()));
        let arret = Arc::new(AtomicBool::new(false));
        let debut = Instant::now();
        let (p, a) = (partage.clone(), arret.clone());
        let fil = std::thread::spawn(move || {
            while !a.load(Ordering::Relaxed) {
                if let Err(e) = boucle(&adresse, &coffre, &p, &a, debut) {
                    p.lock().unwrap().erreur = Some(format!("{adresse} : {e}"));
                    // Nouvel essai après 3 s, tout en restant réactif à l'arrêt.
                    for _ in 0..30 {
                        if a.load(Ordering::Relaxed) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        });
        Ok(Client { partage, arret, fil: Some(fil), debut })
    }

    pub fn publier(&self, etat: Etat) {
        self.partage.lock().unwrap().local = Some(etat);
    }

    /// Cesse d'envoyer une position, par exemple dans les menus du simulateur.
    pub fn suspendre(&self) {
        self.partage.lock().unwrap().local = None;
    }

    /// Demande aussi au serveur les plans de vol envoyés par le groupe.
    pub fn recevoir_plans(&self) {
        self.partage.lock().unwrap().plans.get_or_insert_default();
    }

    /// Plan de vol arrivé depuis le dernier appel.
    pub fn plan(&self) -> Option<String> {
        self.partage.lock().unwrap().plans.as_mut()?.nouveau.take()
    }

    /// Aérodrome dont le groupe veut les pistes, SID et STAR.
    pub fn procedures_voulues(&self) -> Option<String> {
        self.partage.lock().unwrap().plans.as_mut()?.terrains.pop()
    }

    pub fn donner_procedures(&self, terrain: &str, texte: String) {
        if let Some(p) = self.partage.lock().unwrap().plans.as_mut() {
            p.reponses.push((terrain.into(), texte));
        }
    }

    /// Dit au groupe ce que le dernier plan est devenu.
    pub fn rendre_compte(&self, bilan: &str) {
        if let Some(p) = self.partage.lock().unwrap().plans.as_mut() {
            let mut fin = bilan.len().min(LONG_MAX);
            while !bilan.is_char_boundary(fin) {
                fin -= 1;
            }
            p.bilan = bilan[..fin].to_string();
        }
    }

    /// Position actuelle estimée de chaque autre pilote.
    pub fn distants(&self) -> Vec<(u64, Etat)> {
        let t = self.debut.elapsed().as_secs_f64();
        let mut p = self.partage.lock().unwrap();
        p.distants.retain(|_, s| t - s.recu_a() < ABSENCE_S);
        let mut v: Vec<_> = p.distants.iter().map(|(id, s)| (*id, s.position(t))).collect();
        v.sort_by_key(|(id, _)| *id);
        v
    }

    pub fn liaison(&self) -> Liaison {
        let t = self.debut.elapsed().as_secs_f64();
        let p = self.partage.lock().unwrap();
        match (&p.dernier_accuse, &p.erreur) {
            (Some(a), _) if t - a < 3.0 => Liaison::Etablie(p.latence_ms.round() as u32),
            (_, Some(e)) => Liaison::Erreur(e.clone()),
            _ => Liaison::Connexion,
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.arret.store(true, Ordering::Relaxed);
        // Une résolution DNS peut durer : on n'attend que si le fil se termine vite.
        let fin = Instant::now() + Duration::from_millis(300);
        if let Some(fil) = self.fil.take() {
            while !fil.is_finished() && Instant::now() < fin {
                std::thread::sleep(Duration::from_millis(5));
            }
            if fil.is_finished() {
                let _ = fil.join();
            }
        }
    }
}

fn boucle(
    adresse: &str,
    coffre: &Coffre,
    partage: &Mutex<Partage>,
    arret: &AtomicBool,
    debut: Instant,
) -> std::io::Result<()> {
    let cible = adresse
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| std::io::Error::other("adresse introuvable"))?;
    let prise = UdpSocket::bind(if cible.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" })?;
    prise.connect(cible)?;
    let session = u64::from_le_bytes(aleatoire());
    let mut seq = 0u32;
    let mut tampon = [0u8; 1500];
    let mut prochain = Instant::now();
    let mut demande_plan = Instant::now();
    // Dernière réponse, ou premier envoi tant que le serveur n'a rien répondu.
    let mut reponse: Option<Instant> = None;
    loop {
        if arret.load(Ordering::Relaxed) {
            let _ = prise.send(&coffre.fermer(&Message::Depart { session, seq: seq + 1 }.coder()));
            return Ok(());
        }
        let maintenant = Instant::now();
        if maintenant >= prochain {
            prochain = (prochain + PERIODE).max(maintenant);
            let local = partage.lock().unwrap().local.clone();
            if let Some(etat) = local {
                seq += 1;
                reponse.get_or_insert(maintenant);
                let t_ms = debut.elapsed().as_millis() as u32;
                let _ = prise.send(&coffre.fermer(&Message::Etat { session, seq, t_ms, etat }.coder()));
                if maintenant >= demande_plan {
                    demande_plan = maintenant + PERIODE_PLAN;
                    let demande = partage.lock().unwrap().plans.as_ref().map(|p| Message::DemandePlan {
                        session,
                        connu: p.connu,
                        bilan: p.bilan.clone(),
                    });
                    if let Some(d) = demande {
                        let _ = prise.send(&coffre.fermer(&d.coder()));
                    }
                }
            } else {
                reponse = None;
            }
            let reponses = partage.lock().unwrap().plans.as_mut().map(|p| std::mem::take(&mut p.reponses));
            for (terrain, texte) in reponses.unwrap_or_default() {
                let parties: Vec<&[u8]> = texte.as_bytes().chunks(LONG_MAX - 100).collect();
                for (i, p) in parties.iter().enumerate().take(255) {
                    let m = Message::Procedures {
                        session,
                        terrain: terrain.clone(),
                        partie: i as u8,
                        total: parties.len() as u8,
                        texte: String::from_utf8_lossy(p).into(),
                    };
                    let _ = prise.send(&coffre.fermer(&m.coder()));
                }
            }
        }
        // Sans réponse, on recommence tout : l'adresse du serveur a pu changer.
        if reponse.is_some_and(|r| r.elapsed().as_secs() >= 10) {
            return Err(std::io::Error::other("le serveur ne répond pas"));
        }
        let attente = prochain
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(1));
        prise.set_read_timeout(Some(attente))?;
        let Ok(n) = prise.recv(&mut tampon) else { continue };
        let Some(message) = coffre.ouvrir(&tampon[..n]).and_then(|c| Message::decoder(&c)) else {
            continue;
        };
        let t = debut.elapsed().as_secs_f64();
        let mut p = partage.lock().unwrap();
        match message {
            Message::Etat { session: s, t_ms, etat, .. } if s != session => {
                match p.distants.get_mut(&s) {
                    Some(suivi) => suivi.recevoir(etat, t_ms, t),
                    None => {
                        p.distants.insert(s, Suivi::nouveau(etat, t_ms, t));
                    }
                }
            }
            Message::Depart { session: s, .. } => {
                p.distants.remove(&s);
            }
            Message::Accuse { session: s, t_ms, .. } if s == session => {
                let mesure = (t * 1000.0 - t_ms as f64).max(0.0);
                p.latence_ms = if p.dernier_accuse.is_none() {
                    mesure
                } else {
                    p.latence_ms * 0.9 + mesure * 0.1
                };
                p.dernier_accuse = Some(t);
                reponse = Some(Instant::now());
                p.erreur = None;
            }
            Message::Plan { session: s, numero, points } if s == session => {
                if let Some(plans) = p.plans.as_mut().filter(|p| p.connu != numero) {
                    (plans.connu, plans.nouveau) = (numero, Some(points));
                    plans.bilan.clear();
                }
            }
            Message::DemandeProcedures { session: s, terrain } if s == session => {
                if let Some(plans) = p.plans.as_mut().filter(|p| p.terrains.len() < 4 && !p.terrains.contains(&terrain)) {
                    plans.terrains.push(terrain);
                }
            }
            _ => {}
        }
    }
}
