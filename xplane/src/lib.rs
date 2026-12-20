//! Plugin X-Plane 12 : envoie la position de l'avion et affiche les autres pilotes.
#![allow(clippy::missing_safety_doc)]
mod modeles;
mod xplm;

use commun::{
    client::{Client, Liaison},
    config::Config,
    fms,
    protocole::{feux, Etat},
    suivi::decalage_m,
};
use modeles::{Enregistrees, Figurant, Modele};
use std::{
    collections::HashMap,
    ffi::{c_char, c_int, c_void},
    path::PathBuf,
    ptr::null_mut,
    sync::Mutex,
    thread::JoinHandle,
};
use xplm::*;

const MENU_CONNEXION: usize = 1;
const MENU_FENETRE: usize = 2;
/// En caractères.
const LARGEUR: usize = 60;

struct Lectures {
    lat: D,
    lon: D,
    alt: D,
    tangage: D,
    roulis: D,
    cap: D,
    cap_local: D,
    vx: D,
    vy: D,
    vz: D,
    pause: D,
    au_sol: D,
    train: D,
    volets: D,
    aerofreins: D,
    gaz: D,
    beacon: D,
    nav: D,
    strobe: D,
    atterrissage: D,
    roulage: D,
    oaci: D,
    hauteur: D,
}

impl Lectures {
    fn nouvelles() -> Self {
        let p = |n: &str| D::trouver(&format!("sim/flightmodel/position/{n}"));
        let s = |n: &str| D::trouver(&format!("sim/cockpit2/switches/{n}"));
        Lectures {
            lat: p("latitude"),
            lon: p("longitude"),
            alt: p("elevation"),
            tangage: p("true_theta"),
            roulis: p("true_phi"),
            cap: p("true_psi"),
            cap_local: p("psi"),
            vx: p("local_vx"),
            vy: p("local_vy"),
            vz: p("local_vz"),
            pause: D::trouver("sim/time/paused"),
            au_sol: D::trouver("sim/flightmodel/failures/onground_any"),
            train: D::trouver("sim/flightmodel2/gear/deploy_ratio"),
            volets: D::trouver("sim/flightmodel2/controls/flap1_deploy_ratio"),
            aerofreins: D::trouver("sim/flightmodel2/controls/speedbrake_ratio"),
            gaz: D::trouver("sim/cockpit2/engine/actuators/throttle_ratio_all"),
            beacon: s("beacon_on"),
            nav: s("navigation_lights_on"),
            strobe: s("strobe_lights_on"),
            atterrissage: s("landing_lights_on"),
            roulage: s("taxi_light_on"),
            oaci: D::trouver("sim/aircraft/view/acf_ICAO"),
            hauteur: D::trouver("sim/aircraft/gear/acf_h_eqlbm"),
        }
    }

    fn etat(&self, indicatif: &str) -> Etat {
        // Le repère local de X-Plane n'est pas exactement orienté au nord.
        let (sin, cos) = ((self.cap_local.f() - self.cap.f()) as f64).to_radians().sin_cos();
        let mobile = if self.pause.i() == 0 { 1.0 } else { 0.0 };
        let (vx, vz) = (self.vx.f() as f64 * mobile, self.vz.f() as f64 * mobile);
        let feu = |d: D, bit: u8| if d.i() != 0 { bit } else { 0 };
        Etat {
            indicatif: indicatif.to_string(),
            type_avion: self.oaci.texte(),
            lat: self.lat.d(),
            lon: self.lon.d(),
            alt: self.alt.d(),
            hauteur: self.hauteur.f(),
            tangage: self.tangage.f(),
            roulis: self.roulis.f(),
            cap: self.cap.f(),
            v_nord: (vx * sin - vz * cos) as f32,
            v_est: (vx * cos + vz * sin) as f32,
            v_haut: self.vy.f() * mobile as f32,
            train: self.train.premier(),
            volets: self.volets.f(),
            aerofreins: self.aerofreins.f(),
            gaz: self.gaz.f(),
            feux: feu(self.beacon, feux::BEACON)
                | feu(self.nav, feux::NAV)
                | feu(self.strobe, feux::STROBE)
                | feu(self.atterrissage, feux::ATTERRISSAGE)
                | feu(self.roulage, feux::ROULAGE),
            au_sol: self.au_sol.i() != 0,
        }
    }
}

struct Avion {
    type_avion: String,
    /// Absent si le modèle n'a pas pu être chargé.
    figurant: Option<Figurant>,
    /// 0 en vol, 1 posé : évite un saut vertical au toucher des roues.
    sol: f64,
}

impl Avion {
    fn afficher(&mut self, e: &Etat, sonde: Sonde, dt: f64) {
        let Some(f) = &self.figurant else { return };
        let roues = e.alt - e.hauteur as f64;
        let [x, mut y, z] = vers_local(e.lat, e.lon, roues);
        let [nx, _, nz] = vers_local((e.lat + 0.001).min(90.0), e.lon, roues);
        let convergence = (nx - x).atan2(z - nz).to_degrees() as f32;
        let pas = dt.clamp(0.0, 0.5);
        self.sol = (self.sol + if e.au_sol { pas } else { -pas }).clamp(0.0, 1.0);

        // Le relief diffère entre les simulateurs : au sol, on se cale sur celui d'ici.
        let mut info = InfoSonde {
            taille: std::mem::size_of::<InfoSonde>() as c_int,
            position: [0.0; 3],
            normale: [0.0; 3],
            vitesse: [0.0; 3],
            eau: 0,
        };
        if unsafe { XPLMProbeTerrainXYZ(sonde, x as f32, y as f32, z as f32, &mut info) } == 0 {
            let terrain = info.position[1] as f64;
            y = (y + (terrain - y) * self.sol).max(terrain);
        }
        // Les modèles posés ont déjà la bonne assiette à zéro degré.
        let a_larret = e.v_nord.hypot(e.v_est) < 15.0;
        let tangage = if a_larret { e.tangage * (1.0 - self.sol as f32) } else { e.tangage };
        let cap = (e.cap + convergence).rem_euclid(360.0);
        f.placer([x, y + f.hauteur, z], tangage, e.roulis, cap, e);
    }
}

struct Plugin {
    lectures: Lectures,
    avions: HashMap<u64, Avion>,
    datarefs: Enregistrees,
    modeles: Vec<Modele>,
    recherche: Option<JoinHandle<Vec<Modele>>>,
    sonde: Sonde,
    config: PathBuf,
    cache: PathBuf,
    xplane: PathBuf,
    indicatif: String,
    client: Option<Client>,
    menu: Menu,
    fenetre: Fenetre,
    message: String,
    /// Écriture du plan de vol reçu, hors du fil de X-Plane.
    ecriture: Option<JoinHandle<String>>,
    /// Lecture des pistes, SID et STAR demandées par le groupe.
    lecture: Option<JoinHandle<(String, String)>>,
    /// Ce que le dernier plan reçu est devenu.
    plan: String,
}

// X-Plane n'appelle le plugin que depuis son fil principal.
unsafe impl Send for Plugin {}

static PLUGIN: Mutex<Option<Plugin>> = Mutex::new(None);
/// Lignes affichées par la fenêtre, séparées du reste pour ne jamais se bloquer.
static LIGNES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Exécute `f` sans laisser une erreur Rust fermer X-Plane.
fn avec_plugin(f: impl FnOnce(&mut Plugin)) {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Ok(mut g) = PLUGIN.try_lock() {
            if let Some(p) = g.as_mut() {
                f(p);
            }
        }
    }));
    if r.is_err() {
        journal("erreur interne, plugin arrêté");
    }
}

impl Plugin {
    fn connecter(&mut self) {
        let config = Config::lire(&self.config);
        self.indicatif = config.valeur("indicatif");
        self.message.clear();
        if config.valeur("serveur").is_empty() {
            self.message = "Remplissez config.txt dans le dossier du plugin".into();
        } else {
            match Client::connecter(&config.valeur("serveur"), &config.valeur("cle")) {
                Ok(c) => {
                    c.recevoir_plans();
                    self.client = Some(c);
                }
                Err(e) => self.message = format!("Connexion impossible : {e}"),
            }
        }
        journal(if self.message.is_empty() { "connexion" } else { &self.message });
    }

    fn deconnecter(&mut self) {
        self.client = None;
        self.avions.clear();
        self.message = "Déconnecté".into();
        journal("déconnecté");
    }

    fn image(&mut self, dt: f32) {
        if self.recherche.as_ref().is_some_and(|r| r.is_finished()) {
            self.modeles = self.recherche.take().unwrap().join().unwrap_or_default();
            journal(&format!("{} modèles d'avion trouvés", self.modeles.len()));
        }
        self.suivre_plan();
        let Some(client) = &self.client else {
            self.actualiser_lignes(None, &[]);
            return;
        };
        let moi = self.lectures.etat(&self.indicatif);
        client.publier(moi.clone());
        let distants = client.distants();
        let liaison = client.liaison();
        if !self.modeles.is_empty() {
            self.placer(&distants, dt as f64);
        }
        let infos: Vec<_> = distants
            .iter()
            .map(|(_, e)| {
                let (n, est) = decalage_m((moi.lat, moi.lon), (e.lat, e.lon));
                let cap = est.atan2(n).to_degrees().rem_euclid(360.0);
                format!(
                    "{} ({})  {:.2} NM au {:03.0}°  {:.0} ft  {:.0} kt",
                    e.indicatif,
                    e.type_avion,
                    n.hypot(est) / 1852.0,
                    cap,
                    e.alt / 0.3048,
                    e.v_nord.hypot(e.v_est) * 1.943_844,
                )
            })
            .collect();
        self.actualiser_lignes(Some(liaison), &infos);
    }

    /// Enregistre dans X-Plane le plan de vol envoyé depuis la carte.
    fn suivre_plan(&mut self) {
        if self.lecture.as_ref().is_none_or(|l| l.is_finished()) {
            let lues = self.lecture.take().and_then(|l| l.join().ok());
            if let Some(client) = &self.client {
                if let Some((terrain, texte)) = lues {
                    client.donner_procedures(&terrain, texte);
                }
                if let Some(terrain) = client.procedures_voulues().filter(|t| fms::aerodrome(t)) {
                    let xplane = self.xplane.clone();
                    self.lecture = Some(std::thread::spawn(move || {
                        let texte = fms::terrain(&xplane, &terrain).texte();
                        (terrain, texte)
                    }));
                }
            }
        }
        let fini = match &self.ecriture {
            Some(e) if !e.is_finished() => return,
            Some(_) => {
                let bilan = self.ecriture.take().unwrap().join();
                self.plan = bilan.unwrap_or_else(|_| "Plan non enregistré : erreur interne".into());
                journal(&self.plan);
                true
            }
            None => false,
        };
        let Some(client) = &self.client else { return };
        if let Some(points) = client.plan() {
            let xplane = self.xplane.clone();
            self.ecriture = Some(std::thread::spawn(move || {
                let plan = fms::lire_plan(&points).unwrap_or_default();
                fms::enregistrer(&xplane, &plan).unwrap_or_else(|e| e)
            }));
        } else if fini {
            client.rendre_compte(&self.plan);
        }
    }

    fn placer(&mut self, distants: &[(u64, Etat)], dt: f64) {
        self.avions.retain(|id, a| {
            distants.iter().any(|(i, e)| i == id && e.type_avion == a.type_avion)
        });
        for (id, e) in distants {
            if !self.avions.contains_key(id) {
                let avion = self.creer(e);
                self.avions.insert(*id, avion);
            }
            self.avions.get_mut(id).unwrap().afficher(e, self.sonde, dt);
        }
    }

    fn creer(&mut self, e: &Etat) -> Avion {
        let figurant = modeles::choisir(&self.modeles, &e.type_avion, &e.indicatif).and_then(|m| {
            match Figurant::charger(m, &self.xplane, &self.cache, &mut self.datarefs) {
                Ok(f) => {
                    journal(&format!("{} ({}) affiché avec {}", e.indicatif, e.type_avion, m.nom));
                    Some(f)
                }
                Err(erreur) => {
                    journal(&format!("{} invisible : {erreur}", e.indicatif));
                    None
                }
            }
        });
        Avion { type_avion: e.type_avion.clone(), figurant, sol: e.au_sol as u8 as f64 }
    }

    fn actualiser_lignes(&self, liaison: Option<Liaison>, pilotes: &[String]) {
        let mut l = vec![match &liaison {
            Some(Liaison::Etablie(ms)) => format!("Connecté ({ms} ms)"),
            Some(Liaison::Connexion) => "Connexion en cours...".into(),
            Some(Liaison::Erreur(e)) => format!("Problème : {e}"),
            None => "Non connecté".into(),
        }];
        if !self.message.is_empty() {
            l.push(self.message.clone());
        }
        if pilotes.is_empty() && matches!(liaison, Some(Liaison::Etablie(_))) {
            l.push("Aucun autre pilote pour le moment".into());
        }
        l.extend_from_slice(pilotes);
        l.extend(couper(&self.plan));
        if let Ok(mut g) = LIGNES.try_lock() {
            *g = l;
        }
    }
}

/// Coupe un texte entre les mots pour la largeur de la fenêtre.
fn couper(texte: &str) -> Vec<String> {
    let mut lignes: Vec<String> = vec![];
    for mot in texte.split_whitespace() {
        match lignes.last_mut() {
            Some(l) if l.chars().count() + mot.chars().count() < LARGEUR => {
                l.push(' ');
                l.push_str(mot);
            }
            _ => lignes.push(mot.into()),
        }
    }
    lignes
}

extern "C" fn boucle(dt: f32, _: f32, _: c_int, _: *mut c_void) -> f32 {
    avec_plugin(|p| p.image(dt));
    -1.0
}

extern "C" fn choix_menu(_: *mut c_void, element: *mut c_void) {
    avec_plugin(|p| match element as usize {
        MENU_CONNEXION => {
            if p.client.is_some() {
                p.deconnecter()
            } else {
                p.connecter()
            }
            unsafe { XPLMSetWindowIsVisible(p.fenetre, 1) }
        }
        MENU_FENETRE => unsafe {
            XPLMSetWindowIsVisible(p.fenetre, (XPLMGetWindowIsVisible(p.fenetre) == 0) as c_int)
        },
        _ => {}
    });
}

extern "C" fn dessiner(f: Fenetre, _: *mut c_void) {
    let Ok(lignes) = LIGNES.try_lock() else { return };
    let (mut g, mut h, mut d, mut b) = (0, 0, 0, 0);
    unsafe { XPLMGetWindowGeometry(f, &mut g, &mut h, &mut d, &mut b) };
    for (i, l) in lignes.iter().enumerate() {
        let y = h - 18 - 18 * i as c_int;
        if y < b {
            break;
        }
        let mut blanc = [1.0f32; 3];
        unsafe { XPLMDrawString(blanc.as_mut_ptr(), g + 10, y, c(l).as_ptr(), null_mut(), 18) };
    }
}
extern "C" fn clic(_: Fenetre, _: c_int, _: c_int, _: c_int, _: *mut c_void) -> c_int {
    1
}
extern "C" fn touche(_: Fenetre, _: c_char, _: c_int, _: c_char, _: *mut c_void, _: c_int) {}
extern "C" fn curseur(_: Fenetre, _: c_int, _: c_int, _: *mut c_void) -> c_int {
    0
}
extern "C" fn molette(_: Fenetre, _: c_int, _: c_int, _: c_int, _: c_int, _: *mut c_void) -> c_int {
    1
}

unsafe fn creer_fenetre() -> Fenetre {
    let (mut g, mut h, mut d, mut b) = (0, 0, 0, 0);
    XPLMGetScreenBoundsGlobal(&mut g, &mut h, &mut d, &mut b);
    let f = XPLMCreateWindowEx(&mut CreationFenetre {
        taille: std::mem::size_of::<CreationFenetre>() as c_int,
        gauche: g + 50,
        haut: h - 100,
        droite: g + 470,
        bas: h - 300,
        visible: 0,
        dessin: dessiner,
        clic,
        touche,
        curseur,
        molette,
        refcon: null_mut(),
        decoration: 1,
        couche: 1,
        clic_droit: clic,
    });
    XPLMSetWindowTitle(f, c("Vol ensemble").as_ptr());
    f
}

unsafe fn copier(vers: *mut c_char, texte: &str) {
    let t = c(texte);
    std::ptr::copy_nonoverlapping(t.as_ptr(), vers, t.as_bytes_with_nul().len());
}

#[no_mangle]
pub unsafe extern "C" fn XPluginStart(nom: *mut c_char, sig: *mut c_char, desc: *mut c_char) -> c_int {
    copier(nom, "Vol ensemble");
    copier(sig, "volensemble.xplane");
    copier(desc, "Voler avec des amis, entre X-Plane et Flight Simulator");
    XPLMEnableFeature(c("XPLM_USE_NATIVE_PATHS").as_ptr(), 1);

    let parent = XPLMFindPluginsMenu();
    let element = XPLMAppendMenuItem(parent, c("Vol ensemble").as_ptr(), null_mut(), 0);
    let menu = XPLMCreateMenu(c("Vol ensemble").as_ptr(), parent, element, choix_menu, null_mut());
    XPLMAppendMenuItem(menu, c("Se connecter / se déconnecter").as_ptr(), MENU_CONNEXION as _, 0);
    XPLMAppendMenuItem(menu, c("Afficher / masquer la fenêtre").as_ptr(), MENU_FENETRE as _, 0);

    // .../VolEnsemble/mac_x64/VolEnsemble.xpl
    let dossier = chemin_plugin().ancestors().nth(2).map(PathBuf::from).unwrap_or_default();
    let xplane = chemin_xplane();
    *PLUGIN.lock().unwrap() = Some(Plugin {
        lectures: Lectures::nouvelles(),
        avions: HashMap::new(),
        datarefs: Enregistrees::default(),
        modeles: vec![],
        recherche: Some(std::thread::spawn({
            let xplane = xplane.clone();
            move || modeles::inventaire(&xplane)
        })),
        sonde: XPLMCreateProbe(0),
        config: dossier.join("config.txt"),
        cache: dossier.join("cache"),
        xplane,
        indicatif: String::new(),
        client: None,
        menu,
        fenetre: null_mut(),
        message: String::new(),
        ecriture: None,
        lecture: None,
        plan: String::new(),
    });
    1
}

#[no_mangle]
pub unsafe extern "C" fn XPluginEnable() -> c_int {
    avec_plugin(|p| {
        p.fenetre = creer_fenetre();
        if Config::lire(&p.config).valeur("auto").eq_ignore_ascii_case("oui") {
            p.connecter();
            XPLMSetWindowIsVisible(p.fenetre, 1);
        }
    });
    XPLMRegisterFlightLoopCallback(boucle, -1.0, null_mut());
    1
}

#[no_mangle]
pub unsafe extern "C" fn XPluginDisable() {
    XPLMUnregisterFlightLoopCallback(boucle, null_mut());
    avec_plugin(|p| {
        p.deconnecter();
        XPLMDestroyWindow(p.fenetre);
        p.fenetre = null_mut();
    });
}

#[no_mangle]
pub unsafe extern "C" fn XPluginStop() {
    avec_plugin(|p| {
        XPLMDestroyMenu(p.menu);
        XPLMDestroyProbe(p.sonde);
    });
    if let Ok(mut g) = PLUGIN.lock() {
        *g = None;
    }
}

#[no_mangle]
pub extern "C" fn XPluginReceiveMessage(_: c_int, _: c_int, _: *mut c_void) {

}
