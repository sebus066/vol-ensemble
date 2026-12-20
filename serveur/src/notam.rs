//! NOTAM autour d'un aérodrome ou d'un point, pris sur SOFIA-Briefing (DGAC, Licence Ouverte 2.0) quand on les demande.
use std::{
    collections::HashMap,
    process::Command,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SITE: &str = "https://sofia-briefing.aviation-civile.gouv.fr/sofia";
const FRAICHE: Duration = Duration::from_secs(1800);
const HEURE: Duration = Duration::from_secs(3600);
/// La carte est ouverte à tous : ces limites protègent le site officiel et laissent des places aux autres pages.
const DEMANDES_PAR_HEURE: usize = 120;
const ATTENTE_MAX: usize = 4;
const RAYON_NM: u32 = 10;

#[derive(Default)]
struct Memoire {
    reponses: HashMap<String, (Instant, Vec<u8>)>,
    demandes: Vec<Instant>,
}

#[derive(Default)]
pub struct Notam {
    memoire: Mutex<Memoire>,
    attente: AtomicUsize,
}

impl Notam {
    /// Réponse JSON de SOFIA telle quelle, ou `{}` si le terrain n'y est pas suivi.
    pub fn lire(&self, parametres: &str) -> Result<Vec<u8>, &'static str> {
        self.lire_avec(parametres, telecharger)
    }

    fn lire_avec(&self, parametres: &str, source: impl Fn(&str) -> Option<Vec<u8>>) -> Result<Vec<u8>, &'static str> {
        let lieu = lieu(parametres).ok_or("400 Bad Request")?;
        if self.attente.fetch_add(1, Ordering::Relaxed) >= ATTENTE_MAX {
            self.attente.fetch_sub(1, Ordering::Relaxed);
            return Err("503 Service Unavailable");
        }
        let reponse = self.memoire.lock().unwrap().chercher(lieu, source);
        self.attente.fetch_sub(1, Ordering::Relaxed);
        reponse.ok_or("503 Service Unavailable")
    }
}

impl Memoire {
    fn chercher(&mut self, lieu: String, source: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
        self.reponses.retain(|_, (recu, _)| recu.elapsed() < FRAICHE);
        self.demandes.retain(|t| t.elapsed() < HEURE);
        if let Some((_, corps)) = self.reponses.get(&lieu) {
            return Some(corps.clone());
        }
        if self.demandes.len() >= DEMANDES_PAR_HEURE {
            return None;
        }
        self.demandes.push(Instant::now());
        // SOFIA répond parfois une erreur passagère : un second essai suffit.
        let corps = source(&lieu).or_else(|| source(&lieu))?;
        self.reponses.insert(lieu, (Instant::now(), corps.clone()));
        Some(corps)
    }
}

/// `ad=LFMP` ou `lat=42.47&lon=2.87` vers les champs du formulaire de SOFIA. Le point est arrondi à la minute.
fn lieu(parametres: &str) -> Option<String> {
    let valeur = |nom: &str| parametres.split('&').find_map(|p| p.strip_prefix(nom)?.strip_prefix('='));
    if let Some(ad) = valeur("ad") {
        return (ad.len() == 4 && ad.bytes().all(|c| c.is_ascii_uppercase()))
            .then(|| format!("operation=postAeroPibRequest&aero%5B%5D={ad}"));
    }
    let angle = |nom, max: f64| valeur(nom)?.parse::<f64>().ok().filter(|a| a.abs() <= max);
    let minutes = |a: f64| {
        let m = (a.abs() * 60.0).round() as u32;
        (m / 60, m % 60)
    };
    let (lat, lon) = (angle("lat", 90.0)?, angle("lon", 180.0)?);
    let ((la, lam), (lo, lom)) = (minutes(lat), minutes(lon));
    let (ns, eo) = (if lat < 0.0 { 'S' } else { 'N' }, if lon < 0.0 { 'W' } else { 'E' });
    Some(format!(
        "operation=postAreaPibRequest&lat={la:02}{lam:02}{ns}&long={lo:03}{lom:02}{eo}&radius={RAYON_NM}&fl_lower=0&fl_upper=195"
    ))
}

/// Année, mois, jour, heure et minute UTC.
fn date(secondes: u64) -> (u64, u64, u64, u64, u64) {
    let j = secondes / 86_400 + 719_468;
    let ere = j / 146_097;
    let je = j % 146_097;
    let ae = (je - je / 1460 + je / 36_524 - je / 146_096) / 365;
    let ja = je - (365 * ae + ae / 4 - ae / 100);
    let mp = (5 * ja + 2) / 153;
    let mois = if mp < 10 { mp + 3 } else { mp - 9 };
    let annee = ae + ere * 400 + u64::from(mois <= 2);
    (annee, mois, ja - (153 * mp + 2) / 5 + 1, secondes / 3600 % 24, secondes / 60 % 60)
}

/// Ce que fait la page de recherche de SOFIA : ouvrir une session, puis demander les NOTAM des 24 prochaines heures.
fn telecharger(lieu: &str) -> Option<Vec<u8>> {
    let maintenant = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    // Le site refuse une heure déjà passée.
    let (a, m, j, h, min) = date(maintenant.as_secs() + 300);
    let corps = format!(
        "%3A{lieu}&{lieu}&valid_from={a}-{m:02}-{j:02}T{h:02}%3A{min:02}%3A00Z&duration=2400&traffic=VI&isFromSofia=true&typeVol=LA\
         &departure_date={j:02}-{m:02}-{a}&departure_time={h:02}{min:02}&lang=fr&routeVal=false\
         &uuid=00000000-0000-4000-8000-{:012x}",
        maintenant.as_micros() as u64 & 0xffff_ffff_ffff
    );
    // `-b ""` garde le cookie de session en mémoire d'une demande à l'autre.
    let commun = ["-s", "--max-time", "20", "-A", "vol-ensemble", "-b", ""];
    let sortie = Command::new("curl")
        .args(commun)
        .args(["-o", "/dev/null", &format!("{SITE}/pages/homepage.html"), "--next"])
        .args(commun)
        .args(["-H", "Accept: application/json", "-w", "%{http_code}", "-d", &corps, SITE])
        .output();
    let mut reponse = match sortie {
        Ok(s) => s.stdout,
        Err(e) => {
            eprintln!("NOTAM indisponibles, curl : {e}");
            return None;
        }
    };
    let code = reponse.split_off(reponse.len().saturating_sub(3));
    match code.as_slice() {
        b"200" if reponse.starts_with(b"{") => Some(reponse),
        b"400" => Some(b"{}".to_vec()),
        _ => {
            eprintln!("NOTAM indisponibles, réponse {}", String::from_utf8_lossy(&code));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn lieux() {
        assert_eq!(lieu("ad=LFMP").unwrap(), "operation=postAeroPibRequest&aero%5B%5D=LFMP");
        assert!(lieu("lat=42.4667&lon=-2.8667").unwrap().contains("lat=4228N&long=00252W&radius=10"));
        assert!(lieu("lat=41.9999&lon=0").unwrap().contains("lat=4200N&long=00000E"));
        for faux in ["", "ad=", "ad=lfmp", "ad=LF%26", "ad=LFMPX", "lat=42", "lat=NaN&lon=1", "lat=91&lon=1", "lat=1&lon=inf"] {
            assert_eq!(lieu(faux), None, "{faux}");
        }
    }

    #[test]
    fn dates() {
        assert_eq!(date(0), (1970, 1, 1, 0, 0));
        assert_eq!(date(951_782_400), (2000, 2, 29, 0, 0));
        assert_eq!(date(1_798_761_540), (2026, 12, 31, 23, 59));
    }

    #[test]
    fn menage_le_site() {
        let (notam, appels) = (Notam::default(), Cell::new(0));
        let source = |_: &str| {
            appels.set(appels.get() + 1);
            Some(b"{}".to_vec())
        };
        for _ in 0..3 {
            assert_eq!(notam.lire_avec("ad=LFMP", source).unwrap(), b"{}");
        }
        assert_eq!(appels.get(), 1);
        for i in 0..200 {
            let _ = notam.lire_avec(&format!("lat={}&lon=1", i as f64 / 10.0 - 10.0), source);
        }
        assert_eq!(appels.get(), DEMANDES_PAR_HEURE);
        assert!(notam.lire_avec("ad=LFMT", source).is_err());
        assert!(notam.lire_avec("ad=LFMP", source).is_ok());
        assert!(notam.lire_avec("ad=LFMU", |_| None).is_err());
    }
}
