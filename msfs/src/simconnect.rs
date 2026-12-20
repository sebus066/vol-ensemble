//! Accès à SimConnect, la bibliothèque officielle pour dialoguer avec Flight Simulator.
//! Elle est chargée au lancement, car elle est fournie avec le SDK et non avec Windows.
use std::{
    ffi::{c_char, c_void, CString},
    path::PathBuf,
    ptr::null_mut,
};

pub type Hresult = i32;
pub type Poignee = *mut c_void;

pub const F64: u32 = 4;
pub const TEXTE256: u32 = 9;
pub const INUTILISE: u32 = u32::MAX;
pub const IMAGE: u32 = 2;
pub const SECONDE: u32 = 4;
pub const MOI: u32 = 0;

pub mod recu {
    pub const EXCEPTION: u32 = 1;
    pub const OUVERT: u32 = 2;
    pub const FIN: u32 = 3;
    pub const EVENEMENT: u32 = 4;
    pub const DONNEES: u32 = 8;
    pub const OBJET_CREE: u32 = 12;
    pub const LIEU: u32 = 28;
    pub const LIEU_FIN: u32 = 29;
    pub const LIEUX: u32 = 30;
}

/// SIMCONNECT_DATA_INITPOSITION : degrés, pieds, nœuds.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PositionInitiale {
    pub lat: f64,
    pub lon: f64,
    pub alt: f64,
    pub tangage: f64,
    pub roulis: f64,
    pub cap: f64,
    pub au_sol: u32,
    pub vitesse: u32,
}

macro_rules! fonctions {
    ($($champ:ident : $nom:literal ($($t:ty),*);)*) => {
        struct Fonctions { $($champ: unsafe extern "system" fn($($t),*) -> Hresult,)* }
        impl Fonctions {
            unsafe fn charger(b: Poignee) -> Result<Self, String> {
                Ok(Fonctions { $($champ: {
                    let p = systeme::symbole(b, $nom);
                    if p.is_null() {
                        return Err(format!("{} manque dans SimConnect.dll", $nom));
                    }
                    std::mem::transmute::<*mut c_void, unsafe extern "system" fn($($t),*) -> Hresult>(p)
                },)* })
            }
        }
    };
}

fonctions! {
    ouvrir: "SimConnect_Open" (*mut Poignee, *const c_char, *mut c_void, u32, *mut c_void, u32);
    fermer: "SimConnect_Close" (Poignee);
    suivant: "SimConnect_GetNextDispatch" (Poignee, *mut *const u8, *mut u32);
    dernier_envoi: "SimConnect_GetLastSentPacketID" (Poignee, *mut u32);
    definir: "SimConnect_AddToDataDefinition" (Poignee, u32, *const c_char, *const c_char, u32, f32, u32);
    demander: "SimConnect_RequestDataOnSimObject" (Poignee, u32, u32, u32, u32, u32, u32, u32, u32);
    ecrire: "SimConnect_SetDataOnSimObject" (Poignee, u32, u32, u32, u32, u32, *const c_void);
    nommer: "SimConnect_MapClientEventToSimEvent" (Poignee, u32, *const c_char);
    emettre: "SimConnect_TransmitClientEvent" (Poignee, u32, u32, u32, u32, u32);
    abonner: "SimConnect_SubscribeToSystemEvent" (Poignee, u32, *const c_char);
    creer: "SimConnect_AICreateNonATCAircraft" (Poignee, *const c_char, *const c_char, PositionInitiale, u32);
    liberer: "SimConnect_AIReleaseControl" (Poignee, u32, u32);
    retirer: "SimConnect_AIRemoveObject" (Poignee, u32, u32);
}

type CreerEx1 = unsafe extern "system" fn(
    Poignee, *const c_char, *const c_char, *const c_char, PositionInitiale, u32,
) -> Hresult;
type DefinirLieu = unsafe extern "system" fn(Poignee, u32, *const c_char) -> Hresult;
type DemanderLieu = unsafe extern "system" fn(Poignee, u32, u32, *const c_char, *const c_char) -> Hresult;
type Lister = unsafe extern "system" fn(Poignee, u32, u32) -> Hresult;

pub struct Bibliotheque {
    f: Fonctions,
    /// Fonctions propres à MSFS 2024.
    creer_ex1: Option<CreerEx1>,
    lister: Option<Lister>,
    /// Absentes des premières versions de SimConnect.
    definir_lieu: Option<DefinirLieu>,
    demander_lieu: Option<DemanderLieu>,
}

fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}

/// Titre de l'avion et nom de la livrée (vide si inconnu ou sans objet).
pub type Modele = (String, String);

impl Bibliotheque {
    pub fn charger() -> Result<Bibliotheque, String> {
        let a_cote = std::env::current_exe()
            .ok()
            .and_then(|e| Some(e.parent()?.join(systeme::FICHIER)))
            .unwrap_or_default();
        let mut chemins = vec![a_cote];
        for sdk in ["MSFS 2024 SDK", "MSFS SDK"] {
            for disque in ["C:", "D:", "E:"] {
                chemins.push(PathBuf::from(format!(r"{disque}\{sdk}\SimConnect SDK\lib\SimConnect.dll")));
            }
        }
        let chemin = chemins.iter().find(|p| p.is_file()).ok_or(
            "SimConnect.dll est introuvable. Copiez ce fichier à côté de ce programme (voir LISEZMOI.txt).",
        )?;
        unsafe {
            let b = systeme::charger(&chemin.to_string_lossy());
            if b.is_null() {
                return Err(format!("{} ne se charge pas (il faut la version 64 bits)", chemin.display()));
            }
            let facultatif = |nom| Some(systeme::symbole(b, nom)).filter(|p| !p.is_null());
            Ok(Bibliotheque {
                f: Fonctions::charger(b)?,
                creer_ex1: facultatif("SimConnect_AICreateNonATCAircraft_EX1")
                    .map(|p| std::mem::transmute::<*mut c_void, CreerEx1>(p)),
                lister: facultatif("SimConnect_EnumerateSimObjectsAndLiveries")
                    .map(|p| std::mem::transmute::<*mut c_void, Lister>(p)),
                definir_lieu: facultatif("SimConnect_AddToFacilityDefinition")
                    .map(|p| std::mem::transmute::<*mut c_void, DefinirLieu>(p)),
                demander_lieu: facultatif("SimConnect_RequestFacilityData")
                    .map(|p| std::mem::transmute::<*mut c_void, DemanderLieu>(p)),
            })
        }
    }

    /// `None` tant que le simulateur n'est pas lancé.
    pub fn ouvrir(&self) -> Option<Liaison<'_>> {
        let mut h = null_mut();
        let r = unsafe { (self.f.ouvrir)(&mut h, c("Vol ensemble").as_ptr(), null_mut(), 0, null_mut(), 0) };
        (r >= 0 && !h.is_null()).then_some(Liaison { b: self, h })
    }
}

pub struct Liaison<'a> {
    b: &'a Bibliotheque,
    h: Poignee,
}

impl Liaison<'_> {
    /// Message suivant, recopié. L'erreur signale la perte du simulateur.
    pub fn suivant(&self) -> Option<Message> {
        let (mut p, mut n) = (std::ptr::null(), 0u32);
        let r = unsafe { (self.b.f.suivant)(self.h, &mut p, &mut n) };
        if r < 0 || p.is_null() || n < 12 {
            return None;
        }
        Some(Message(unsafe { std::slice::from_raw_parts(p, n as usize) }.to_vec()))
    }

    /// Numéro du dernier appel, rappelé dans les exceptions qu'il provoque.
    pub fn dernier_envoi(&self) -> u32 {
        let mut id = 0;
        unsafe { (self.b.f.dernier_envoi)(self.h, &mut id) };
        id
    }

    pub fn definir(&self, def: u32, variable: &str, unite: &str) {
        unsafe { (self.b.f.definir)(self.h, def, c(variable).as_ptr(), c(unite).as_ptr(), F64, 0.0, INUTILISE) };
    }

    pub fn definir_texte(&self, def: u32, variable: &str) {
        unsafe { (self.b.f.definir)(self.h, def, c(variable).as_ptr(), std::ptr::null(), TEXTE256, 0.0, INUTILISE) };
    }

    pub fn demander(&self, requete: u32, def: u32, objet: u32, periode: u32) {
        unsafe { (self.b.f.demander)(self.h, requete, def, objet, periode, 0, 0, 0, 0) };
    }

    pub fn ecrire(&self, def: u32, objet: u32, valeurs: &[f64]) {
        let taille = std::mem::size_of_val(valeurs) as u32;
        unsafe { (self.b.f.ecrire)(self.h, def, objet, 0, 0, taille, valeurs.as_ptr().cast()) };
    }

    pub fn nommer(&self, evenement: u32, nom: &str) {
        unsafe { (self.b.f.nommer)(self.h, evenement, c(nom).as_ptr()) };
    }

    pub fn emettre(&self, objet: u32, evenement: u32, valeur: u32) {
        const PRIORITE_HAUTE: u32 = 1;
        const GROUPE_EST_PRIORITE: u32 = 0x10;
        unsafe { (self.b.f.emettre)(self.h, objet, evenement, valeur, PRIORITE_HAUTE, GROUPE_EST_PRIORITE) };
    }

    pub fn abonner(&self, evenement: u32, nom: &str) {
        unsafe { (self.b.f.abonner)(self.h, evenement, c(nom).as_ptr()) };
    }

    pub fn creer(&self, (titre, livree): &Modele, immat: &str, p: PositionInitiale, requete: u32, msfs2024: bool) {
        let (titre, livree, immat) = (c(titre), c(livree), c(immat));
        unsafe {
            match self.b.creer_ex1.filter(|_| msfs2024) {
                Some(f) => f(self.h, titre.as_ptr(), livree.as_ptr(), immat.as_ptr(), p, requete),
                None => (self.b.f.creer)(self.h, titre.as_ptr(), immat.as_ptr(), p, requete),
            }
        };
    }

    /// Demande la liste des avions installés (MSFS 2024 seulement).
    pub fn lister(&self, requete: u32) {
        const AVIONS: u32 = 2;
        if let Some(f) = self.b.lister {
            unsafe { f(self.h, requete, AVIONS) };
        }
    }

    /// Champ à recevoir pour un aérodrome ou un point. Faux si SimConnect ne sait pas le faire.
    pub fn definir_lieu(&self, def: u32, champ: &str) -> bool {
        self.b.definir_lieu.is_some_and(|f| unsafe { f(self.h, def, c(champ).as_ptr()) } >= 0)
    }

    pub fn demander_lieu(&self, def: u32, requete: u32, nom: &str) {
        if let Some(f) = self.b.demander_lieu {
            unsafe { f(self.h, def, requete, c(nom).as_ptr(), c"".as_ptr()) };
        }
    }

    pub fn liberer(&self, objet: u32, requete: u32) {
        unsafe { (self.b.f.liberer)(self.h, objet, requete) };
    }

    pub fn retirer(&self, objet: u32, requete: u32) {
        unsafe { (self.b.f.retirer)(self.h, objet, requete) };
    }
}

impl Drop for Liaison<'_> {
    fn drop(&mut self) {
        unsafe { (self.b.f.fermer)(self.h) };
    }
}

pub struct Message(pub Vec<u8>);

impl Message {
    /// Entier 32 bits à la position `i` (en octets), 0 s'il dépasse.
    pub fn u32(&self, i: usize) -> u32 {
        self.0.get(i..i + 4).map_or(0, |o| u32::from_le_bytes(o.try_into().unwrap()))
    }
    pub fn f64(&self, i: usize) -> f64 {
        self.0.get(i..i + 8).map_or(0.0, |o| f64::from_le_bytes(o.try_into().unwrap()))
    }
    /// Texte de 8 caractères au plus.
    pub fn court(&self, i: usize) -> String {
        let o = self.0.get(i..(i + 8).min(self.0.len())).unwrap_or(&[]);
        String::from_utf8_lossy(&o[..o.iter().position(|&x| x == 0).unwrap_or(o.len())]).trim().into()
    }
    pub fn genre(&self) -> u32 {
        self.u32(8)
    }
    pub fn requete(&self) -> u32 {
        self.u32(12)
    }
    /// Contenu d'un message DONNEES.
    pub fn valeurs<const N: usize>(&self) -> Option<[f64; N]> {
        let octets = self.0.get(40..40 + 8 * N)?;
        let mut v = [0.0; N];
        for (v, o) in v.iter_mut().zip(octets.chunks_exact(8)) {
            *v = f64::from_le_bytes(o.try_into().unwrap());
        }
        v.iter().all(|x| x.is_finite()).then_some(v)
    }
    pub fn texte(&self, i: usize) -> String {
        let o = self.0.get(i..(i + 256).min(self.0.len())).unwrap_or(&[]);
        String::from_utf8_lossy(&o[..o.iter().position(|&x| x == 0).unwrap_or(o.len())]).into_owned()
    }
    /// Titres et livrées contenus dans une réponse à `lister`.
    pub fn modeles(&self) -> Vec<Modele> {
        const ENTETE: usize = 28;
        let n = self.u32(16) as usize;
        if n == 0 || self.0.len() < ENTETE + 512 * n {
            return vec![];
        }
        let pas = (self.0.len() - ENTETE) / n;
        let modele = |i| (self.texte(ENTETE + i * pas), self.texte(ENTETE + i * pas + 256));
        (0..n).map(modele).filter(|(t, _)| !t.is_empty()).collect()
    }
}

#[cfg(windows)]
mod systeme {
    use super::*;
    pub const FICHIER: &str = "SimConnect.dll";
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(nom: *const u16) -> Poignee;
        fn GetProcAddress(b: Poignee, nom: *const c_char) -> Poignee;
    }
    pub unsafe fn charger(chemin: &str) -> Poignee {
        let large: Vec<u16> = chemin.encode_utf16().chain([0]).collect();
        LoadLibraryW(large.as_ptr())
    }
    pub unsafe fn symbole(b: Poignee, nom: &str) -> Poignee {
        GetProcAddress(b, c(nom).as_ptr())
    }
}

/// Hors Windows, sert uniquement à tester avec le faux SimConnect.
#[cfg(not(windows))]
mod systeme {
    use super::*;
    pub const FICHIER: &str = "libfaux_simconnect.dylib";
    extern "C" {
        fn dlopen(nom: *const c_char, mode: i32) -> Poignee;
        fn dlsym(b: Poignee, nom: *const c_char) -> Poignee;
    }
    pub unsafe fn charger(chemin: &str) -> Poignee {
        dlopen(c(chemin).as_ptr(), 2)
    }
    pub unsafe fn symbole(b: Poignee, nom: &str) -> Poignee {
        dlsym(b, c(nom).as_ptr())
    }
}
