//! Météo des aérodromes (METAR et TAF), prise sur aviationweather.gov seulement quand la carte la demande.
use std::{
    process::Command,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

const FRAICHE: Duration = Duration::from_secs(300);
const NOUVEL_ESSAI: Duration = Duration::from_secs(60);
const PERIMEE: Duration = Duration::from_secs(3 * 3600);
/// Le site éclaircit les stations dans une zone : les aéroports de France et d'Espagne sont demandés par leur code,
/// et les zones ajoutent les pays voisins.
const DEMANDES: [&str; 5] = [
    "ids=EGJJ,LFAC,LFAQ,LFAT,LFAV,LFAY,LFBA,LFBC,LFBD,LFBE,LFBF,LFBG,LFBH,LFBI,LFBK,LFBL,LFBM,LFBN,LFBO,LFBP,LFBR,LFBS,LFBT,LFBU,LFBX,LFBY,LFBZ,LFCC,LFCI,LFCK,LFCR,LFCY,LFDH,LFDJ,LFDN,LFEC,LFEV,LFEY,LFFK,LFGA,LFGJ,LFHP,LFHV,LFHY,LFJL,LFJR,LFJY,LFKB,LFKC,LFKF,LFKJ,LFKS,LFLA,LFLB,LFLC,LFLD,LFLH,LFLL,LFLN,LFLO,LFLP,LFLS,LFLU,LFLV,LFLW,LFLX,LFLY,LFMA,LFMC,LFMD,LFMH,LFMI,LFMK,LFML,LFMN,LFMO,LFMP,LFMQ,LFMT,LFMU,LFMV",
    "ids=LFMY,LFNB,LFOA,LFOB,LFOE,LFOH,LFOJ,LFOK,LFOP,LFOQ,LFOT,LFOU,LFOV,LFOZ,LFPB,LFPG,LFPM,LFPN,LFPO,LFPT,LFPV,LFQA,LFQB,LFQE,LFQG,LFQM,LFQP,LFQQ,LFQT,LFRB,LFRC,LFRD,LFRG,LFRH,LFRI,LFRJ,LFRK,LFRL,LFRM,LFRN,LFRO,LFRQ,LFRS,LFRT,LFRU,LFRV,LFRZ,LFSB,LFSD,LFSG,LFSI,LFSL,LFSM,LFSN,LFSO,LFST,LFSX,LFTH,LFTW,LFTZ,LFYR",
    "ids=GCFV,GCGM,GCHI,GCLA,GCLP,GCRR,GCTS,GCXO,GECE,GEML,LEAB,LEAL,LEAM,LEAS,LEBA,LEBB,LEBG,LEBL,LEBR,LEBZ,LECH,LECO,LECU,LEDA,LEGA,LEGE,LEGR,LEGT,LEHC,LEIB,LEJR,LELC,LELL,LELN,LELO,LEMD,LEMG,LEMH,LEMI,LEMO,LEPA,LEPP,LERI,LERJ,LERS,LERT,LESA,LESO,LEST,LESU,LETL,LETO,LEVC,LEVD,LEVT,LEVX,LEXJ,LEZG,LEZL",
    "bbox=41,-6,52,10",
    "bbox=35,-10,43,-6",
];

#[derive(Default)]
struct Releve {
    corps: Vec<u8>,
    recu: Option<Instant>,
    essai: Option<Instant>,
}

#[derive(Default)]
pub struct Meteo {
    metar: [Mutex<Releve>; DEMANDES.len()],
    taf: [Mutex<Releve>; DEMANDES.len()],
}

impl Meteo {
    /// Tous les METAR dans une seule liste JSON.
    pub fn metar(&self) -> Option<Vec<u8>> {
        let listes = tous(&self.metar, |d| telecharger("metar", d, "json"));
        let contenus: Vec<&str> = listes
            .iter()
            .filter_map(|l| l.trim().strip_prefix('[')?.strip_suffix(']'))
            .filter(|l| !l.is_empty())
            .collect();
        (!contenus.is_empty()).then(|| format!("[{}]", contenus.join(",")).into_bytes())
    }

    /// Tous les TAF en texte brut, l'un sous l'autre.
    pub fn taf(&self) -> Option<Vec<u8>> {
        let listes = tous(&self.taf, |d| telecharger("taf", d, "raw"));
        (!listes.is_empty()).then(|| listes.join("\n").into_bytes())
    }
}

/// Lance les demandes ensemble. Une demande en échec garde son relevé précédent.
fn tous(releves: &[Mutex<Releve>], source: impl Fn(&str) -> Option<Vec<u8>> + Sync) -> Vec<String> {
    let source = &source;
    thread::scope(|s| {
        let fils: Vec<_> =
            releves.iter().zip(DEMANDES).map(|(r, d)| s.spawn(move || lire(r, || source(d)))).collect();
        fils.into_iter().filter_map(|f| f.join().ok()?).filter_map(|c| String::from_utf8(c).ok()).collect()
    })
}

fn recent(t: Option<Instant>, duree: Duration) -> bool {
    t.is_some_and(|t| t.elapsed() < duree)
}

/// Une seule demande à la fois vers le site, quel que soit le nombre de visiteurs.
fn lire(releve: &Mutex<Releve>, source: impl Fn() -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let mut r = releve.lock().unwrap();
    if !recent(r.recu, FRAICHE) && !recent(r.essai, NOUVEL_ESSAI) {
        r.essai = Some(Instant::now());
        if let Some(corps) = source() {
            r.corps = corps;
            r.recu = Some(Instant::now());
        }
    }
    recent(r.recu, PERIMEE).then(|| r.corps.clone())
}

/// Le HTTPS passe par curl ou wget, présents sur tous les Linux et dans l'image Docker.
fn telecharger(genre: &str, demande: &str, format: &str) -> Option<Vec<u8>> {
    let adresse = format!("https://aviationweather.gov/api/data/{genre}?{demande}&format={format}");
    let essais: [(&str, &[&str]); 2] = [
        ("curl", &["-sf", "--max-time", "20", "-A", "vol-ensemble", &adresse]),
        ("wget", &["-q", "-T", "20", "-U", "vol-ensemble", "-O", "-", &adresse]),
    ];
    let debut: &[u8] = if format == "json" { b"[" } else { b"TAF" };
    for (programme, options) in essais {
        let Ok(sortie) = Command::new(programme).args(options).output() else { continue };
        if sortie.status.success() && sortie.stdout.trim_ascii_start().starts_with(debut) {
            return Some(sortie.stdout);
        }
    }
    eprintln!("Météo indisponible ({genre} {})", &demande[..demande.len().min(20)]);
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn garde_le_releve() {
        let (releve, appels) = (Mutex::new(Releve::default()), Cell::new(0));
        let source = |r: Option<&[u8]>| {
            appels.set(appels.get() + 1);
            r.map(<[u8]>::to_vec)
        };
        assert_eq!(lire(&releve, || source(None)), None);
        assert_eq!(lire(&releve, || source(Some(b"[]"))), None); // pas d'acharnement après un échec
        assert_eq!(appels.get(), 1);
        releve.lock().unwrap().essai = None;
        assert_eq!(lire(&releve, || source(Some(b"[]"))).unwrap(), b"[]");
        assert_eq!(lire(&releve, || source(None)).unwrap(), b"[]");
        assert_eq!(appels.get(), 2);
    }
}
