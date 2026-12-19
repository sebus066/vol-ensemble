//! Les quelques fonctions du SDK X-Plane (XPLM) dont le plugin a besoin.
use std::{
    ffi::{c_char, c_int, c_void, CString},
    ptr::null_mut,
};

pub type DataRef = *mut c_void;
pub type Menu = *mut c_void;
pub type Fenetre = *mut c_void;
pub type Sonde = *mut c_void;
pub type Objet = *mut c_void;
pub type Instance = *mut c_void;
/// Rappel dont le plugin ne se sert pas.
pub type Rappel = Option<extern "C" fn()>;

#[repr(C)]
pub struct InfoDessin {
    pub taille: c_int,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub tangage: f32,
    pub cap: f32,
    pub roulis: f32,
}

#[repr(C)]
pub struct InfoSonde {
    pub taille: c_int,
    pub position: [f32; 3],
    pub normale: [f32; 3],
    pub vitesse: [f32; 3],
    pub eau: c_int,
}

#[repr(C)]
pub struct CreationFenetre {
    pub taille: c_int,
    pub gauche: c_int,
    pub haut: c_int,
    pub droite: c_int,
    pub bas: c_int,
    pub visible: c_int,
    pub dessin: extern "C" fn(Fenetre, *mut c_void),
    pub clic: extern "C" fn(Fenetre, c_int, c_int, c_int, *mut c_void) -> c_int,
    pub touche: extern "C" fn(Fenetre, c_char, c_int, c_char, *mut c_void, c_int),
    pub curseur: extern "C" fn(Fenetre, c_int, c_int, *mut c_void) -> c_int,
    pub molette: extern "C" fn(Fenetre, c_int, c_int, c_int, c_int, *mut c_void) -> c_int,
    pub refcon: *mut c_void,
    pub decoration: c_int,
    pub couche: c_int,
    pub clic_droit: extern "C" fn(Fenetre, c_int, c_int, c_int, *mut c_void) -> c_int,
}

pub type Boucle = extern "C" fn(f32, f32, c_int, *mut c_void) -> f32;

extern "C" {
    pub fn XPLMDebugString(s: *const c_char);
    pub fn XPLMEnableFeature(nom: *const c_char, actif: c_int);
    pub fn XPLMGetSystemPath(sortie: *mut c_char);
    pub fn XPLMGetMyID() -> c_int;
    pub fn XPLMGetPluginInfo(
        id: c_int, nom: *mut c_char, chemin: *mut c_char, sig: *mut c_char, desc: *mut c_char,
    );

    pub fn XPLMRegisterFlightLoopCallback(f: Boucle, intervalle: f32, r: *mut c_void);
    pub fn XPLMUnregisterFlightLoopCallback(f: Boucle, r: *mut c_void);

    pub fn XPLMFindDataRef(nom: *const c_char) -> DataRef;
    pub fn XPLMGetDatai(d: DataRef) -> c_int;
    pub fn XPLMGetDataf(d: DataRef) -> f32;
    pub fn XPLMGetDatad(d: DataRef) -> f64;
    pub fn XPLMGetDatavf(d: DataRef, v: *mut f32, debut: c_int, n: c_int) -> c_int;
    pub fn XPLMGetDatab(d: DataRef, v: *mut c_void, debut: c_int, n: c_int) -> c_int;

    pub fn XPLMRegisterDataAccessor(
        nom: *const c_char, genre: c_int, ecriture: c_int,
        lire_i: Rappel, ecrire_i: Rappel,
        lire_f: Option<extern "C" fn(*mut c_void) -> f32>, ecrire_f: Rappel,
        lire_d: Rappel, ecrire_d: Rappel, lire_vi: Rappel, ecrire_vi: Rappel,
        lire_vf: Rappel, ecrire_vf: Rappel, lire_b: Rappel, ecrire_b: Rappel,
        r1: *mut c_void, r2: *mut c_void,
    ) -> DataRef;
    pub fn XPLMUnregisterDataAccessor(d: DataRef);

    pub fn XPLMLoadObject(chemin: *const c_char) -> Objet;
    pub fn XPLMUnloadObject(o: Objet);
    pub fn XPLMCreateInstance(o: Objet, datarefs: *const *const c_char) -> Instance;
    pub fn XPLMDestroyInstance(i: Instance);
    pub fn XPLMInstanceSetPosition(i: Instance, position: *const InfoDessin, valeurs: *const f32);

    pub fn XPLMWorldToLocal(lat: f64, lon: f64, alt: f64, x: *mut f64, y: *mut f64, z: *mut f64);
    pub fn XPLMCreateProbe(genre: c_int) -> Sonde;
    pub fn XPLMDestroyProbe(s: Sonde);
    pub fn XPLMProbeTerrainXYZ(s: Sonde, x: f32, y: f32, z: f32, info: *mut InfoSonde) -> c_int;

    pub fn XPLMFindPluginsMenu() -> Menu;
    pub fn XPLMAppendMenuItem(m: Menu, nom: *const c_char, r: *mut c_void, _: c_int) -> c_int;
    pub fn XPLMCreateMenu(
        nom: *const c_char, parent: Menu, element: c_int,
        f: extern "C" fn(*mut c_void, *mut c_void), r: *mut c_void,
    ) -> Menu;
    pub fn XPLMDestroyMenu(m: Menu);

    pub fn XPLMCreateWindowEx(c: *mut CreationFenetre) -> Fenetre;
    pub fn XPLMDestroyWindow(f: Fenetre);
    pub fn XPLMSetWindowTitle(f: Fenetre, titre: *const c_char);
    pub fn XPLMSetWindowIsVisible(f: Fenetre, v: c_int);
    pub fn XPLMGetWindowIsVisible(f: Fenetre) -> c_int;
    pub fn XPLMGetWindowGeometry(
        f: Fenetre, g: *mut c_int, h: *mut c_int, d: *mut c_int, b: *mut c_int,
    );
    pub fn XPLMGetScreenBoundsGlobal(g: *mut c_int, h: *mut c_int, d: *mut c_int, b: *mut c_int);
    pub fn XPLMDrawString(
        couleur: *mut f32, x: c_int, y: c_int, texte: *const c_char, retour: *mut c_int, police: c_int,
    );
}

pub fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}

pub fn journal(s: &str) {
    unsafe { XPLMDebugString(c(&format!("VolEnsemble: {s}\n")).as_ptr()) }
}

/// Dataref tolérant : absent, il se lit à zéro et ignore les écritures.
#[derive(Clone, Copy)]
pub struct D(DataRef);

impl D {
    pub fn trouver(nom: &str) -> D {
        let d = unsafe { XPLMFindDataRef(c(nom).as_ptr()) };
        if d.is_null() {
            journal(&format!("dataref absent : {nom}"));
        }
        D(d)
    }
    pub fn i(self) -> i32 {
        if self.0.is_null() { 0 } else { unsafe { XPLMGetDatai(self.0) } }
    }
    pub fn f(self) -> f32 {
        if self.0.is_null() { 0.0 } else { unsafe { XPLMGetDataf(self.0) } }
    }
    pub fn d(self) -> f64 {
        if self.0.is_null() { 0.0 } else { unsafe { XPLMGetDatad(self.0) } }
    }
    pub fn premier(self) -> f32 {
        let mut v = 0.0;
        if !self.0.is_null() {
            unsafe { XPLMGetDatavf(self.0, &mut v, 0, 1) };
        }
        v
    }
    pub fn texte(self) -> String {
        let mut t = [0u8; 40];
        if !self.0.is_null() {
            unsafe { XPLMGetDatab(self.0, t.as_mut_ptr().cast(), 0, 40) };
        }
        t.iter().take_while(|&&o| o != 0).map(|&o| o as char).collect()
    }
}

/// Crée un dataref décimal ; chaque instance fournit ensuite sa propre valeur.
pub fn creer_dataref(nom: &str) -> DataRef {
    extern "C" fn zero(_: *mut c_void) -> f32 {
        0.0
    }
    const DECIMAL: c_int = 2;
    unsafe {
        XPLMRegisterDataAccessor(
            c(nom).as_ptr(), DECIMAL, 0, None, None, Some(zero), None, None, None, None, None, None,
            None, None, None, null_mut(), null_mut(),
        )
    }
}

pub fn vers_local(lat: f64, lon: f64, alt: f64) -> [f64; 3] {
    let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
    unsafe { XPLMWorldToLocal(lat, lon, alt, &mut x, &mut y, &mut z) };
    [x, y, z]
}

pub fn chemin_plugin() -> std::path::PathBuf {
    let mut t = [0u8; 1024];
    unsafe {
        XPLMGetPluginInfo(
            XPLMGetMyID(), null_mut(), t.as_mut_ptr().cast(), null_mut(), null_mut(),
        )
    };
    chemin(&t)
}

pub fn chemin_xplane() -> std::path::PathBuf {
    let mut t = [0u8; 1024];
    unsafe { XPLMGetSystemPath(t.as_mut_ptr().cast()) };
    chemin(&t)
}

fn chemin(t: &[u8]) -> std::path::PathBuf {
    let fin = t.iter().position(|&o| o == 0).unwrap_or(t.len());
    String::from_utf8_lossy(&t[..fin]).into_owned().into()
}
