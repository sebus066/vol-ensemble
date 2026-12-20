//! Lit les plans reçus et les écrit de vol au format FMS de X-Plane, que le MCDU du ToLiss et les avions de série savent charger.
use crate::{
    procedures::{self, Choix, Terrain},
    suivi::decalage_m,
};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

/// Un même nom peut servir à plusieurs endroits : on n'accepte que celui qui est au bon endroit.
const ECART_M: f64 = 3.0 * 1852.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub lat: f64,
    pub lon: f64,
    pub nom: String,
}

/// Plan à enregistrer. Les pistes, la SID et la STAR sont vides quand elles restent à choisir au MCDU.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub points: Vec<Point>,
    pub piste_depart: String,
    pub sid: String,
    pub piste_arrivee: String,
    pub star: String,
    /// Niveau de croisière, 0 s'il n'est pas donné.
    pub niveau: u16,
}

/// Lit « lat lon nom » sur chaque ligne, et « DEPRWY 33 », « SID ORBI5R », « DESRWY 06 », « STAR AMB9E » ou « CRZ 360 ».
pub fn lire_plan(texte: &str) -> Option<Plan> {
    let mut plan = Plan::default();
    let mut points = String::new();
    for l in texte.lines() {
        let (cle, valeur) = l.split_once(' ')?;
        let choix = match cle {
            "DEPRWY" => &mut plan.piste_depart,
            "SID" => &mut plan.sid,
            "DESRWY" => &mut plan.piste_arrivee,
            "STAR" => &mut plan.star,
            "CRZ" => {
                plan.niveau = valeur.parse().ok().filter(|n| *n <= 600)?;
                continue;
            }
            _ => {
                points += l;
                points.push('\n');
                continue;
            }
        };
        if valeur.is_empty() || valeur.len() > 7 || !valeur.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        *choix = valeur.into();
    }
    plan.points = lire_points(&points)?;
    Some(plan)
}

fn lire_points(texte: &str) -> Option<Vec<Point>> {
    texte
        .lines()
        .map(|l| {
            let mut mots = l.splitn(3, ' ');
            let mut borne = |max: f64| mots.next()?.parse::<f64>().ok().filter(|x| x.abs() <= max);
            Some(Point { lat: borne(90.0)?, lon: borne(180.0)?, nom: mots.next()?.to_string() })
        })
        .collect()
}

pub fn aerodrome(nom: &str) -> bool {
    nom.len() == 4 && nom.bytes().all(|c| c.is_ascii_uppercase())
}

/// Les données ajoutées par le pilote passent avant celles livrées avec X-Plane.
fn donnees(xplane: &Path, nom: &str) -> Option<PathBuf> {
    ["Custom Data", "Resources/default data"].iter().map(|d| xplane.join(d).join(nom)).find(|f| f.is_file())
}

fn lignes(xplane: &Path, nom: &str) -> impl Iterator<Item = String> {
    donnees(xplane, nom)
        .and_then(|f| fs::File::open(f).ok())
        .into_iter()
        .flat_map(|f| BufReader::new(f).lines().map_while(Result::ok))
}

/// « 404652N0082249E », la façon dont les plans nomment un point sans nom connu.
fn coordonnees(p: &Point) -> String {
    let dms = |a: f64| {
        let s = (a.abs() * 3600.0).round() as u32;
        (s / 3600, s / 60 % 60, s % 60)
    };
    let ((a, b, c), (d, e, f)) = (dms(p.lat), dms(p.lon));
    let (ns, eo) = (if p.lat < 0.0 { 'S' } else { 'N' }, if p.lon < 0.0 { 'W' } else { 'E' });
    format!("{a:02}{b:02}{c:02}{ns}{d:03}{e:02}{f:02}{eo}")
}

/// Pistes et procédures d'un aérodrome, dans les données de ce X-Plane.
pub fn terrain(xplane: &Path, terrain: &str) -> Terrain {
    let mut t = Terrain::default();
    // Premier et dernier point de chaque morceau : (STAR ?, nom, genre, transition).
    let mut morceaux: BTreeMap<(bool, String, char, String), (String, String)> = BTreeMap::new();
    for l in lignes(xplane, &format!("CIFP/{terrain}.dat")) {
        let Some((genre, reste)) = l.split_once(':') else { continue };
        let c: Vec<&str> = reste.split(',').map(str::trim).collect();
        if genre == "RWY" {
            t.pistes.extend(c[0].strip_prefix("RW").map(String::from));
        }
        let (true, Some(sorte)) = (matches!(genre, "SID" | "STAR") && c.len() > 4, c.get(1)) else { continue };
        let cle = (genre == "STAR", c[2].to_string(), sorte.chars().next().unwrap_or(' '), c[3].to_string());
        let m = morceaux.entry(cle).or_default();
        if !c[4].is_empty() {
            if m.0.is_empty() {
                m.0 = c[4].into();
            }
            m.1 = c[4].into();
        }
    }
    for ((star, nom, sorte, transition), (premier, dernier)) in morceaux {
        let p = if star { &mut t.star } else { &mut t.sid }.entry(nom).or_default();
        if let Some(piste) = transition.strip_prefix("RW") {
            // « 06B » : toutes les pistes 06, gauche, droite et centre.
            match piste.strip_suffix('B') {
                Some(n) => p.pistes.extend(t.pistes.iter().filter(|q| q.trim_end_matches(['L', 'R', 'C']) == n).cloned()),
                None => {
                    p.pistes.insert(piste.into());
                }
            }
        }
        // ARINC 424 : 2, 5 et 8 sont le tronc commun ; côté route, 3, 6, 9 pour une SID et 1, 4, 7 pour une STAR.
        let (rang, bout) = match (sorte, star) {
            ('2' | '5' | '8', _) => (1, if star { premier } else { dernier }),
            ('3' | '6' | '9', false) | ('1' | '4' | '7', true) => (0, transition),
            _ => (2, if star { premier } else { dernier }),
        };
        if !bout.is_empty() {
            p.bouts[rang].insert(bout);
        }
    }
    t
}

/// Enregistre le plan dans X-Plane et dit ce qui a été fait, en une ligne.
pub fn enregistrer(xplane: &Path, plan: &Plan) -> Result<String, String> {
    let points = &plan.points;
    let [depart, route @ .., arrivee] = points.as_slice() else { return Err("Plan refusé : il faut deux aérodromes.".into()) };
    if !aerodrome(&depart.nom) || !aerodrome(&arrivee.nom) {
        return Err("Plan refusé : il doit commencer et finir par un aérodrome.".into());
    }
    let pres = |p: &Point, lat: f64, lon: f64| {
        let (n, e) = decalage_m((p.lat, p.lon), (lat, lon));
        n.hypot(e) < ECART_M
    };
    // Genre 11 : point, 3 : VOR, 2 : NDB, avec la position connue par ce X-Plane.
    let mut connus: Vec<Option<(u8, f64, f64)>> = vec![None; route.len()];
    let mut cycle = String::new();
    for (fichier, rang) in [("earth_nav.dat", 7), ("earth_fix.dat", 2)] {
        for l in lignes(xplane, fichier) {
            if cycle.is_empty() {
                if let Some((_, r)) = l.split_once("data cycle ") {
                    cycle = r.chars().take_while(char::is_ascii_digit).collect();
                }
            }
            let mut mots = l.split_whitespace();
            let Some(nom) = mots.clone().nth(rang) else { continue };
            if !route.iter().any(|p| p.nom == nom) {
                continue;
            }
            let genre = if rang == 2 {
                11
            } else {
                match mots.next() {
                    Some("2") => 2,
                    Some("3") => 3,
                    _ => continue,
                }
            };
            let mut angle = || mots.next()?.parse::<f64>().ok();
            let (Some(lat), Some(lon)) = (angle(), angle()) else { continue };
            for (p, connu) in route.iter().zip(&mut connus) {
                // Un NDB et un VOR voisins portent souvent le même nom : le VOR est préféré.
                let mieux = connu.is_none_or(|c| c.0 == 2 && genre == 3);
                if mieux && p.nom == nom && pres(p, lat, lon) {
                    *connu = Some((genre, lat, lon));
                }
            }
        }
    }
    if cycle.is_empty() {
        return Err("Plan refusé : données de navigation de X-Plane introuvables.".into());
    }
    let mut altitudes = [0.0; 2];
    for l in lignes(xplane, "earth_aptmeta.dat") {
        let mots: Vec<&str> = l.split_whitespace().collect();
        for (a, nom) in altitudes.iter_mut().zip([&depart.nom, &arrivee.nom]) {
            if mots.first() == Some(&nom.as_str()) {
                *a = mots.get(4).and_then(|v| v.parse().ok()).unwrap_or(0.0);
            }
        }
    }

    let (ad, aa) = (&depart.nom, &arrivee.nom);
    let arrivees = if aa == ad { Terrain::default() } else { terrain(xplane, aa) };
    let (sid, star, phrases) = procedures::verifier(plan, &terrain(xplane, ad), &arrivees, "au MCDU");
    let lignes_fms = |c: &Choix, genre: &str, piste: &str| {
        let mut l = String::new();
        if !c.piste.is_empty() {
            l += &format!("{piste} RW{}\n", c.piste);
        }
        if !c.procedure.is_empty() {
            l += &format!("{genre} {}\n{genre}TRANS {}\n", c.procedure, c.point);
        }
        l
    };
    let (sid, star) = (lignes_fms(&sid, "SID", "DEPRWY"), lignes_fms(&star, "STAR", "DESRWY"));
    let mut texte = format!("I\n1100 Version\nCYCLE {cycle}\nADEP {ad}\n{sid}ADES {aa}\n{star}NUMENR {}\n", points.len());
    texte += &format!("1 {ad} ADEP {:.6} {:.6} {:.6}\n", altitudes[0], depart.lat, depart.lon);
    let mut inconnus = vec![];
    for (p, connu) in route.iter().zip(&connus) {
        let (genre, nom, lat, lon) = match connu {
            Some((genre, lat, lon)) => (*genre, p.nom.clone(), *lat, *lon),
            None => {
                inconnus.push(p.nom.as_str());
                (11, coordonnees(p), p.lat, p.lon)
            }
        };
        texte += &format!("{genre} {nom} DRCT 0.000000 {lat:.6} {lon:.6}\n");
    }
    texte += &format!("1 {aa} ADES {:.6} {:.6} {:.6}\n", altitudes[1], arrivee.lat, arrivee.lon);

    // Le suffixe évite d'écraser un plan venu d'ailleurs.
    let dossier = xplane.join("Output/FMS plans");
    let fichier = format!("{ad}{aa}VE");
    let provisoire = dossier.join(format!("{fichier}.tmp"));
    fs::create_dir_all(&dossier)
        .and_then(|_| fs::write(&provisoire, texte))
        .and_then(|_| fs::rename(&provisoire, dossier.join(format!("{fichier}.fms"))))
        .map_err(|e| format!("Plan non enregistré : {e}"))?;

    let mut bilan = vec![format!("{fichier} enregistré, {} points (données {cycle}).", points.len())];
    if !inconnus.is_empty() {
        let reste = inconnus.len().saturating_sub(5);
        let suite = if reste > 0 { format!(" et {reste} autres") } else { String::new() };
        bilan.push(format!(
            "Absents de vos données, mis en coordonnées : {}{suite}.",
            inconnus.iter().take(5).copied().collect::<Vec<_>>().join(", ")
        ));
    }
    bilan.extend(phrases);
    Ok(bilan.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecrit_un_plan() {
        let xplane = std::env::temp_dir().join(format!("vol-ensemble-fms-{}", std::process::id()));
        let d = xplane.join("Resources/default data");
        fs::create_dir_all(d.join("CIFP")).unwrap();
        fs::write(
            d.join("earth_fix.dat"),
            "I\n1200 Version - data cycle 2611, build 1\n\n 10.0 20.0 KELAM ENRT XX 1 KELAM\n 43.171944444 2.868611111 KELAM ENRT LF 1 KELAM\n99\n",
        )
        .unwrap();
        fs::write(
            d.join("earth_nav.dat"),
            "I\n1200 Version - data cycle 2611\n\n 3 43.5780 3.9000 10 11540 130 0.0 FJR ENRT LF MONTPELLIER VOR/DME\n",
        )
        .unwrap();
        fs::write(d.join("earth_aptmeta.dat"), "LFMP LF  42.7408 2.8697 144 C 8200 I 5000 -1\n").unwrap();
        fs::write(
            d.join("CIFP/LFMP.dat"),
            "SID:010,5,KELA6S,RW15, , ,\nSID:020,5,KELA6S,RW15,KELAM,LF,\nSID:010,5,ORBI5R,RW33,ORBIL,LF,\n\
             STAR:010,5,FJR1A,ALL,FJR,LF,\nSTAR:020,5,FJR1A,ALL,PG1,LF,\nSTAR:010,6,FJR1A,RW15B,PG1,LF,\n\
             RWY:RW15L,+1\nRWY:RW15R,+1\nRWY:RW15 ,+1\nRWY:RW33 ,+1\n",
        )
        .unwrap();
        let mut plan = lire_plan(
            "42.74083 2.86972 LFMP\n43.17194 2.86861 KELAM\n43.3 3.2 Point 1\n43.578 3.9 FJR\n43.58326 3.96138 LFMT",
        )
        .unwrap();
        let bilan = enregistrer(&xplane, &plan).unwrap();
        let texte = fs::read_to_string(xplane.join("Output/FMS plans/LFMPLFMTVE.fms")).unwrap();
        assert_eq!(
            texte,
            "I\n1100 Version\nCYCLE 2611\nADEP LFMP\nADES LFMT\nNUMENR 5\n\
             1 LFMP ADEP 144.000000 42.740830 2.869720\n\
             11 KELAM DRCT 0.000000 43.171944 2.868611\n\
             11 431800N0031200E DRCT 0.000000 43.300000 3.200000\n\
             3 FJR DRCT 0.000000 43.578000 3.900000\n\
             1 LFMT ADES 0.000000 43.583260 3.961380\n"
        );
        assert_eq!(
            bilan,
            "LFMPLFMTVE enregistré, 5 points (données 2611). Absents de vos données, mis en coordonnées : Point 1. \
             SID vers KELAM : KELA6S."
        );
        (plan.sid, plan.piste_depart, plan.piste_arrivee) = ("KELA6S".into(), "15".into(), "99".into());
        assert!(enregistrer(&xplane, &plan).unwrap().ends_with("Refusés, à choisir au MCDU : piste 99. SID KELA6S."));
        let texte = fs::read_to_string(xplane.join("Output/FMS plans/LFMPLFMTVE.fms")).unwrap();
        assert!(texte.contains("ADEP LFMP\nDEPRWY RW15\nSID KELA6S\nSIDTRANS KELAM\nADES LFMT\nNUMENR 5\n"));
        plan.piste_depart = "33".into(); // la KELA6S part de la 15
        assert!(enregistrer(&xplane, &plan).unwrap().contains("MCDU : SID KELA6S, piste 99."));
        let direct = Plan { points: [&plan.points[..1], &plan.points[3..]].concat(), ..Plan::default() };
        assert!(enregistrer(&xplane, &direct).unwrap().ends_with("Aucune SID de LFMP vers FJR, mais vers : KELAM, ORBIL."));
        assert_eq!(
            terrain(&xplane, "LFMP").texte(),
            "P 15,15L,15R,33\nD KELA6S 15 KELAM\nD ORBI5R 33 ORBIL\nA FJR1A 15,15L,15R FJR\n"
        );
        for bouts in [&plan.points[1..], &plan.points[..1]] {
            assert!(enregistrer(&xplane, &Plan { points: bouts.to_vec(), ..Plan::default() }).is_err());
        }
        fs::remove_dir_all(xplane).unwrap();
    }

    #[test]
    fn points_et_coordonnees() {
        assert!(lire_points("42 2").is_none() && lire_plan("SID ../X").is_none());
        assert!(lire_points("NaN 2 A").is_none());
        let p = |lat, lon| coordonnees(&Point { lat, lon, nom: String::new() });
        assert_eq!(p(40.781111, 8.380278), "404652N0082249E");
        assert_eq!(p(-0.99999, -0.5), "010000S0003000W");
    }
}
