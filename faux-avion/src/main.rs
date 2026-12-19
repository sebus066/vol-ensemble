//! Avion de test : se place en patrouille près du premier pilote connecté.
//! Usage : faux-avion <serveur> <fichier de clé> [type] [mètres à droite] [mètres devant] [indicatif]
use commun::{
    client::Client,
    protocole::{feux, Etat},
    suivi::{decalage_m, deplacer},
};
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("Usage : faux-avion <serveur> <fichier de clé> [type] [droite] [devant] [indicatif]");
        std::process::exit(2);
    }
    let cle = std::fs::read_to_string(&args[1]).expect("fichier de clé illisible");
    let type_avion = args.get(2).cloned().unwrap_or_else(|| "C172".into());
    let metres = |i: usize, defaut: f64| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(defaut);
    let (droite, devant) = (metres(3, 25.0), metres(4, 35.0));
    let client = Client::connecter(&args[0], &cle).expect("connexion impossible");

    let mut etat = Etat {
        indicatif: args.get(5).cloned().unwrap_or_else(|| "TEST01".into()),
        type_avion,
        feux: feux::BEACON | feux::NAV | feux::STROBE,
        ..Default::default()
    };
    let mut affichage = Instant::now();
    loop {
        if let Some((_, chef)) = client.distants().first() {
            let (sin, cos) = (chef.cap as f64).to_radians().sin_cos();
            let (lat, lon) = deplacer(
                (chef.lat, chef.lon),
                devant * cos - droite * sin,
                devant * sin + droite * cos,
            );
            etat = Etat {
                indicatif: etat.indicatif,
                type_avion: etat.type_avion,
                lat,
                lon,
                ..chef.clone()
            };
            etat.feux = feux::BEACON | feux::NAV | feux::STROBE;
            if affichage.elapsed() > Duration::from_secs(2) {
                affichage = Instant::now();
                let (n, e) = decalage_m((chef.lat, chef.lon), (lat, lon));
                println!(
                    "{:?} | suit {} ({}) lat {:.5} lon {:.5} alt {:.0} m cap {:.0} sol {} | décalage {:.0} m",
                    client.liaison(), chef.indicatif, chef.type_avion, chef.lat, chef.lon,
                    chef.alt, chef.cap, chef.au_sol, n.hypot(e),
                );
            }
        }
        client.publier(etat.clone());
        std::thread::sleep(Duration::from_millis(20));
    }
}
