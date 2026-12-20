//! Page web : carte en direct des avions connectés.
use crate::{
    meteo::Meteo,
    notam::Notam,
    plan,
    plaques::{Plaques, TAILLE_MAX},
    vents::Vents,
    Envoi, Procedures, Relais,
};
use std::{
    fmt::Write as _,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const VISITEURS_MAX: usize = 32;
const TERRAINS_MAX: usize = 20;
const FONDS: &str = "https://tile.openstreetmap.org https://*.tile.opentopomap.org https://data.geopf.fr";

/// Ce que la page montre.
pub struct Site {
    pub relais: Arc<Mutex<Relais>>,
    pub plaques: Option<Plaques>,
    pub meteo: Meteo,
    pub notam: Notam,
    pub vents: Vents,
}

/// Sert la page dans un fil séparé. Le relais continue même si le port est déjà pris.
pub fn servir(port: u16, site: Site) {
    let site = Arc::new(site);
    let ecoute = match TcpListener::bind(("0.0.0.0", port)) {
        Ok(e) => e,
        Err(e) => return eprintln!("Carte indisponible, port TCP {port} : {e}"),
    };
    println!("Carte en direct sur http://adresse-du-serveur:{port}");
    let visiteurs = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for prise in ecoute.incoming() {
            let Ok(prise) = prise else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            if visiteurs.fetch_add(1, Ordering::Relaxed) >= VISITEURS_MAX {
                visiteurs.fetch_sub(1, Ordering::Relaxed);
                continue;
            }
            let (site, visiteurs) = (site.clone(), visiteurs.clone());
            std::thread::spawn(move || {
                let _ = repondre(prise, &site);
                visiteurs.fetch_sub(1, Ordering::Relaxed);
            });
        }
    });
}

fn repondre(mut prise: TcpStream, site: &Site) -> std::io::Result<()> {
    prise.set_read_timeout(Some(Duration::from_secs(3)))?;
    prise.set_write_timeout(Some(Duration::from_secs(10)))?;
    let limite = Instant::now() + Duration::from_secs(5);
    let mut demande = Vec::new();
    let mut tampon = [0u8; 2048];
    let fin = loop {
        if let Some(i) = demande.windows(4).position(|f| f == b"\r\n\r\n") {
            break i + 4;
        }
        let n = prise.read(&mut tampon)?;
        if n == 0 || demande.len() > 16_384 || Instant::now() > limite {
            return Ok(());
        }
        demande.extend_from_slice(&tampon[..n]);
    };
    let mut recu = demande.split_off(fin);
    let entetes = String::from_utf8_lossy(&demande);
    let premiere = entetes.lines().next().unwrap_or("");
    let (statut, genre, corps) = match premiere.split_once(' ') {
        Some((verbe @ ("POST" | "DELETE"), reste)) => {
            let taille = entete(&entetes, "content-length").and_then(|t| t.parse().ok()).unwrap_or(0);
            if taille <= TAILLE_MAX {
                // Lu même si la demande est refusée, sinon le navigateur ne voit pas la réponse.
                let limite = Instant::now() + Duration::from_secs(60);
                let code = entete(&entetes, "x-code").unwrap_or("");
                let garder = site.plaques.as_ref().is_some_and(|p| p.autorise(code));
                let mut lu = recu.len();
                while lu < taille {
                    let n = prise.read(&mut tampon)?;
                    if n == 0 || Instant::now() > limite {
                        return Ok(());
                    }
                    lu += n;
                    if garder {
                        recu.extend_from_slice(&tampon[..n]);
                    }
                }
            }
            let (statut, corps) = if taille > TAILLE_MAX {
                ("413 Content Too Large", String::new())
            } else {
                modifier(verbe, reste, entete(&entetes, "x-code").unwrap_or(""), &recu, site.plaques.as_ref(), &site.relais)
            };
            (statut, "application/json", corps.into_bytes())
        }
        _ => page(premiere, site),
    };
    // Le numéro d'une carte ne sert qu'une fois : son image ne change jamais.
    let cache = if genre == "image/jpeg" { "private, max-age=31536000, immutable" } else { "no-cache" };
    let codage = if corps.starts_with(&[0x1f, 0x8b]) { "Content-Encoding: gzip\r\n" } else { "" };
    let reponse = format!(
        "HTTP/1.1 {statut}\r\nContent-Type: {genre}\r\nContent-Length: {}\r\nCache-Control: {cache}\r\nConnection: close\r\n{codage}\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: strict-origin-when-cross-origin\r\n\
         Content-Security-Policy: default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: {FONDS}\r\n\r\n",
        corps.len()
    );
    prise.write_all(reponse.as_bytes())?;
    if !premiere.starts_with("HEAD ") {
        prise.write_all(&corps)?;
    }
    Ok(())
}

fn entete<'a>(entetes: &'a str, nom: &str) -> Option<&'a str> {
    entetes.lines().skip(1).find_map(|l| l.split_once(':').filter(|(n, _)| n.eq_ignore_ascii_case(nom))).map(|(_, v)| v.trim())
}

fn numero(chemin: &str) -> Option<u64> {
    chemin.strip_prefix("/cartes/")?.strip_suffix(".jpg")?.parse().ok()
}

/// Ajoute ou retire une carte d'aéroport, change ou envoie le plan de vol, pour qui connaît le code.
fn modifier(
    verbe: &str,
    reste: &str,
    code: &str,
    corps: &[u8],
    plaques: Option<&Plaques>,
    relais: &Mutex<Relais>,
) -> (&'static str, String) {
    let Some(plaques) = plaques else { return ("503 Service Unavailable", String::new()) };
    let adresse = reste.split(' ').next().unwrap_or("");
    let (chemin, parametres) = adresse.split_once('?').unwrap_or((adresse, ""));
    let id = numero(chemin);
    if !matches!((verbe, chemin, id), ("POST", "/cartes" | "/plan" | "/envoi" | "/procedures", _) | ("DELETE", _, Some(_))) {
        return ("405 Method Not Allowed", String::new());
    }
    if !plaques.autorise(code) {
        return ("403 Forbidden", String::new());
    }
    match id {
        None => {
            let fiche = match chemin {
                "/plan" => plan::ecrire(&plaques.donnees, corps),
                "/envoi" => plan::a_envoyer(corps).map(|points| {
                    let numero = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_millis() as u64);
                    let mut r = relais.lock().unwrap();
                    r.envoi = Some(Envoi { numero, points, quand: Instant::now() });
                    envoi(&r)
                }),
                "/procedures" => procedures(corps, &mut relais.lock().unwrap()),
                _ => plaques.ajouter(parametres, corps),
            };
            fiche.map_or_else(|e| (e, String::new()), |fiche| ("200 OK", fiche))
        }
        Some(id) => match plaques.retirer(id) {
            Ok(()) => ("200 OK", "{}".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => ("404 Not Found", String::new()),
            Err(e) => {
                eprintln!("Carte non retirée : {e}");
                ("500 Internal Server Error", String::new())
            }
        },
    }
}

fn page(demande: &str, site: &Site) -> (&'static str, &'static str, Vec<u8>) {
    let plaques = site.plaques.as_ref();
    const JSON: &str = "application/json";
    const JS: &str = "text/javascript; charset=utf-8";
    const CSS: &str = "text/css; charset=utf-8";
    let mut mots = demande.split(' ');
    if !matches!(mots.next(), Some("GET" | "HEAD")) {
        return ("405 Method Not Allowed", "text/plain", vec![]);
    }
    let adresse = mots.next().unwrap_or("");
    let (chemin, parametres) = adresse.split_once('?').unwrap_or((adresse, ""));
    let (genre, corps) = match chemin {
        "/" => ("text/html; charset=utf-8", include_bytes!("../web/index.html").to_vec()),
        "/carte.css" => (CSS, include_bytes!("../web/carte.css").to_vec()),
        "/carte.js" => (JS, include_bytes!("../web/carte.js").to_vec()),
        "/superposition.js" => (JS, include_bytes!("../web/superposition.js").to_vec()),
        "/pdf.mjs" => (JS, include_bytes!("../web/pdfjs/pdf.min.mjs.gz").to_vec()),
        "/pdf.worker.mjs" => (JS, include_bytes!("../web/pdfjs/pdf.worker.min.mjs.gz").to_vec()),
        "/aero.js" => (JS, include_bytes!("../web/aero.js").to_vec()),
        "/espagne.json" => (JSON, include_bytes!("../web/espagne.json.gz").to_vec()),
        "/aero.json" => (JSON, include_bytes!("../web/aero.json.gz").to_vec()),
        "/icone.svg" => ("image/svg+xml", include_bytes!("../web/icone.svg").to_vec()),
        "/leaflet.css" => (CSS, include_bytes!("../web/leaflet/leaflet.css").to_vec()),
        "/leaflet.js" => (JS, include_bytes!("../web/leaflet/leaflet.js").to_vec()),
        "/avions.json" => (JSON, avions(&site.relais.lock().unwrap(), Instant::now()).into_bytes()),
        "/traces.json" => (JSON, traces(&site.relais.lock().unwrap()).into_bytes()),
        "/envoi.json" => (JSON, envoi(&site.relais.lock().unwrap()).into_bytes()),
        "/route.js" => (JS, include_bytes!("../web/route.js").to_vec()),
        "/plan.js" => (JS, include_bytes!("../web/plan.js").to_vec()),
        "/meteo.js" => (JS, include_bytes!("../web/meteo.js").to_vec()),
        "/notam.js" => (JS, include_bytes!("../web/notam.js").to_vec()),
        "/avions.js" => (JS, include_bytes!("../web/avions.js").to_vec()),
        "/vol.js" => (JS, include_bytes!("../web/vol.js").to_vec()),
        "/dossier.js" => (JS, include_bytes!("../web/dossier.js").to_vec()),
        "/vents.json" => match site.vents.lire(parametres) {
            Ok(corps) => (JSON, corps),
            Err(statut) => return (statut, "text/plain", vec![]),
        },
        "/notam.json" => match site.notam.lire(parametres) {
            Ok(corps) => (JSON, corps),
            Err(statut) => return (statut, "text/plain", vec![]),
        },
        "/plan.json" => (JSON, plan::lire(plaques.map_or("".as_ref(), |p| &p.donnees)).into_bytes()),
        "/metar.json" | "/taf.txt" => {
            let releve = if chemin == "/metar.json" { site.meteo.metar() } else { site.meteo.taf() };
            match releve {
                Some(corps) => (if chemin == "/metar.json" { JSON } else { "text/plain; charset=utf-8" }, corps),
                None => return ("503 Service Unavailable", "text/plain", vec![]),
            }
        }
        "/cartes.json" => (JSON, plaques.map_or("[]".into(), Plaques::liste).into_bytes()),
        _ => match numero(chemin).and_then(|id| plaques?.image(id)) {
            Some(image) => ("image/jpeg", image),
            None => return ("404 Not Found", "text/plain; charset=utf-8", "Page introuvable".into()),
        },
    };
    ("200 OK", genre, corps)
}

pub fn chaine(s: &str) -> String {
    let mut r = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => r.extend(['\\', c]),
            c if c < ' ' => {
                let _ = write!(r, "\\u{:04x}", c as u32);
            }
            c => r.push(c),
        }
    }
    r + "\""
}

fn avions(r: &Relais, t: Instant) -> String {
    let mut pilotes: Vec<_> = r.pilotes.values().collect();
    pilotes.sort_by_key(|p| p.numero);
    let liste: Vec<String> = pilotes
        .iter()
        .map(|p| {
            let e = &p.etat;
            format!(
                r#"{{"id":{},"nom":{},"type":{},"lat":{:.6},"lon":{:.6},"alt":{:.1},"cap":{:.1},"vn":{:.2},"ve":{:.2},"vh":{:.2},"sol":{},"age":{:.2}}}"#,
                p.numero,
                chaine(&e.indicatif),
                chaine(&e.type_avion),
                e.lat,
                e.lon,
                e.alt,
                e.cap,
                e.v_nord,
                e.v_est,
                e.v_haut,
                e.au_sol,
                t.saturating_duration_since(p.vu).as_secs_f32(),
            )
        })
        .collect();
    format!("[{}]", liste.join(","))
}

/// Pistes, SID et STAR de l'aérodrome demandé. Elles viennent d'un simulateur, la page redemande jusqu'à la réponse.
fn procedures(corps: &[u8], r: &mut Relais) -> Result<String, &'static str> {
    let terrain = std::str::from_utf8(corps).ok().filter(|t| commun::fms::aerodrome(t)).ok_or("400 Bad Request")?;
    let simulateur = r.pilotes.values().any(|p| p.plan.is_some());
    if !r.procedures.contains_key(terrain) && simulateur && r.procedures.len() < TERRAINS_MAX {
        r.procedures.insert(terrain.into(), Procedures { demande: Instant::now(), parties: Default::default() });
    }
    let texte = r.procedures.get(terrain).and_then(Procedures::texte).map_or("null".into(), |t| chaine(&t));
    Ok(format!(r#"{{"simulateur":{simulateur},"texte":{texte}}}"#))
}

/// Ce que le dernier plan envoyé est devenu, pour chaque simulateur qui sait le charger.
fn envoi(r: &Relais) -> String {
    let numero = r.envoi.as_ref().map_or(0, |e| e.numero);
    let mut pilotes: Vec<_> = r.pilotes.values().filter_map(|p| Some((p, p.plan.as_ref()?))).collect();
    pilotes.sort_by_key(|(p, _)| p.numero);
    let liste: Vec<String> = pilotes
        .iter()
        .map(|(p, (connu, bilan))| {
            let bilan = if *connu == numero { bilan.as_str() } else { "" };
            format!(r#"{{"nom":{},"bilan":{}}}"#, chaine(&p.etat.indicatif), chaine(bilan))
        })
        .collect();
    format!(r#"{{"numero":{numero},"simulateurs":[{}]}}"#, liste.join(","))
}

fn traces(r: &Relais) -> String {
    let liste: Vec<String> = r
        .pilotes
        .values()
        .map(|p| {
            let points: Vec<String> = p.trace.iter().map(|(lat, lon)| format!("[{lat:.5},{lon:.5}]")).collect();
            format!(r#"{{"id":{},"points":[{}]}}"#, p.numero, points.join(","))
        })
        .collect();
    format!("[{}]", liste.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textes_echappes() {
        assert_eq!(chaine("A\"B\\<\n"), "\"A\\\"B\\\\<\\u000a\"");
    }

    #[test]
    fn pages() {
        let coffre = commun::crypto::Coffre::depuis_hex(&commun::crypto::nouvelle_cle_hex()).unwrap();
        let relais = Arc::new(Mutex::new(Relais::nouveau(coffre)));
        let site = Site { relais, plaques: None, meteo: Meteo::default(), notam: Notam::default(), vents: Vents::default() };
        assert_eq!(page("GET /avions.json?x=1 HTTP/1.1", &site).2, b"[]");
        assert!(page("GET / HTTP/1.1", &site).2.starts_with(b"<!doctype html>"));
        for fichier in ["aero.json", "espagne.json", "pdf.mjs", "pdf.worker.mjs"] {
            assert!(page(&format!("GET /{fichier} HTTP/1.1"), &site).2.starts_with(&[0x1f, 0x8b]));
        }
        assert_eq!(page("GET /cle.txt HTTP/1.1", &site).0, "404 Not Found");
        assert_eq!(page("POST / HTTP/1.1", &site).0, "405 Method Not Allowed");
    }

    #[test]
    fn code_exige_pour_modifier() {
        let coffre = commun::crypto::Coffre::depuis_hex(&commun::crypto::nouvelle_cle_hex()).unwrap();
        let relais = Arc::new(Mutex::new(Relais::nouveau(coffre)));
        let (dossier, p) = crate::plaques::tests::essai("code");
        let (q, jpeg) = ("/cartes?nom=A&l=1&h=1&a=1&b=0&x=0&y=0 HTTP/1.1", [0xff, 0xd8, 0xff]);
        assert_eq!(modifier("POST", q, "faux", &jpeg, Some(&p), &relais).0, "403 Forbidden");
        let (statut, fiche) = modifier("POST", q, p.code(), &jpeg, Some(&p), &relais);
        assert_eq!(statut, "200 OK");
        let id = fiche.split([':', ',']).nth(1).unwrap().to_string();
        let image = format!("/cartes/{id}.jpg HTTP/1.1");
        let site = Site { relais, plaques: Some(p), meteo: Meteo::default(), notam: Notam::default(), vents: Vents::default() };
        let p = site.plaques.as_ref().unwrap();
        assert_eq!(page(&format!("GET {image}"), &site).2, jpeg);
        assert_eq!(page("GET /cartes/../code-carte.txt HTTP/1.1", &site).0, "404 Not Found");
        assert_eq!(modifier("DELETE", &image, "", &[], Some(p), &site.relais).0, "403 Forbidden");
        assert_eq!(modifier("DELETE", &image, p.code(), &[], Some(p), &site.relais).0, "200 OK");
        assert_eq!(modifier("DELETE", &image, p.code(), &[], Some(p), &site.relais).0, "404 Not Found");
        assert_eq!(modifier("POST", "/plan HTTP/1.1", "", b"110", Some(p), &site.relais).0, "403 Forbidden");
        assert_eq!(modifier("POST", "/plan HTTP/1.1", p.code(), b"110\n42 2 LFMP", Some(p), &site.relais).0, "200 OK");
        assert!(page("GET /plan.json HTTP/1.1", &site).2.ends_with(b"\"LFMP\"]]}"));
        let trajet = b"42 2 LFMP\n43 3 LFMT";
        assert_eq!(modifier("POST", "/envoi HTTP/1.1", "", trajet, Some(p), &site.relais).0, "403 Forbidden");
        assert_eq!(modifier("POST", "/envoi HTTP/1.1", p.code(), trajet, Some(p), &site.relais).0, "200 OK");
        let demander = |t: &[u8]| modifier("POST", "/procedures HTTP/1.1", p.code(), t, Some(p), &site.relais);
        assert_eq!(demander(b"LFMP").1, r#"{"simulateur":false,"texte":null}"#);
        assert_eq!(demander(b"../x").0, "400 Bad Request");
        assert!(page("GET /envoi.json HTTP/1.1", &site).2.ends_with(b"\"simulateurs\":[]}"));
        std::fs::remove_dir_all(dossier).unwrap();
    }
}
