//! Page web : carte en direct des avions connectés.
use crate::Relais;
use std::{
    fmt::Write as _,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

const VISITEURS_MAX: usize = 32;
const FONDS: &str = "https://tile.openstreetmap.org https://*.tile.opentopomap.org https://data.geopf.fr";

/// Sert la page dans un fil séparé. Le relais continue même si le port est déjà pris.
pub fn servir(port: u16, relais: Arc<Mutex<Relais>>) {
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
            let (relais, visiteurs) = (relais.clone(), visiteurs.clone());
            std::thread::spawn(move || {
                let _ = repondre(prise, &relais);
                visiteurs.fetch_sub(1, Ordering::Relaxed);
            });
        }
    });
}

fn repondre(mut prise: TcpStream, relais: &Mutex<Relais>) -> std::io::Result<()> {
    prise.set_read_timeout(Some(Duration::from_secs(3)))?;
    prise.set_write_timeout(Some(Duration::from_secs(10)))?;
    let limite = Instant::now() + Duration::from_secs(5);
    let mut demande = Vec::new();
    let mut tampon = [0u8; 2048];
    while !demande.windows(4).any(|f| f == b"\r\n\r\n") {
        let n = prise.read(&mut tampon)?;
        if n == 0 || demande.len() > 16_384 || Instant::now() > limite {
            return Ok(());
        }
        demande.extend_from_slice(&tampon[..n]);
    }
    let premiere = demande.split(|&o| o == b'\r').next().unwrap_or(&[]);
    let (statut, genre, corps) = page(&String::from_utf8_lossy(premiere), relais);
    let codage = if corps.starts_with(&[0x1f, 0x8b]) { "Content-Encoding: gzip\r\n" } else { "" };
    let entete = format!(
        "HTTP/1.1 {statut}\r\nContent-Type: {genre}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n{codage}\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: strict-origin-when-cross-origin\r\n\
         Content-Security-Policy: default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: {FONDS}\r\n\r\n",
        corps.len()
    );
    prise.write_all(entete.as_bytes())?;
    if !premiere.starts_with(b"HEAD ") {
        prise.write_all(&corps)?;
    }
    Ok(())
}

fn page(demande: &str, relais: &Mutex<Relais>) -> (&'static str, &'static str, Vec<u8>) {
    const JSON: &str = "application/json";
    const JS: &str = "text/javascript; charset=utf-8";
    const CSS: &str = "text/css; charset=utf-8";
    let mut mots = demande.split(' ');
    if !matches!(mots.next(), Some("GET" | "HEAD")) {
        return ("405 Method Not Allowed", "text/plain", vec![]);
    }
    let chemin = mots.next().unwrap_or("").split('?').next().unwrap_or("");
    let (genre, corps) = match chemin {
        "/" => ("text/html; charset=utf-8", include_bytes!("../web/index.html").to_vec()),
        "/carte.css" => (CSS, include_bytes!("../web/carte.css").to_vec()),
        "/carte.js" => (JS, include_bytes!("../web/carte.js").to_vec()),
        "/superposition.js" => (JS, include_bytes!("../web/superposition.js").to_vec()),
        "/pdf.mjs" => (JS, include_bytes!("../web/pdfjs/pdf.min.mjs.gz").to_vec()),
        "/pdf.worker.mjs" => (JS, include_bytes!("../web/pdfjs/pdf.worker.min.mjs.gz").to_vec()),
        "/aero.js" => (JS, include_bytes!("../web/aero.js").to_vec()),
        "/aero.json" => (JSON, include_bytes!("../web/aero.json.gz").to_vec()),
        "/icone.svg" => ("image/svg+xml", include_bytes!("../web/icone.svg").to_vec()),
        "/leaflet.css" => (CSS, include_bytes!("../web/leaflet/leaflet.css").to_vec()),
        "/leaflet.js" => (JS, include_bytes!("../web/leaflet/leaflet.js").to_vec()),
        "/avions.json" => (JSON, avions(&relais.lock().unwrap(), Instant::now()).into_bytes()),
        "/traces.json" => (JSON, traces(&relais.lock().unwrap()).into_bytes()),
        _ => return ("404 Not Found", "text/plain; charset=utf-8", "Page introuvable".into()),
    };
    ("200 OK", genre, corps)
}

fn chaine(s: &str) -> String {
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
        let relais = Mutex::new(Relais::nouveau(coffre));
        assert_eq!(page("GET /avions.json?x=1 HTTP/1.1", &relais).2, b"[]");
        assert!(page("GET / HTTP/1.1", &relais).2.starts_with(b"<!doctype html>"));
        for fichier in ["aero.json", "pdf.mjs", "pdf.worker.mjs"] {
            assert!(page(&format!("GET /{fichier} HTTP/1.1"), &relais).2.starts_with(&[0x1f, 0x8b]));
        }
        assert_eq!(page("GET /cle.txt HTTP/1.1", &relais).0, "404 Not Found");
        assert_eq!(page("POST / HTTP/1.1", &relais).0, "405 Method Not Allowed");
    }
}
