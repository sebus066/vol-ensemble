//! Plans de vol reçus du groupe, écrits au format PLN que Flight Simulator sait charger,
//! et procédures des aérodromes. Tout est cherché dans les données du simulateur.
use crate::simconnect::{recu, Liaison, Message};
use commun::{
    fms::{self, Plan, Point},
    procedures::{self, Choix, Procedure, Terrain},
    suivi::decalage_m,
};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
    time::{Duration, Instant},
};

const DEF_AERODROME: u32 = 10;
const DEF_POINT: u32 = 11;
const DEF_VOR: u32 = 12;
const DEF_NDB: u32 = 13;
/// Loin des requêtes des avions.
const REQ_PLAN: u32 = 1_000_000;
/// Un point inconnu peut rester sans réponse.
const PATIENCE: Duration = Duration::from_secs(6);
const ECART_M: f64 = 3.0 * 1852.0;

const AERODROME: &[&str] = &[
    "OPEN AIRPORT", "ALTITUDE",
    "OPEN RUNWAY", "PRIMARY_NUMBER", "PRIMARY_DESIGNATOR", "SECONDARY_NUMBER", "SECONDARY_DESIGNATOR", "CLOSE RUNWAY",
    "OPEN DEPARTURE", "NAME",
    "OPEN APPROACH_LEG", "FIX_ICAO", "CLOSE APPROACH_LEG",
    "OPEN RUNWAY_TRANSITION", "RUNWAY_NUMBER", "RUNWAY_DESIGNATOR",
    "OPEN APPROACH_LEG", "FIX_ICAO", "CLOSE APPROACH_LEG", "CLOSE RUNWAY_TRANSITION",
    "OPEN ENROUTE_TRANSITION", "NAME", "CLOSE ENROUTE_TRANSITION", "CLOSE DEPARTURE",
    "OPEN ARRIVAL", "NAME",
    "OPEN APPROACH_LEG", "FIX_ICAO", "CLOSE APPROACH_LEG",
    "OPEN RUNWAY_TRANSITION", "RUNWAY_NUMBER", "RUNWAY_DESIGNATOR",
    "OPEN APPROACH_LEG", "FIX_ICAO", "CLOSE APPROACH_LEG", "CLOSE RUNWAY_TRANSITION",
    "OPEN ENROUTE_TRANSITION", "NAME", "CLOSE ENROUTE_TRANSITION", "CLOSE ARRIVAL",
    "CLOSE AIRPORT",
];
const POINT: &[&str] = &["OPEN WAYPOINT", "LATITUDE", "LONGITUDE", "TYPE", "REGION", "CLOSE WAYPOINT"];
const VOR: &[&str] = &["OPEN VOR", "VOR_LATITUDE", "VOR_LONGITUDE", "CLOSE VOR"];
const NDB: &[&str] = &["OPEN NDB", "LATITUDE", "LONGITUDE", "CLOSE NDB"];

/// SIMCONNECT_FACILITY_DATA_TYPE
mod genre {
    pub const AERODROME: u32 = 0;
    pub const PISTE: u32 = 1;
    pub const BRANCHE: u32 = 7;
    pub const DEPART: u32 = 10;
    pub const ARRIVEE: u32 = 11;
    pub const PAR_PISTE: u32 = 12;
    pub const TRANSITION: u32 = 13;
}

pub fn definir(sim: &Liaison) -> bool {
    [(DEF_AERODROME, AERODROME), (DEF_POINT, POINT), (DEF_VOR, VOR), (DEF_NDB, NDB)]
        .into_iter()
        .all(|(def, champs)| champs.iter().all(|c| sim.definir_lieu(def, c)))
}

/// Point connu du simulateur : genre ('V', 'N' ou 'W'), région et position.
#[derive(Clone, Debug, PartialEq)]
struct Connu {
    genre: char,
    region: String,
    lat: f64,
    lon: f64,
}

#[derive(Default)]
struct Attente {
    aerodrome: Option<String>,
    point: Option<usize>,
    envoi: u32,
    recus: Vec<Message>,
    fini: bool,
}

/// Une demande du groupe en cours : des requêtes au simulateur, puis une réponse.
pub struct Travail {
    plan: Option<Plan>,
    attentes: HashMap<u32, Attente>,
    debut: Instant,
}

pub enum Fini {
    Procedures(String, String),
    Plan(Plan, HashMap<String, Aerodrome>, Vec<Option<Lieu>>),
}

pub struct Lieu(Connu);

#[derive(Debug, Default)]
pub struct Aerodrome {
    terrain: Terrain,
    altitude: f64,
}

impl Travail {
    pub fn procedures(sim: &Liaison, requete: &mut u32, terrain: &str) -> Travail {
        let mut t = Travail { plan: None, attentes: HashMap::new(), debut: Instant::now() };
        t.aerodrome(sim, requete, terrain);
        t
    }

    pub fn plan(sim: &Liaison, requete: &mut u32, plan: Plan) -> Travail {
        let mut t = Travail { plan: None, attentes: HashMap::new(), debut: Instant::now() };
        if let [depart, route @ .., arrivee] = plan.points.as_slice() {
            t.aerodrome(sim, requete, &depart.nom);
            if arrivee.nom != depart.nom {
                t.aerodrome(sim, requete, &arrivee.nom);
            }
            for (i, p) in route.iter().enumerate() {
                // Les points ajoutés à la main sur la carte n'ont pas de nom officiel.
                if !(2..=5).contains(&p.nom.len()) || !p.nom.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
                    continue;
                }
                let defs: &[u32] = if p.nom.len() <= 3 { &[DEF_POINT, DEF_VOR, DEF_NDB] } else { &[DEF_POINT] };
                for def in defs {
                    t.demander(sim, requete, *def, &p.nom, Attente { point: Some(i), ..Attente::default() });
                }
            }
        }
        t.plan = Some(plan);
        t
    }

    fn aerodrome(&mut self, sim: &Liaison, requete: &mut u32, nom: &str) {
        self.demander(sim, requete, DEF_AERODROME, nom, Attente { aerodrome: Some(nom.into()), ..Attente::default() });
    }

    fn demander(&mut self, sim: &Liaison, requete: &mut u32, def: u32, nom: &str, mut a: Attente) {
        *requete += 1;
        sim.demander_lieu(def, REQ_PLAN + *requete, nom);
        a.envoi = sim.dernier_envoi();
        self.attentes.insert(REQ_PLAN + *requete, a);
    }

    /// Garde le message s'il répond à ce travail, le rend sinon.
    pub fn recevoir(&mut self, m: Message) -> Option<Message> {
        let attente = match m.genre() {
            recu::EXCEPTION => self.attentes.values_mut().find(|a| a.envoi == m.u32(16)),
            recu::LIEU | recu::LIEU_FIN | recu::LIEUX => self.attentes.get_mut(&m.requete()),
            _ => None,
        };
        let Some(a) = attente else { return Some(m) };
        a.fini |= match m.genre() {
            recu::LIEU => false,
            recu::LIEUX => m.u32(20) + 1 >= m.u32(24),
            _ => true,
        };
        a.recus.push(m);
        None
    }

    pub fn pret(&self) -> bool {
        self.attentes.values().all(|a| a.fini) || self.debut.elapsed() > PATIENCE
    }

    pub fn finir(self) -> Fini {
        let mut aerodromes = HashMap::new();
        let mut lieux: Vec<Option<Lieu>> = vec![];
        let route = self.plan.as_ref().and_then(|p| p.points.get(1..p.points.len().saturating_sub(1))).unwrap_or(&[]);
        lieux.resize_with(route.len(), || None);
        for a in self.attentes.into_values() {
            if let Some(nom) = a.aerodrome {
                aerodromes.insert(nom, lire_aerodrome(&a.recus));
            } else if let Some(i) = a.point {
                let p = &route[i];
                for c in a.recus.iter().flat_map(lire_points) {
                    let (n, e) = decalage_m((p.lat, p.lon), (c.lat, c.lon));
                    // À cet endroit, le VOR est préféré au point, et le point au NDB.
                    let rang = |c: &Connu| "VWN".find(c.genre);
                    if n.hypot(e) < ECART_M && lieux[i].as_ref().is_none_or(|l| rang(&c) < rang(&l.0)) {
                        lieux[i] = Some(Lieu(c));
                    }
                }
            }
        }
        match self.plan {
            Some(plan) => Fini::Plan(plan, aerodromes, lieux),
            None => {
                let (nom, a) = aerodromes.into_iter().next().unwrap_or_default();
                Fini::Procedures(nom, a.terrain.texte())
            }
        }
    }
}

/// Début des données d'un message LIEU.
const DONNEES: usize = 40;

/// « 15 », « 06L »… d'après le numéro et le suffixe du simulateur.
fn piste(numero: u32, suffixe: u32) -> Option<String> {
    let lettre = ["", "L", "R", "C"].get(suffixe as usize)?;
    (1..=36).contains(&numero).then(|| format!("{numero:02}{lettre}"))
}

fn lire_aerodrome(recus: &[Message]) -> Aerodrome {
    let mut a = Aerodrome::default();
    // Premier et dernier point de chaque tronçon, par numéro de tronçon.
    let mut bouts: BTreeMap<u32, (String, String)> = BTreeMap::new();
    let lieux = || recus.iter().filter(|m| m.genre() == recu::LIEU);
    for m in lieux().filter(|m| m.u32(24) == genre::BRANCHE) {
        let nom = m.court(DONNEES);
        if !nom.is_empty() {
            let b = bouts.entry(m.u32(20)).or_insert_with(|| (nom.clone(), String::new()));
            b.1 = nom;
        }
    }
    // Par numéro : est-ce une STAR, et la procédure. Les procédures arrivent avant leurs tronçons.
    let mut lues: BTreeMap<u32, (bool, String, Procedure)> = BTreeMap::new();
    for m in lieux() {
        let (numero, parent) = (m.u32(16), m.u32(20));
        let bout = |star: bool| bouts.get(&numero).map(|(p, d)| if star { p.clone() } else { d.clone() });
        match m.u32(24) {
            genre::AERODROME => a.altitude = m.f64(DONNEES),
            genre::PISTE => {
                for i in [0, 8] {
                    a.terrain.pistes.extend(piste(m.u32(DONNEES + i), m.u32(DONNEES + i + 4)));
                }
            }
            g @ (genre::DEPART | genre::ARRIVEE) => {
                let star = g == genre::ARRIVEE;
                let mut p = Procedure::default();
                p.bouts[1].extend(bout(star));
                lues.insert(numero, (star, m.court(DONNEES), p));
            }
            genre::PAR_PISTE => {
                if let Some((star, _, p)) = lues.get_mut(&parent) {
                    p.pistes.extend(piste(m.u32(DONNEES), m.u32(DONNEES + 4)));
                    p.bouts[2].extend(bout(*star));
                }
            }
            genre::TRANSITION => {
                if let Some((_, _, p)) = lues.get_mut(&parent) {
                    p.bouts[0].extend(Some(m.court(DONNEES)).filter(|n| !n.is_empty()));
                }
            }
            _ => {}
        }
    }
    for (star, nom, p) in lues.into_values().filter(|(_, nom, _)| !nom.is_empty()) {
        if star { &mut a.terrain.star } else { &mut a.terrain.sid }.insert(nom, p);
    }
    a
}

fn lire_points(m: &Message) -> Vec<Connu> {
    let mut points = vec![];
    match m.genre() {
        // Un VOR ou un NDB seul arrive sans sa région : il ne servirait pas, sa fiche de point la donne.
        recu::LIEU if m.0.len() >= DONNEES + 28 => points.push(Connu {
            lat: m.f64(DONNEES),
            lon: m.f64(DONNEES + 8),
            genre: match m.u32(DONNEES + 16) {
                3 => 'V',
                4 => 'N',
                _ => 'W',
            },
            region: m.court(DONNEES + 20),
        }),
        // Plusieurs homonymes : genre (1 octet), nom (9), région (3), aérodrome (5), puis la position.
        recu::LIEUX => {
            let n = m.u32(16) as usize;
            let pas = m.0.len().saturating_sub(28) / n.max(1);
            for d in (0..n).filter(|_| pas >= 42).map(|i| 28 + i * pas) {
                points.push(Connu {
                    genre: m.0[d] as char,
                    region: m.court(d + 10).chars().take(2).collect(),
                    lat: m.f64(d + pas - 24),
                    lon: m.f64(d + pas - 16),
                });
            }
        }
        _ => {}
    }
    points.retain(|c| "VNW".contains(c.genre) && !c.region.is_empty());
    points
}

/// N42° 44' 24.00",E2° 52' 12.00",+000144.00
fn position(lat: f64, lon: f64, pieds: f64) -> String {
    let angle = |a: f64, lettres: [char; 2]| {
        let s = (a.abs() * 360_000.0).round() as u64;
        format!("{}{}° {}' {}.{:02}\"", lettres[(a < 0.0) as usize], s / 360_000, s / 6000 % 60, s / 100 % 60, s % 100)
    };
    format!("{},{},{pieds:+010.2}", angle(lat, ['N', 'S']), angle(lon, ['E', 'W']))
}

fn element(nom: &str, valeur: &str) -> String {
    let v = valeur.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    if v.is_empty() { v } else { format!("<{nom}>{v}</{nom}>\n") }
}

fn choix_de_piste(piste: &str) -> String {
    let numero = piste.trim_end_matches(['L', 'R', 'C']);
    let suffixe = match &piste[numero.len()..] {
        "L" => "LEFT",
        "R" => "RIGHT",
        "C" => "CENTER",
        _ => "",
    };
    element("RunwayNumberFP", numero.trim_start_matches('0')) + &element("RunwayDesignatorFP", suffixe)
}

fn choix_2024(bloc: &str, champ: &str, c: &Choix) -> String {
    if c.procedure.is_empty() {
        return String::new();
    }
    let transition = if c.transition { element("TransitionFP", &c.point) } else { String::new() };
    format!("<{bloc}>\n{}{}{transition}</{bloc}>\n", choix_de_piste(&c.piste), element(champ, &c.procedure))
}

fn pln(plan: &Plan, altitudes: [f64; 2], lieux: &[Option<Lieu>], sid: &Choix, star: &Choix, msfs2024: bool) -> String {
    let [depart, route @ .., arrivee] = plan.points.as_slice() else { return String::new() };
    let pieds = if plan.niveau == 0 { 10_000 } else { plan.niveau as u32 * 100 };
    let lla = |p: &Point, a: f64| position(p.lat, p.lon, a / 0.3048);
    let aerodrome = |p: &Point, a: f64| {
        format!(
            "<ATCWaypoint id=\"{0}\">\n<ATCWaypointType>Airport</ATCWaypointType>\n<WorldPosition>{1}</WorldPosition>\n<ICAO>\n<ICAOIdent>{0}</ICAOIdent>\n</ICAO>\n</ATCWaypoint>\n",
            p.nom, lla(p, a)
        )
    };
    let titre = format!("{} - {}", depart.nom, arrivee.nom);
    let mut x = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    if msfs2024 {
        x += "<SimBase.Document>\n<FlightPlan.FlightPlan>\n";
        x += &(element("DepartureID", &depart.nom) + &element("DestinationID", &arrivee.nom));
        x += &(element("Title", &titre) + &element("Descr", "Vol ensemble"));
        x += &(element("FPType", "IFR") + &element("CruisingAlt", &format!("{pieds}.000")));
        x += "<AppVersion>\n<AppVersionMajor>12</AppVersionMajor>\n<AppVersionMinor>1</AppVersionMinor>\n<AppVersionBuild>282174</AppVersionBuild>\n</AppVersion>\n";
        x += &choix_2024("DepartureDetails", "DepartureFP", sid);
    } else {
        x += "<SimBase.Document Type=\"AceXML\" version=\"1,0\">\n<Descr>AceXML Document</Descr>\n<FlightPlan.FlightPlan>\n";
        x += &(element("Title", &titre) + &element("FPType", "IFR") + &element("RouteType", "HighAlt"));
        x += &element("CruisingAlt", &pieds.to_string());
        x += &(element("DepartureID", &depart.nom) + &element("DepartureLLA", &lla(depart, altitudes[0])));
        x += &(element("DestinationID", &arrivee.nom) + &element("DestinationLLA", &lla(arrivee, altitudes[1])));
        x += &(element("Descr", "Vol ensemble") + &element("DepartureName", &depart.nom) + &element("DestinationName", &arrivee.nom));
        x += "<AppVersion>\n<AppVersionMajor>11</AppVersionMajor>\n<AppVersionBuild>282174</AppVersionBuild>\n</AppVersion>\n";
        x += &aerodrome(depart, altitudes[0]);
    }
    for (i, (p, lieu)) in route.iter().zip(lieux).enumerate() {
        let (genre, nom, region, lat, lon) = match lieu {
            Some(Lieu(c)) => {
                let genre = match c.genre {
                    'V' => "VOR",
                    'N' => "NDB",
                    _ => "Intersection",
                };
                (genre, p.nom.clone(), c.region.as_str(), c.lat, c.lon)
            }
            None => ("User", format!("WP{}", i + 1), "", p.lat, p.lon),
        };
        x += &format!("<ATCWaypoint id=\"{nom}\">\n");
        x += &(element("ATCWaypointType", genre) + &element("WorldPosition", &position(lat, lon, pieds as f64)));
        x += &format!("<ICAO>\n{}{}</ICAO>\n</ATCWaypoint>\n", element("ICAORegion", region), element("ICAOIdent", &nom));
    }
    x += &if msfs2024 { choix_2024("ArrivalDetails", "ArrivalFP", star) } else { aerodrome(arrivee, altitudes[1]) };
    x += "</FlightPlan.FlightPlan>\n</SimBase.Document>\n";
    x.replace('\n', "\r\n")
}

/// Écrit le plan à côté du programme et dit ce qui a été fait, en une ligne.
pub fn enregistrer(
    dossier: &Path, plan: &Plan, aerodromes: &HashMap<String, Aerodrome>, lieux: &[Option<Lieu>], msfs2024: bool,
) -> Result<String, String> {
    let (Some(depart), Some(arrivee)) = (plan.points.first(), plan.points.last().filter(|_| plan.points.len() > 1)) else {
        return Err("Plan refusé : il faut deux aérodromes.".into());
    };
    if !fms::aerodrome(&depart.nom) || !fms::aerodrome(&arrivee.nom) {
        return Err("Plan refusé : il doit commencer et finir par un aérodrome.".into());
    }
    let inconnu = Aerodrome::default();
    let a = |p: &Point| aerodromes.get(&p.nom).unwrap_or(&inconnu);
    // La version 2020 n'a pas de place simple pour les procédures : elles restent à choisir dans l'avion.
    let mut demande = plan.clone();
    if !msfs2024 {
        for c in [&mut demande.piste_depart, &mut demande.sid, &mut demande.piste_arrivee, &mut demande.star] {
            c.clear();
        }
    }
    let (sid, star, phrases) = procedures::verifier(&demande, &a(depart).terrain, &a(arrivee).terrain, "dans l'avion");
    let texte = pln(plan, [a(depart).altitude, a(arrivee).altitude], lieux, &sid, &star, msfs2024);

    let dossier = dossier.join("plans");
    let fichier = format!("{}-{}.pln", depart.nom, arrivee.nom);
    fs::create_dir_all(&dossier)
        .and_then(|_| fs::write(dossier.join(&fichier), texte))
        .map_err(|e| format!("Plan non enregistré : {e}"))?;
    let mut bilan = vec![format!("{fichier} enregistré dans le dossier « plans », {} points.", plan.points.len())];
    let perdus: Vec<&str> =
        plan.points[1..].iter().zip(lieux).filter(|(_, l)| l.is_none()).map(|(p, _)| p.nom.as_str()).collect();
    if !perdus.is_empty() {
        let suite = if perdus.len() > 5 { format!(" et {} autres", perdus.len() - 5) } else { String::new() };
        bilan.push(format!("Absents du simulateur, mis en coordonnées : {}{suite}.", perdus[..perdus.len().min(5)].join(", ")));
    }
    bilan.extend(phrases);
    Ok(bilan.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_et_pistes() {
        assert_eq!(position(42.74, 2.87, 144.0), "N42° 44' 24.00\",E2° 52' 12.00\",+000144.00");
        assert_eq!(position(-0.5, -120.25, 36000.0), "S0° 30' 0.00\",W120° 15' 0.00\",+036000.00");
        assert_eq!((piste(6, 1), piste(15, 0), piste(0, 0), piste(37, 0)), (Some("06L".into()), Some("15".into()), None, None));
        assert!(choix_de_piste("06L").contains("<RunwayNumberFP>6</RunwayNumberFP>\n<RunwayDesignatorFP>LEFT</"));
        assert_eq!(choix_de_piste("33"), "<RunwayNumberFP>33</RunwayNumberFP>\n");
    }
}
