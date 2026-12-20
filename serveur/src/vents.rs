//! Vents et températures en altitude le long d'une route, pris sur Open-Meteo (CC BY 4.0) quand on les demande.
use std::{
    collections::HashMap,
    process::Command,
    sync::Mutex,
    time::{Duration, Instant},
};

const SITE: &str = "https://api.open-meteo.com/v1/forecast";
const FRAICHE: Duration = Duration::from_secs(3600);
const HEURE: Duration = Duration::from_secs(3600);
const DEMANDES_PAR_HEURE: usize = 60;
const POINTS_MAX: usize = 12;
/// En hPa, du sol au FL390 environ. La page lit les mêmes.
const NIVEAUX: [u16; 7] = [925, 850, 700, 500, 300, 250, 200];

#[derive(Default)]
struct Memoire {
    reponses: HashMap<String, (Instant, Vec<u8>)>,
    demandes: Vec<Instant>,
}

#[derive(Default)]
pub struct Vents(Mutex<Memoire>);

impl Vents {
    /// Prévisions des prochaines 24 heures, telles que le site les donne.
    pub fn lire(&self, parametres: &str) -> Result<Vec<u8>, &'static str> {
        self.lire_avec(parametres, telecharger)
    }

    fn lire_avec(&self, parametres: &str, source: impl Fn(&str) -> Option<Vec<u8>>) -> Result<Vec<u8>, &'static str> {
        let adresse = adresse(parametres).ok_or("400 Bad Request")?;
        {
            let mut m = self.0.lock().unwrap();
            m.reponses.retain(|_, (recu, _)| recu.elapsed() < FRAICHE);
            m.demandes.retain(|t| t.elapsed() < HEURE);
            if let Some((_, corps)) = m.reponses.get(&adresse) {
                return Ok(corps.clone());
            }
            if m.demandes.len() >= DEMANDES_PAR_HEURE {
                return Err("503 Service Unavailable");
            }
            m.demandes.push(Instant::now());
        }
        let corps = source(&adresse).ok_or("503 Service Unavailable")?;
        self.0.lock().unwrap().reponses.insert(adresse, (Instant::now(), corps.clone()));
        Ok(corps)
    }
}

/// `p=42.7,2.9;48.7,2.4` vers l'adresse du site. Les points sont arrondis au quart de degré, la maille des prévisions.
fn adresse(parametres: &str) -> Option<String> {
    let points = parametres.strip_prefix("p=")?.split(';').map(|p| {
        let (lat, lon) = p.split_once(',')?;
        let angle = |t: &str, max: f64| t.parse::<f64>().ok().filter(|a| a.abs() <= max).map(|a| (a * 4.0).round() / 4.0);
        Some((angle(lat, 85.0)?, angle(lon, 180.0)?))
    });
    let points: Vec<(f64, f64)> = points.collect::<Option<_>>()?;
    if points.len() > POINTS_MAX {
        return None;
    }
    let liste = |v: Vec<String>| v.join(",");
    let champs = NIVEAUX.iter().flat_map(|n| ["wind_speed", "wind_direction", "temperature"].map(|c| format!("{c}_{n}hPa")));
    Some(format!(
        "{SITE}?latitude={}&longitude={}&hourly={}&wind_speed_unit=kn&forecast_hours=24&timeformat=unixtime&timezone=GMT",
        liste(points.iter().map(|p| p.0.to_string()).collect()),
        liste(points.iter().map(|p| p.1.to_string()).collect()),
        liste(champs.collect())
    ))
}

fn telecharger(adresse: &str) -> Option<Vec<u8>> {
    let sortie = Command::new("curl").args(["-sf", "--max-time", "20", "-A", "vol-ensemble", adresse]).output();
    match sortie {
        Ok(s) if s.status.success() && s.stdout.starts_with(b"[") | s.stdout.starts_with(b"{") => Some(s.stdout),
        Ok(s) => {
            eprintln!("Vents indisponibles, curl : {}", s.status);
            None
        }
        Err(e) => {
            eprintln!("Vents indisponibles, curl : {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses() {
        let a = adresse("p=42.74,2.87;48.72,-2.38").unwrap();
        assert!(a.contains("latitude=42.75,48.75&longitude=2.75,-2.5&hourly=wind_speed_925hPa,"), "{a}");
        for faux in ["", "p=", "p=42", "p=NaN,1", "p=91,1", "p=1,2;", "p=1,2&x=3"] {
            assert_eq!(adresse(faux), None, "{faux}");
        }
        assert_eq!(adresse(&("p=1,1".to_string() + &";1,1".repeat(POINTS_MAX))), None);
    }

    #[test]
    fn menage_le_site() {
        let vents = Vents::default();
        assert!(vents.lire_avec("p=1,1", |_| None).is_err());
        assert!(vents.lire_avec("p=1,1", |_| Some(b"[]".to_vec())).is_ok());
        assert!(vents.lire_avec("p=1.01,1", |_| panic!("déjà connu")).is_ok());
        for i in 0..DEMANDES_PAR_HEURE {
            let _ = vents.lire_avec(&format!("p={i},2"), |_| Some(b"[]".to_vec()));
        }
        assert!(vents.lire_avec("p=3,3", |_| Some(b"[]".to_vec())).is_err());
    }
}
