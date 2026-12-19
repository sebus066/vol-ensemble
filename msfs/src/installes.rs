//! Avions installés sur le disque, lus dans les fichiers aircraft.cfg.
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Un avion installé : type OACI en majuscules (parfois vide) et titre exact.
pub type Installe = (String, String);

/// Cherche les avions des versions 2020 et 2024, Microsoft Store ou Steam.
pub fn chercher() -> Vec<Installe> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
    let itinerant = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
    let reglages = [
        local.join(r"Packages\Microsoft.FlightSimulator_8wekyb3d8bbwe\LocalCache\UserCfg.opt"),
        local.join(r"Packages\Microsoft.Limitless_8wekyb3d8bbwe\LocalCache\UserCfg.opt"),
        itinerant.join(r"Microsoft Flight Simulator\UserCfg.opt"),
        itinerant.join(r"Microsoft Flight Simulator 2024\UserCfg.opt"),
    ];
    let mut avions = vec![];
    for f in reglages {
        if let Some(racine) = dossier_des_paquets(&lire(&f)) {
            paquets(Path::new(&racine), 3, &mut avions);
        }
    }
    avions.sort();
    avions.dedup();
    avions
}

fn lire(f: &Path) -> String {
    fs::read(f).map(|o| String::from_utf8_lossy(&o).into_owned()).unwrap_or_default()
}

fn dossier_des_paquets(reglages: &str) -> Option<String> {
    let ligne = reglages.lines().find_map(|l| l.trim().strip_prefix("InstalledPackagesPath"))?;
    Some(ligne.trim().trim_matches('"').to_string()).filter(|s| !s.is_empty())
}

fn dossiers(d: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir())
}

/// Un paquet contient SimObjects/Airplanes ; on ne descend pas plus loin dans les autres.
fn paquets(d: &Path, profondeur: u32, avions: &mut Vec<Installe>) {
    for p in dossiers(d) {
        let airplanes = p.join("SimObjects").join("Airplanes");
        if airplanes.is_dir() {
            fichiers(&airplanes, 6, avions);
        } else if profondeur > 1 {
            paquets(&p, profondeur - 1, avions);
        }
    }
}

fn fichiers(d: &Path, profondeur: u32, avions: &mut Vec<Installe>) {
    let f = d.join("aircraft.cfg");
    if f.is_file() {
        avions.extend(analyser(&lire(&f)));
    }
    if profondeur > 1 {
        for p in dossiers(d) {
            fichiers(&p, profondeur - 1, avions);
        }
    }
}

fn analyser(texte: &str) -> Vec<Installe> {
    let (mut oaci, mut titres) = (String::new(), vec![]);
    for ligne in texte.lines() {
        let Some((cle, valeur)) = ligne.split_once('=') else { continue };
        let valeur = valeur.trim();
        let valeur = match valeur.strip_prefix('"') {
            Some(v) => v.split('"').next().unwrap_or(""),
            None => valeur.split(';').next().unwrap_or(""),
        }
        .trim();
        match cle.trim().to_lowercase().as_str() {
            "icao_type_designator" => oaci = valeur.to_uppercase(),
            "title" if !valeur.is_empty() => titres.push(valeur.to_string()),
            _ => {}
        }
    }
    titres.into_iter().map(|t| (oaci.clone(), t)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_les_paquets() {
        let racine = std::env::temp_dir().join(format!("vol-ensemble-essai-{}", std::process::id()));
        let avion = racine.join("Official/OneStore/asobo-aircraft-dr400/SimObjects/Airplanes/Asobo_DR400");
        fs::create_dir_all(&avion).unwrap();
        fs::create_dir_all(racine.join("Community/decor/scenery")).unwrap();
        let cfg = "[FLTSIM.0]\r\ntitle = \"Robin, modele 1\" ; nom\r\n[GENERAL]\r\nicao_type_designator = \"dr40\" ; type\r\n";
        fs::write(avion.join("aircraft.cfg"), cfg).unwrap();
        let mut avions = vec![];
        paquets(&racine, 3, &mut avions);
        fs::remove_dir_all(&racine).unwrap();
        assert_eq!(avions, [("DR40".to_string(), "Robin, modele 1".to_string())]);
    }

    #[test]
    fn lit_les_reglages() {
        let t = "Version 66\r\nInstalledPackagesPath \"D:\\Jeux MSFS\"\r\n";
        assert_eq!(dossier_des_paquets(t).as_deref(), Some(r"D:\Jeux MSFS"));
        assert_eq!(dossier_des_paquets(""), None);
    }
}
