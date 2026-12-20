//! Programme à lancer à côté de Flight Simulator 2020 ou 2024.
mod installes;
mod modeles;
mod plan;
mod simconnect;

use commun::{
    client::{Client, Liaison as Reseau},
    config::Config,
    fms,
    protocole::{feux, Etat},
    suivi::decalage_m,
};
use simconnect::*;
use std::{
    collections::HashMap,
    io::{BufRead, Write},
    path::{Path, PathBuf},
    sync::mpsc,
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

/// Mesures faites par ce simulateur sur un avion affiché : altitude du terrain, hauteur de
/// l'avion posé, assiette posé, altitude réelle.
type Mesures = [f64; 4];

/// Altitude et tangage à donner à l'avion. Chaque simulateur a son relief et ses modèles :
/// on raisonne à partir des roues. `sol` va de 0 en vol à 1 posé, `reglage` vient des touches + et -.
fn altitude_et_tangage(e: &Etat, mesures: Option<Mesures>, sol: f64, reglage: f64) -> (f64, f64) {
    let tangage = e.tangage as f64;
    let Some([terrain, hauteur, assiette, _]) = mesures else { return (e.alt + reglage, tangage) };
    // Certains modèles n'annoncent pas leur hauteur : celle de l'avion d'origine est plus juste que zéro.
    let hauteur = if (0.1..20.0).contains(&hauteur) { hauteur } else { e.hauteur as f64 };
    let roues = e.alt - e.hauteur as f64;
    let mut alt = roues + hauteur;
    // Un terrain très différent de celui de l'autre simulateur est une mesure fausse ou absente.
    if !e.au_sol || (terrain - roues).abs() < 150.0 {
        let pose = terrain + hauteur;
        alt = (alt + (pose - alt) * sol).max(pose);
    }
    let a_larret = e.v_nord.hypot(e.v_est) < 15.0;
    (alt + reglage, if a_larret { tangage + (-assiette - tangage) * sol } else { tangage })
}

struct Avion {
    type_avion: String,
    modeles: Vec<Modele>,
    essai: usize,
    /// Modèle choisi avec la touche Entrée, à retenir s'il se charge.
    a_noter: bool,
    requete: u32,
    envoi: u32,
    objet: Option<u32>,
    commandes: Option<[u32; 8]>,
    mesures: Option<Mesures>,
    sol: f64,
}

struct Session<'a> {
    sim: Liaison<'a>,
    client: &'a Client,
    indicatif: &'a str,
    choix: Vec<(String, Modele)>,
    /// Dossier du programme, où l'on retient les modèles d'une fois sur l'autre.
    dossier: &'a Path,
    entree: &'a mpsc::Receiver<String>,
    /// Réglages de hauteur en mètres, par titre d'avion.
    hauteurs: HashMap<String, f64>,
    disque: &'a [installes::Installe],
    liste: Vec<Modele>,
    modele: Modele,
    type_avion: String,
    msfs2024: bool,
    pause: bool,
    avions: HashMap<u64, Avion>,
    requete: u32,
    moi: Option<Etat>,
    image: Instant,
    /// Plan ou procédures demandés par le groupe, un à la fois.
    travail: Option<plan::Travail>,
    requete_plan: u32,
}

impl Session<'_> {
    fn preparer(&self) {
        for (variable, unite) in VARIABLES_MOI {
            self.sim.definir(DEF_MOI, variable, unite);
        }
        self.sim.definir_texte(DEF_TITRE, "TITLE");
        self.sim.definir_texte(DEF_TITRE, "ATC MODEL");
        // Inconnue de Flight Simulator 2020 : à laisser en dernier.
        self.sim.definir_texte(DEF_TITRE, "LIVERY NAME");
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
        self.sim.definir(DEF_SOL, "PLANE ALTITUDE", "meters");
        for (id, nom) in EV_FIGER.iter().chain(&EV_COMMANDES) {
            self.sim.nommer(*id, nom);
        }
        if plan::definir(&self.sim) {
            self.client.recevoir_plans();
        }
        self.sim.abonner(EV_PAUSE, "Pause");
        self.sim.demander(REQ_MOI, DEF_MOI, MOI, IMAGE);
        self.sim.demander(REQ_TITRE, DEF_TITRE, MOI, SECONDE);
    }

    /// Renvoie faux quand le simulateur se ferme.
    fn recevoir(&mut self, m: Message) -> bool {
        let m = match &mut self.travail {
            Some(t) => match t.recevoir(m) {
                Some(m) => m,
                None => return true,
            },
            None => m,
        };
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
                    println!("  « {} » n'est pas installé", a.modeles[a.essai].0);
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
                    self.modele = (m.texte(40), m.texte(40 + 512));
                    self.type_avion = modeles::type_oaci(&m.texte(40 + 256), &self.modele.0);
                    self.retenir();
                }
                r => {
                    if let (Some(a), Some(v)) = (self.avions.values_mut().find(|a| a.requete == r), m.valeurs()) {
                        a.mesures = Some(v);
                    }
                }
            },
            _ if m.requete() == REQ_LISTE => {
                self.liste.extend(m.modeles());
                // La liste arrive en plusieurs messages : numéro, puis nombre total.
                if m.u32(20) + 1 >= m.u32(24) {
                    println!("{} modèles et livrées disponibles", self.liste.len());
                    self.tout_retirer();
                }
            }
            _ => {}
        }
        true
    }

    /// Avance les demandes du groupe : procédures d'un aérodrome ou plan de vol à enregistrer.
    fn suivre_plans(&mut self) {
        if let Some(t) = self.travail.take_if(|t| t.pret()) {
            match t.finir() {
                plan::Fini::Procedures(terrain, texte) => self.client.donner_procedures(&terrain, texte),
                plan::Fini::Plan(plan, aerodromes, lieux) => {
                    let bilan = plan::enregistrer(self.dossier, &plan, &aerodromes, &lieux, self.msfs2024);
                    let bilan = bilan.unwrap_or_else(|e| e);
                    println!("Plan de vol reçu. {bilan}");
                    if self.msfs2024 {
                        println!("  Pour le charger : tablette de vol (EFB), Route, Load from PC, puis Send to Avionics et Send to ATC.");
                    }
                    self.client.rendre_compte(&bilan);
                }
            }
        }
        if self.travail.is_none() {
            let (sim, requete) = (&self.sim, &mut self.requete_plan);
            if let Some(points) = self.client.plan() {
                self.travail = Some(plan::Travail::plan(sim, requete, fms::lire_plan(&points).unwrap_or_default()));
            } else if let Some(terrain) = self.client.procedures_voulues().filter(|t| fms::aerodrome(t)) {
                self.travail = Some(plan::Travail::procedures(sim, requete, &terrain));
            }
        }
    }

    /// Retient l'avion piloté ici : c'est le plus sûr pour l'afficher plus tard.
    fn retenir(&mut self) {
        let t = &self.type_avion;
        if t.is_empty() || self.modele.0.is_empty() || self.choix.iter().any(|(a, m)| a.eq_ignore_ascii_case(t) && *m == self.modele) {
            return;
        }
        self.noter("modeles-vus.txt", t, &self.modele);
        let nouveau = !self.choix.iter().any(|(a, _)| a.eq_ignore_ascii_case(t));
        self.choix.push((t.clone(), self.modele.clone()));
        if nouveau && self.avions.values().any(|a| a.type_avion == self.type_avion) {
            self.tout_retirer();
        }
    }

    fn noter(&self, fichier: &str, oaci: &str, modele: &Modele) {
        let f = std::fs::OpenOptions::new().create(true).append(true).open(self.dossier.join(fichier));
        if let Ok(mut f) = f {
            let _ = f.write_all(modeles::ecrire_choix(oaci, modele).as_bytes());
        }
    }

    /// Le pilote le plus proche, que visent les touches.
    fn proche(&self) -> Option<(u64, Etat)> {
        let moi = self.moi.as_ref()?;
        let distance = |e: &Etat| {
            let (n, est) = decalage_m((moi.lat, moi.lon), (e.lat, e.lon));
            n.hypot(est)
        };
        self.client.distants().into_iter().min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
    }

    /// « + » et « - » règlent la hauteur par pas de 10 cm ; Entrée seule change de modèle.
    fn commande(&mut self, ligne: &str) {
        let Some((id, e)) = self.proche() else {
            println!("Aucun autre pilote connecté.");
            return;
        };
        let pas: f64 = ligne.chars().map(|c| ((c == '+') as i8 - (c == '-') as i8) as f64 * 0.1).sum();
        if ligne.trim().is_empty() {
            self.changer_de_modele(id, &e);
        } else if let Some((titre, _)) = self.avions.get(&id).and_then(|a| a.modeles.get(a.essai)).filter(|_| pas != 0.0) {
            let titre = titre.clone();
            let h = self.hauteurs.entry(titre.clone()).or_default();
            *h = ((*h + pas) * 10.0).round() / 10.0;
            println!("{} : hauteur réglée à {h:+.1} m", e.indicatif);
            let texte: String = self.hauteurs.iter().map(|(t, h)| format!("{t}\t{h}\n")).collect();
            let _ = std::fs::write(self.dossier.join("hauteurs.txt"), texte);
        }
    }

    /// L'avion est peut-être invisible, ou mal choisi.
    fn changer_de_modele(&mut self, id: u64, e: &Etat) {
        let Some(a) = self.avions.get_mut(&id) else { return };
        // Création en cours ; quand tous les modèles ont échoué, on reprend au premier.
        if a.modeles.is_empty() || (a.objet.is_none() && a.essai < a.modeles.len()) {
            return;
        }
        let ancien = a.objet.take();
        a.essai = (a.essai + 1) % a.modeles.len();
        (a.mesures, a.commandes, a.a_noter) = (None, None, true);
        println!("{} : essai du modèle {} sur {}", e.indicatif, a.essai + 1, a.modeles.len());
        if let Some(objet) = ancien {
            self.sim.retirer(objet, REQ_DIVERS);
        }
        self.creer(id);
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
        if self.modele.0.is_empty() || (v[0].abs() < 0.05 && v[1].abs() < 0.05) {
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
                    modeles: modeles::candidats(
                        &e.type_avion,
                        &modeles::Catalogue { choix: &self.choix, disque: self.disque, liste: &self.liste },
                        &self.modele,
                    ),
                    a_noter: false,
                    essai: 0,
                    requete: 0,
                    envoi: 0,
                    objet: None,
                    commandes: None,
                    mesures: None,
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
        let (Some(modele), Some(e)) = (a.modeles.get(a.essai), etat) else { return };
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
        self.sim.creer(modele, &e.indicatif, position, a.requete, self.msfs2024);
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
        let modele = a.modeles[a.essai].clone();
        println!("  affiché avec « {} », livrée « {} »", modele.0, modele.1);
        println!("  Invisible ? Tapez Entrée pour changer de modèle. Trop bas ou trop haut ? Tapez + ou - puis Entrée.");
        a.objet = Some(objet);
        let choisi = std::mem::take(&mut a.a_noter).then(|| a.type_avion.clone());
        self.sim.liberer(objet, REQ_DIVERS);
        for (id, _) in EV_FIGER {
            self.sim.emettre(objet, id, 1);
        }
        self.sim.demander(a.requete, DEF_SOL, objet, IMAGE);
        if let Some(oaci) = choisi {
            self.noter("modeles-choisis.txt", &oaci, &modele);
            self.choix.retain(|(t, m)| *t != oaci || *m != modele);
            self.choix.insert(0, (oaci, modele));
        }
    }

    fn placer(&mut self, id: u64, e: &Etat, dt: f64) {
        let Some(a) = self.avions.get_mut(&id) else { return };
        let pas = dt.clamp(0.0, 0.5);
        a.sol = (a.sol + if e.au_sol { pas } else { -pas }).clamp(0.0, 1.0);
        let Some(objet) = a.objet else { return };
        let reglage = self.hauteurs.get(&a.modeles[a.essai].0).copied().unwrap_or(0.0);
        let (alt, tangage) = altitude_et_tangage(e, a.mesures, a.sol, reglage);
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
        for (id, e) in self.client.distants() {
            let (n, est) = decalage_m((moi.lat, moi.lon), (e.lat, e.lon));
            println!(
                "  {} ({}) à {:.1} NM au {:03.0}, {:.0} ft",
                e.indicatif,
                e.type_avion,
                n.hypot(est) / 1852.0,
                est.atan2(n).to_degrees().rem_euclid(360.0),
                e.alt / PIED
            );
            let Some(a) = self.avions.get(&id) else { continue };
            if let Some([terrain, hauteur, _, altitude]) = a.mesures {
                println!(
                    "    ici : avion à {altitude:.2} m, terrain à {terrain:.2} m, hauteur du modèle {hauteur:.2} m (origine {:.2} m, {}), réglage {:+.1} m",
                    e.hauteur,
                    if e.au_sol { "au sol" } else { "en vol" },
                    self.hauteurs.get(&a.modeles[a.essai].0).unwrap_or(&0.0)
                );
            }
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
            self.suivre_plans();
            while let Ok(ligne) = self.entree.try_recv() {
                self.commande(&ligne);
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
    // Les choix faits avec Entrée (le dernier d'abord), puis modeles.txt, puis les avions déjà pilotés.
    let lire = |f: &str| {
        let octets = std::fs::read(dossier.join(f)).unwrap_or_default();
        modeles::lire_choix(&String::from_utf8_lossy(&octets))
    };
    let mut choix: Vec<_> = lire("modeles-choisis.txt").into_iter().rev().collect();
    choix.extend(lire("modeles.txt"));
    choix.extend(lire("modeles-vus.txt"));
    let disque = installes::chercher();
    println!("{} avions trouvés sur le disque", disque.len());
    let client = Client::connecter(&config.valeur("serveur"), &config.valeur("cle"))?;

    let (touche, entree) = mpsc::channel();
    std::thread::spawn(move || {
        for ligne in std::io::stdin().lock().lines() {
            let Ok(ligne) = ligne else { break };
            if touche.send(ligne).is_err() {
                break;
            }
        }
    });

    println!("En attente de Flight Simulator (laissez cette fenêtre ouverte)...");
    loop {
        if let Some(sim) = biblio.ouvrir() {
            Session {
                sim,
                client: &client,
                indicatif: &indicatif,
                choix: choix.clone(),
                dossier: &dossier,
                entree: &entree,
                hauteurs: std::fs::read_to_string(dossier.join("hauteurs.txt"))
                    .unwrap_or_default()
                    .lines()
                    .filter_map(|l| l.rsplit_once('\t').and_then(|(t, h)| Some((t.to_string(), h.parse().ok()?))))
                    .collect(),
                disque: &disque,
                liste: vec![],
                modele: Modele::default(),
                type_avion: String::new(),
                msfs2024: false,
                pause: false,
                avions: HashMap::new(),
                requete: REQ_OBJETS,
                moi: None,
                image: Instant::now(),
                travail: None,
                requete_plan: 0,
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

    #[test]
    fn roues_au_sol() {
        let mut e = vers_etat(&[0.0; 21], "A", "DR40", false);
        (e.alt, e.hauteur, e.au_sol, e.tangage) = (1315.2, 0.9, true, 6.0);
        // Relief 5 m plus haut ici, modèle dont l'origine est à 1,2 m des roues.
        assert_eq!(altitude_et_tangage(&e, Some([1319.3, 1.2, -4.0, 0.0]), 1.0, 0.0), (1320.5, 4.0));
        // Hauteur du modèle inconnue : celle de l'avion d'origine.
        assert_eq!(altitude_et_tangage(&e, Some([1319.3, 0.0, 0.0, 0.0]), 1.0, 0.0).0, 1319.3 + e.hauteur as f64);
        // Terrain non mesuré : on garde l'altitude reçue, avec le réglage.
        assert!((altitude_et_tangage(&e, Some([0.0, 0.0, 0.0, 0.0]), 1.0, 0.3).0 - 1315.5).abs() < 1e-6);
        // En vol, jamais sous le relief.
        e.au_sol = false;
        assert_eq!(altitude_et_tangage(&e, Some([1400.0, 1.0, 0.0, 0.0]), 0.0, 0.0).0, 1401.0);
    }
}
