//! Plan de vol partagé par le groupe : une vitesse et une liste de points.
use crate::carte::chaine;
use std::{
    fs, io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const POINTS_MAX: usize = 100;
const NOM_MAX: usize = 40;

pub fn lire(donnees: &Path) -> String {
    fs::read_to_string(donnees.join("plan.json")).unwrap_or_else(|_| r#"{"rev":0,"v":110,"points":[]}"#.into())
}

/// Reçoit la vitesse sur la première ligne, puis « lat lon nom » sur chaque ligne.
fn fiche(texte: &str, rev: u64) -> Option<String> {
    let mut lignes = texte.lines();
    let v = lignes.next()?.parse::<u16>().ok().filter(|v| (20..=900).contains(v))?;
    let mut points = vec![];
    for l in lignes {
        let mut mots = l.splitn(3, ' ');
        let mut borne = |max: f64| mots.next()?.parse::<f64>().ok().filter(|x| x.abs() <= max);
        let (lat, lon) = (borne(85.0)?, borne(180.0)?);
        let nom: String = mots.next()?.chars().take(NOM_MAX).collect();
        points.push(format!("[{lat:.6},{lon:.6},{}]", chaine(&nom)));
    }
    (points.len() <= POINTS_MAX).then(|| format!(r#"{{"rev":{rev},"v":{v},"points":[{}]}}"#, points.join(",")))
}

/// Vérifie les points à envoyer aux simulateurs. Ils doivent tenir dans un seul message.
pub fn a_envoyer(corps: &[u8]) -> Result<String, &'static str> {
    let texte = std::str::from_utf8(corps).map_err(|_| "400 Bad Request")?;
    if texte.len() > commun::protocole::LONG_MAX {
        return Err("413 Content Too Large");
    }
    match commun::fms::lire_plan(texte).as_ref().map(|p| p.points.as_slice()) {
        Some([d, .., a]) if commun::fms::aerodrome(&d.nom) && commun::fms::aerodrome(&a.nom) => Ok(texte.into()),
        _ => Err("400 Bad Request"),
    }
}

pub fn ecrire(donnees: &Path, corps: &[u8]) -> Result<String, &'static str> {
    let rev = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_millis() as u64);
    let fiche = std::str::from_utf8(corps).ok().and_then(|t| fiche(t, rev)).ok_or("400 Bad Request")?;
    let provisoire = donnees.join(format!("plan-{rev}.tmp"));
    let ecrit: io::Result<()> =
        fs::write(&provisoire, &fiche).and_then(|_| fs::rename(&provisoire, donnees.join("plan.json")));
    ecrit.map(|_| fiche).map_err(|e| {
        eprintln!("Plan de vol non enregistré : {e}");
        "500 Internal Server Error"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifie_le_plan() {
        assert_eq!(
            fiche("120\n42.74 2.87 LFMP\n43.5 -3.9 Point \"1\"", 7).unwrap(),
            r#"{"rev":7,"v":120,"points":[[42.740000,2.870000,"LFMP"],[43.500000,-3.900000,"Point \"1\""]]}"#
        );
        assert_eq!(fiche("110", 1).unwrap(), r#"{"rev":1,"v":110,"points":[]}"#);
        for mauvais in ["", "5", "110\nNaN 2 A", "110\n91 2 A", "110\n42 2"] {
            assert!(fiche(mauvais, 1).is_none(), "{mauvais}");
        }
        assert!(a_envoyer(b"42 2 LFMP\n43 3 LFMT\nDEPRWY 33\nSID ORBI5R").is_ok());
        for mauvais in [&b"42 2 LFMP"[..], b"42 2 LFMP\n43 3 Point 1", b"42 2 LFMP\n99 3 LFMT", b"\xff", b""] {
            assert!(a_envoyer(mauvais).is_err());
        }
        assert!(fiche(&("110".to_string() + &"\n1 1 A".repeat(101)), 1).is_none());
    }
}
