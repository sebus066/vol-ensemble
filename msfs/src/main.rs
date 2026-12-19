//! Programme à lancer à côté de Flight Simulator 2020 ou 2024.
mod installes;
mod modeles;
mod simconnect;

use commun::{
    client::{Client, Liaison as Reseau},
    config::Config,
    protocole::{feux, Etat},
    suivi::decalage_m,
};
use simconnect::*;
use std::{
    collections::HashMap,
    io::{BufRead, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const PIED: f64 = 0.3048;

// Définitions de données
const DEF_MOI: u32 = 1;
const DEF_TITRE: u32 = 2;
const DEF_POSITION: u32 = 3;
const DEF_SOL: u32 = 4;
// Requêtes ; au-delà de REQ_OBJETS, une par avion créé
const REQ_MOI: u32 = 1;
const REQ_TITRE: u32 = 2;
const REQ_LISTE: u32 = 3;
const REQ_DIVERS: u32 = 4;
const REQ_OBJETS: u32 = 100;
// Événements
const EV_PAUSE: u32 = 1;
const EV_FIGER: [(u32, &str); 3] = [
    (10, "FREEZE_LATITUDE_LONGITUDE_SET"),
    (11, "FREEZE_ALTITUDE_SET"),
    (12, "FREEZE_ATTITUDE_SET"),
];
const EV_COMMANDES: [(u32, &str); 8] = [
    (20, "BEACON_LIGHTS_SET"),
    (21, "NAV_LIGHTS_SET"),
    (22, "STROBES_SET"),
    (23, "LANDING_LIGHTS_SET"),
    (24, "TAXI_LIGHTS_SET"),
    (25, "GEAR_SET"),
    (26, "FLAPS_SET"),
    (27, "SPOILERS_SET"),
];

const VARIABLES_MOI: [(&str, &str); 21] = [
    ("PLANE LATITUDE", "degrees"),
    ("PLANE LONGITUDE", "degrees"),
    ("PLANE ALTITUDE", "meters"),
    ("STATIC CG TO GROUND", "meters"),
    ("PLANE PITCH DEGREES", "degrees"),
    ("PLANE BANK DEGREES", "degrees"),
    ("PLANE HEADING DEGREES TRUE", "degrees"),
    ("VELOCITY WORLD Z", "meters per second"),
    ("VELOCITY WORLD X", "meters per second"),
    ("VELOCITY WORLD Y", "meters per second"),
    ("GEAR TOTAL PCT EXTENDED", "percent over 100"),
    ("IS GEAR RETRACTABLE", "bool"),
    ("TRAILING EDGE FLAPS LEFT PERCENT", "percent over 100"),
    ("SPOILERS HANDLE POSITION", "percent over 100"),
    ("GENERAL ENG THROTTLE LEVER POSITION:1", "percent over 100"),
    ("LIGHT BEACON", "bool"),
    ("LIGHT NAV", "bool"),
    ("LIGHT STROBE", "bool"),
    ("LIGHT LANDING", "bool"),
    ("LIGHT TAXI", "bool"),
    ("SIM ON GROUND", "bool"),
];

/// Flight Simulator compte le tangage positif vers le bas et le roulis positif à gauche.
fn vers_etat(v: &[f64; 21], indicatif: &str, type_avion: &str, pause: bool) -> Etat {
    let mobile = if pause { 0.0 } else { 1.0 };
    let feu = |i: usize, bit: u8| if v[i] != 0.0 { bit } else { 0 };
    Etat {
        indicatif: indicatif.into(),
        type_avion: type_avion.into(),
        lat: v[0],
        lon: v[1],
        alt: v[2],
        hauteur: v[3] as f32,
        tangage: -v[4] as f32,
        roulis: -v[5] as f32,
        cap: v[6] as f32,
        v_nord: (v[7] * mobile) as f32,
        v_est: (v[8] * mobile) as f32,
        v_haut: (v[9] * mobile) as f32,
        train: if v[11] == 0.0 { 1.0 } else { v[10] as f32 },
        volets: v[12] as f32,
        aerofreins: v[13] as f32,
        gaz: v[14] as f32,
        feux: feu(15, feux::BEACON)
            | feu(16, feux::NAV)
            | feu(17, feux::STROBE)
            | feu(18, feux::ATTERRISSAGE)
            | feu(19, feux::ROULAGE),
        au_sol: v[20] != 0.0,
    }
}

fn commandes(e: &Etat) -> [u32; 8] {
    let feu = |bit: u8| (e.feux & bit != 0) as u32;
    let ratio = |v: f32| (v.clamp(0.0, 1.0) * 16383.0) as u32;
    [
        feu(feux::BEACON),
        feu(feux::NAV),
        feu(feux::STROBE),
        feu(feux::ATTERRISSAGE),
        feu(feux::ROULAGE),
        (e.train > 0.5) as u32,
        ratio(e.volets),
        ratio(e.aerofreins),
    ]
}

struct Avion {
    type_avion: String,
    titres: Vec<String>,
    essai: usize,
    requete: u32,
    envoi: u32,
    objet: Option<u32>,
    commandes: Option<[u32; 8]>,
    /// Altitude du terrain, hauteur et assiette de l'avion posé, selon ce simulateur.
    terrain: Option<[f64; 3]>,
    sol: f64,
}

struct Session<'a> {
    sim: Liaison<'a>,
    client: &'a Client,
    indicatif: &'a str,
    choix: Vec<(String, String)>,
    /// Titres des avions déjà pilotés ici, retenus d'une fois sur l'autre.
    vus: &'a Path,
    installes: Vec<installes::Installe>,
    titre: String,
    type_avion: String,
    msfs2024: bool,
    pause: bool,
    avions: HashMap<u64, Avion>,
    requete: u32,
    moi: Option<Etat>,
    image: Instant,
}

impl Session<'_> {
    fn preparer(&self) {
        for (variable, unite) in VARIABLES_MOI {
            self.sim.definir(DEF_MOI, variable, unite);
        }
        self.sim.definir_texte(DEF_TITRE, "TITLE");
        self.sim.definir_texte(DEF_TITRE, "ATC MODEL");
        for (variable, unite) in [
            ("PLANE LATITUDE", "degrees"),
            ("PLANE LONGITUDE", "degrees"),
            ("PLANE ALTITUDE", "meters"),
            ("PLANE PITCH DEGREES", "degrees"),
            ("PLANE BANK DEGREES", "degrees"),
            ("PLANE HEADING DEGREES TRUE", "degrees"),
        ] {
            self.sim.definir(DEF_POSITION, variable, unite);
        }
        self.sim.definir(DEF_SOL, "GROUND ALTITUDE", "meters");
        self.sim.definir(DEF_SOL, "STATIC CG TO GROUND", "meters");
        self.sim.definir(DEF_SOL, "STATIC PITCH", "degrees");
        for (id, nom) in EV_FIGER.iter().chain(&EV_COMMANDES) {
            self.sim.nommer(*id, nom);
        }
        self.sim.abonner(EV_PAUSE, "Pause");
        self.sim.demander(REQ_MOI, DEF_MOI, MOI, IMAGE);
        self.sim.demander(REQ_TITRE, DEF_TITRE, MOI, SECONDE);
    }

    /// Renvoie faux quand le simulateur se ferme.
    fn recevoir(&mut self, m: Message) -> bool {
        match m.genre() {
            recu::FIN => return false,
            recu::OUVERT => {
                // Version majeure de l'application, après son nom de 256 caractères.
                let majeure = m.u32(12 + 256);
                self.msfs2024 = majeure >= 12;
                println!("Flight Simulator connecté ({}, version {majeure})", m.texte(12));
                if self.msfs2024 {
                    self.sim.lister(REQ_LISTE);
                }
            }
            recu::EVENEMENT if m.u32(16) == EV_PAUSE => self.pause = m.u32(20) != 0,
            recu::EXCEPTION => {
                let envoi = m.u32(16);
                if let Some(id) = self.avions.iter().find(|(_, a)| a.objet.is_none() && a.envoi == envoi).map(|(id, _)| *id) {
                    let a = self.avions.get_mut(&id).unwrap();
                    println!("  « {} » n'est pas installé", a.titres[a.essai]);
                    a.essai += 1;
                    self.creer(id);
                }
            }
            recu::OBJET_CREE => self.objet_cree(m.requete(), m.u32(16)),
            recu::DONNEES => match m.requete() {
                REQ_MOI => {
                    if let Some(v) = m.valeurs() {
                        self.image(&v);
                    }
                }
                REQ_TITRE => {
                    self.titre = m.texte(40);
                    self.type_avion = modeles::type_oaci(&m.texte(40 + 256), &self.titre);
                    self.retenir();
                }
                r => {
                    if let (Some(a), Some(v)) = (self.avions.values_mut().find(|a| a.requete == r), m.valeurs()) {
                        a.terrain = Some(v);
                    }
                }
            },
            _ if m.requete() == REQ_LISTE => {
                self.installes.extend(m.titres().into_iter().map(|t| (String::new(), t)));
                // La liste arrive en plusieurs messages : numéro, puis nombre total.
                if m.u32(20) + 1 >= m.u32(24) {
                    println!("{} avions disponibles", self.installes.len());
                    self.tout_retirer();
                }
            }
            _ => {}
        }
        true
    }

    /// Retient le titre de l'avion piloté : c'est le plus sûr pour l'afficher plus tard.
    fn retenir(&mut self) {
        let (t, titre) = (&self.type_avion, &self.titre);
        if t.is_empty() || titre.is_empty() || self.choix.iter().any(|(a, _)| a.eq_ignore_ascii_case(t)) {
            return;
        }
        self.choix.push((t.clone(), titre.clone()));
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(self.vus) {
            let _ = writeln!(f, "{t} = {titre}");
        }
        if self.avions.values().any(|a| a.type_avion == *t) {
            self.tout_retirer();
        }
    }

    /// Les avions sont recréés à l'image suivante, avec un meilleur choix de modèles.
    fn tout_retirer(&mut self) {
        for objet in self.avions.drain().filter_map(|(_, a)| a.objet) {
            self.sim.retirer(objet, REQ_DIVERS);
        }
    }

    fn image(&mut self, v: &[f64; 21]) {
        let dt = self.image.elapsed().as_secs_f64();
        self.image = Instant::now();
        // Dans les menus, le simulateur place l'avion au point 0°, 0°.
        if self.titre.is_empty() || (v[0].abs() < 0.05 && v[1].abs() < 0.05) {
            self.client.suspendre();
            self.moi = None;
            return;
        }
        let moi = vers_etat(v, self.indicatif, &self.type_avion, self.pause);
        self.client.publier(moi.clone());
        self.moi = Some(moi);

        let distants = self.client.distants();
        let partis: Vec<u64> = self
            .avions
            .iter()
            .filter(|(id, a)| !distants.iter().any(|(i, e)| i == *id && e.type_avion == a.type_avion))
            .map(|(id, _)| *id)
            .collect();
        for id in partis {
            if let Some(objet) = self.avions.remove(&id).and_then(|a| a.objet) {
                self.sim.retirer(objet, REQ_DIVERS);
            }
        }
        for (id, e) in &distants {
            if !self.avions.contains_key(id) {
                println!("{} ({}) rejoint le vol", e.indicatif, e.type_avion);
                let avion = Avion {
                    type_avion: e.type_avion.clone(),
                    titres: modeles::candidats(&e.type_avion, &self.choix, &self.installes, &self.titre),
                    essai: 0,
                    requete: 0,
                    envoi: 0,
                    objet: None,
                    commandes: None,
                    terrain: None,
                    sol: e.au_sol as u8 as f64,
                };
                self.avions.insert(*id, avion);
                self.creer(*id);
            }
            self.placer(*id, e, dt);
        }
    }

    fn creer(&mut self, id: u64) {
        let etat = self.client.distants().into_iter().find(|(i, _)| *i == id).map(|(_, e)| e);
        let Some(a) = self.avions.get_mut(&id) else { return };
        let (Some(titre), Some(e)) = (a.titres.get(a.essai), etat) else { return };
        self.requete += 1;
        a.requete = self.requete;
        let position = PositionInitiale {
            lat: e.lat,
            lon: e.lon,
            alt: e.alt / PIED,
            tangage: -e.tangage as f64,
            roulis: -e.roulis as f64,
            cap: e.cap as f64,
            au_sol: e.au_sol as u32,
            vitesse: (e.v_nord.hypot(e.v_est) as f64 * 1.943_844) as u32,
        };
        self.sim.creer(titre, &e.indicatif, position, a.requete, self.msfs2024);
        a.envoi = self.sim.dernier_envoi();
    }

    fn objet_cree(&mut self, requete: u32, objet: u32) {
        let Some(a) = self.avions.values_mut().find(|a| a.requete == requete) else {
            // Le pilote est parti pendant le chargement.
            if requete > REQ_OBJETS {
                self.sim.retirer(objet, REQ_DIVERS);
            }
            return;
        };
        println!("  affiché avec « {} »", a.titres[a.essai]);
        a.objet = Some(objet);
        self.sim.liberer(objet, REQ_DIVERS);
        for (id, _) in EV_FIGER {
            self.sim.emettre(objet, id, 1);
        }
        self.sim.demander(a.requete, DEF_SOL, objet, IMAGE);
    }

    fn placer(&mut self, id: u64, e: &Etat, dt: f64) {
        let Some(a) = self.avions.get_mut(&id) else { return };
        let pas = dt.clamp(0.0, 0.5);
        a.sol = (a.sol + if e.au_sol { pas } else { -pas }).clamp(0.0, 1.0);
        let Some(objet) = a.objet else { return };
        let (mut alt, mut tangage) = (e.alt, e.tangage as f64);
        if let Some([terrain, hauteur, assiette]) = a.terrain {
            // Chaque simulateur a son relief et ses modèles : on raisonne à partir des roues.
            let pose = terrain + hauteur;
            alt = e.alt - e.hauteur as f64 + hauteur;
            alt = (alt + (pose - alt) * a.sol).max(pose);
            if e.v_nord.hypot(e.v_est) < 15.0 {
                tangage += (-assiette - tangage) * a.sol;
            }
        }
        self.sim.ecrire(DEF_POSITION, objet, &[e.lat, e.lon, alt, -tangage, -e.roulis as f64, e.cap as f64]);
        let nouvelles = commandes(e);
        for (i, (evenement, _)) in EV_COMMANDES.iter().enumerate() {
            if a.commandes.is_none_or(|c| c[i] != nouvelles[i]) {
                self.sim.emettre(objet, *evenement, nouvelles[i]);
            }
        }
        a.commandes = Some(nouvelles);
    }

    fn afficher(&self) {
        match self.client.liaison() {
            _ if self.moi.is_none() => println!("En attente d'un vol..."),
            Reseau::Etablie(ms) => println!("Serveur connecté ({ms} ms), {} autre(s) pilote(s)", self.avions.len()),
            Reseau::Connexion => println!("Connexion au serveur..."),
            Reseau::Erreur(e) => println!("Serveur injoignable : {e}"),
        }
        let Some(moi) = &self.moi else { return };
        for (_, e) in self.client.distants() {
            let (n, est) = decalage_m((moi.lat, moi.lon), (e.lat, e.lon));
            println!(
                "  {} ({}) à {:.1} NM au {:03.0}, {:.0} ft",
                e.indicatif,
                e.type_avion,
                n.hypot(est) / 1852.0,
                est.atan2(n).to_degrees().rem_euclid(360.0),
                e.alt / PIED
            );
        }
    }

    fn boucle(&mut self) {
        self.preparer();
        let mut affichage = Instant::now();
        let mut dernier = Instant::now();
        // Un simulateur qui plante ne prévient pas : après un long silence, on se reconnecte.
        while dernier.elapsed() < Duration::from_secs(60) {
            while let Some(m) = self.sim.suivant() {
                dernier = Instant::now();
                if !self.recevoir(m) {
                    return;
                }
            }
            if affichage.elapsed() > Duration::from_secs(10) {
                affichage = Instant::now();
                self.afficher();
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

fn demander(question: &str) -> String {
    print!("{question} : ");
    let _ = std::io::stdout().flush();
    let mut s = String::new();
    let _ = std::io::stdin().lock().read_line(&mut s);
    s.trim().to_string()
}

fn configurer(chemin: &Path) -> Result<Config, String> {
    let config = Config::lire(chemin);
    if !config.valeur("serveur").is_empty() && !config.valeur("cle").is_empty() {
        return Ok(config);
    }
    println!("Premier lancement : quelques réglages.");
    let serveur = demander("Adresse du serveur");
    let cle = demander("Clé du groupe");
    let indicatif = demander("Votre indicatif (exemple : FGABC ou AFR123)");
    commun::crypto::Coffre::depuis_hex(&cle)?;
    let texte = format!("serveur = {serveur}\ncle = {cle}\nindicatif = {indicatif}\n");
    std::fs::write(chemin, &texte).map_err(|e| format!("{} : {e}", chemin.display()))?;
    Ok(Config::analyser(&texte))
}

fn lancer() -> Result<(), String> {
    let dossier = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_default();
    println!("Vol ensemble {}", env!("CARGO_PKG_VERSION"));
    let biblio = Bibliotheque::charger()?;
    let config = configurer(&dossier.join("config.txt"))?;
    let indicatif = config.valeur("indicatif");
    // Facultatif : lignes « C172 = titre exact de l'avion ».
    let choix = std::fs::read_to_string(dossier.join("modeles.txt")).unwrap_or_default();
    let mut choix = Config::analyser(&choix).entrees().to_vec();
    let vus = dossier.join("modeles-vus.txt");
    choix.extend_from_slice(Config::analyser(&std::fs::read_to_string(&vus).unwrap_or_default()).entrees());
    let installes = installes::chercher();
    println!("{} avions trouvés sur le disque", installes.len());
    let client = Client::connecter(&config.valeur("serveur"), &config.valeur("cle"))?;

    println!("En attente de Flight Simulator (laissez cette fenêtre ouverte)...");
    loop {
        if let Some(sim) = biblio.ouvrir() {
            Session {
                sim,
                client: &client,
                indicatif: &indicatif,
                choix: choix.clone(),
                vus: &vus,
                installes: installes.clone(),
                titre: String::new(),
                type_avion: String::new(),
                msfs2024: false,
                pause: false,
                avions: HashMap::new(),
                requete: REQ_OBJETS,
                moi: None,
                image: Instant::now(),
            }
            .boucle();
            client.suspendre();
            println!("Flight Simulator ne répond plus, en attente de son retour...");
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

fn main() {
    if let Err(e) = lancer() {
        eprintln!("\nErreur : {e}");
        // La fenêtre se fermerait avant qu'on puisse lire le message.
        demander("Appuyez sur Entrée pour quitter");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conventions_de_signe() {
        let mut v = [0.0; 21];
        (v[4], v[5], v[7]) = (-5.0, -20.0, 50.0);
        let e = vers_etat(&v, "A", "C172", false);
        assert_eq!((e.tangage, e.roulis, e.v_nord, e.train), (5.0, 20.0, 50.0, 1.0));
        assert_eq!(vers_etat(&v, "A", "C172", true).v_nord, 0.0);
    }
}
