//! Faux SimConnect pour tester le programme MSFS sans Flight Simulator.
//! Simule un A320 posé à Perpignan et journalise ce que le programme demande.
#![allow(non_snake_case, clippy::missing_safety_doc, clippy::too_many_arguments)]
use std::{
    collections::{HashMap, VecDeque},
    ffi::{c_char, c_void, CStr},
    sync::Mutex,
    time::{Duration, Instant},
};

#[repr(C)]
pub struct Position {
    lat: f64, lon: f64, alt: f64, tangage: f64, roulis: f64, cap: f64, au_sol: u32, vitesse: u32,
}

#[derive(Default)]
struct Sim {
    file: VecDeque<Vec<u8>>,
    courant: Vec<u8>,
    envoi: u32,
    definitions: HashMap<u32, Vec<String>>,
    demandes: Vec<(u32, u32, u32)>,
    objets: HashMap<u32, Vec<f64>>,
    image: Option<Instant>,
    trace: Option<Instant>,
}

static SIM: Mutex<Option<Sim>> = Mutex::new(None);

fn avec<T>(f: impl FnOnce(&mut Sim) -> T) -> T {
    let mut g = SIM.lock().unwrap();
    let s = g.get_or_insert_with(Sim::default);
    s.envoi += 1;
    f(s)
}
unsafe fn t(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
}
fn message(id: u32, corps: &[u8]) -> Vec<u8> {
    let mut m = vec![];
    for v in [12 + corps.len() as u32, 6, id] {
        m.extend(v.to_le_bytes());
    }
    m.extend(corps);
    m
}
fn mots(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}
fn fixe(s: &str) -> Vec<u8> {
    let mut v = s.as_bytes().to_vec();
    v.resize(256, 0);
    v
}

fn valeur(nom: &str) -> f64 {
    match nom {
        "PLANE LATITUDE" => 42.7400,
        "PLANE LONGITUDE" => 2.8700,
        "PLANE ALTITUDE" => 43.5,
        "STATIC CG TO GROUND" => 3.5,
        "GROUND ALTITUDE" => 40.0,
        "PLANE HEADING DEGREES TRUE" => 330.0,
        "SIM ON GROUND" | "LIGHT BEACON" | "LIGHT NAV" | "GEAR TOTAL PCT EXTENDED" | "IS GEAR RETRACTABLE" => 1.0,
        _ => 0.0,
    }
}

#[no_mangle]
pub unsafe extern "system" fn SimConnect_Open(
    h: *mut *mut c_void, _: *const c_char, _: *mut c_void, _: u32, _: *mut c_void, _: u32,
) -> i32 {
    *h = 1 as _;
    avec(|s| {
        *s = Sim::default();
        let mut corps = fixe("Faux Flight Simulator");
        corps.extend(mots(&[12, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        s.file.push_back(message(2, &corps));
    });
    0
}
#[no_mangle]
pub extern "system" fn SimConnect_Close(_: *mut c_void) -> i32 { 0 }
#[no_mangle]
pub unsafe extern "system" fn SimConnect_GetLastSentPacketID(_: *mut c_void, id: *mut u32) -> i32 {
    *id = SIM.lock().unwrap().as_ref().unwrap().envoi;
    0
}
#[no_mangle]
pub unsafe extern "system" fn SimConnect_GetNextDispatch(_: *mut c_void, p: *mut *const u8, n: *mut u32) -> i32 {
    let mut g = SIM.lock().unwrap();
    let s = g.as_mut().unwrap();
    if s.image.is_none_or(|i| i.elapsed() > Duration::from_millis(16)) {
        s.image = Some(Instant::now());
        for (requete, def, objet) in &s.demandes {
            let mut corps = mots(&[*requete, *objet, *def, 0, 1, 1, s.definitions[def].len() as u32]);
            for nom in &s.definitions[def] {
                match nom.as_str() {
                    "TITLE" => corps.extend(fixe("A320neo Faux")),
                    "LIVERY NAME" => corps.extend(fixe("Maison")),
                    "ATC MODEL" => corps.extend(fixe("TT:ATCCOM.AC_MODEL_A20N.0.text")),
                    n => corps.extend(valeur(n).to_le_bytes()),
                }
            }
            s.file.push_back(message(8, &corps));
        }
        if s.trace.is_none_or(|i| i.elapsed() > Duration::from_secs(2)) && !s.objets.is_empty() {
            s.trace = Some(Instant::now());
            eprintln!("[sim] positions {:?}", s.objets);
        }
    }
    match s.file.pop_front() {
        Some(m) => {
            s.courant = m;
            *p = s.courant.as_ptr();
            *n = s.courant.len() as u32;
            0
        }
        None => -1,
    }
}
#[no_mangle]
pub unsafe extern "system" fn SimConnect_AddToDataDefinition(
    _: *mut c_void, def: u32, nom: *const c_char, _: *const c_char, _: u32, _: f32, _: u32,
) -> i32 {
    avec(|s| s.definitions.entry(def).or_default().push(t(nom)));
    0
}
#[no_mangle]
pub extern "system" fn SimConnect_RequestDataOnSimObject(
    _: *mut c_void, requete: u32, def: u32, objet: u32, _: u32, _: u32, _: u32, _: u32, _: u32,
) -> i32 {
    avec(|s| s.demandes.push((requete, def, objet)));
    0
}
#[no_mangle]
pub unsafe extern "system" fn SimConnect_SetDataOnSimObject(
    _: *mut c_void, def: u32, objet: u32, _: u32, _: u32, taille: u32, p: *const f64,
) -> i32 {
    avec(|s| {
        assert_eq!(taille as usize, 8 * s.definitions[&def].len());
        assert!(s.objets.contains_key(&objet), "objet inconnu");
        s.objets.insert(objet, std::slice::from_raw_parts(p, taille as usize / 8).to_vec());
    });
    0
}
#[no_mangle]
pub unsafe extern "system" fn SimConnect_MapClientEventToSimEvent(_: *mut c_void, _: u32, _: *const c_char) -> i32 {
    avec(|_| 0)
}
#[no_mangle]
pub extern "system" fn SimConnect_TransmitClientEvent(_: *mut c_void, o: u32, ev: u32, v: u32, _: u32, _: u32) -> i32 {
    eprintln!("[sim] objet {o} événement {ev} = {v}");
    avec(|_| 0)
}
#[no_mangle]
pub extern "system" fn SimConnect_SubscribeToSystemEvent(_: *mut c_void, _: u32, _: *const c_char) -> i32 {
    avec(|_| 0)
}
#[no_mangle]
pub unsafe extern "system" fn SimConnect_AICreateNonATCAircraft(
    h: *mut c_void, titre: *const c_char, immat: *const c_char, p: Position, requete: u32,
) -> i32 {
    SimConnect_AICreateNonATCAircraft_EX1(h, titre, c"".as_ptr(), immat, p, requete)
}
/// Seul « Cessna 172 bis » se crée, pour vérifier le passage au modèle suivant.
#[no_mangle]
pub unsafe extern "system" fn SimConnect_AICreateNonATCAircraft_EX1(
    _: *mut c_void, titre: *const c_char, livree: *const c_char, immat: *const c_char, p: Position, requete: u32,
) -> i32 {
    let titre = t(titre);
    eprintln!(
        "[sim] créer « {titre} » livrée « {} » {} en {:.4} {:.4} {:.0} ft cap {:.0} sol {} vitesse {} ({:.1} {:.1})",
        t(livree), t(immat), p.lat, p.lon, p.alt, p.cap, p.au_sol, p.vitesse, p.tangage, p.roulis
    );
    avec(|s| {
        let m = if titre == "Cessna 172 bis" || titre == "Skyhawk 1" {
            let objet = 1000 + requete;
            s.objets.insert(objet, vec![]);
            message(12, &mots(&[requete, objet]))
        } else {
            message(1, &mots(&[22, s.envoi, 0]))
        };
        s.file.push_back(m);
    });
    0
}
#[no_mangle]
pub extern "system" fn SimConnect_EnumerateSimObjectsAndLiveries(_: *mut c_void, requete: u32, _: u32) -> i32 {
    avec(|s| {
        let mut corps = mots(&[requete, 2, 0, 1]);
        for titre in ["Skyhawk 1", "Cessna 172 bis"] {
            corps.extend(fixe(titre));
            corps.extend(fixe("Livrée"));
        }
        s.file.push_back(message(38, &corps));
    });
    0
}
#[no_mangle]
pub extern "system" fn SimConnect_AIReleaseControl(_: *mut c_void, o: u32, _: u32) -> i32 {
    eprintln!("[sim] libérer {o}");
    avec(|_| 0)
}
#[no_mangle]
pub extern "system" fn SimConnect_AIRemoveObject(_: *mut c_void, o: u32, _: u32) -> i32 {
    eprintln!("[sim] retirer {o}");
    avec(|s| {
        s.objets.remove(&o);
        s.demandes.retain(|d| d.2 != o);
    });
    0
}
