//! Fichier config.txt, commun au plugin X-Plane et au programme Flight Simulator.
use std::path::Path;

const EXEMPLE: &str = "\
# Adresse du serveur (le port 24512 est utilisé si rien n'est précisé)
serveur =
# Clé du groupe : le contenu du fichier cle.txt du serveur
cle =
# Votre indicatif, 8 caractères au maximum. Avec AFR123, l'avion porte si possible la livrée Air France.
indicatif = PILOTE1
# X-Plane seulement : oui pour se connecter au démarrage
auto = non
";

pub struct Config(Vec<(String, String)>);

impl Config {
    /// Crée le fichier avec des explications s'il n'existe pas encore.
    pub fn lire(chemin: &Path) -> Config {
        if !chemin.exists() {
            let _ = std::fs::write(chemin, EXEMPLE);
        }
        let octets = std::fs::read(chemin).unwrap_or_default();
        Config::analyser(&String::from_utf8_lossy(&octets))
    }

    pub fn analyser(texte: &str) -> Config {
        Config(
            texte
                .trim_start_matches('\u{feff}') // ajouté par le Bloc-notes de Windows
                .lines()
                .filter(|l| !l.trim_start().starts_with('#'))
                .filter_map(|l| l.split_once('='))
                .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                .collect(),
        )
    }

    pub fn valeur(&self, nom: &str) -> String {
        self.0.iter().find(|(k, _)| k == nom).map(|(_, v)| v.clone()).unwrap_or_default()
    }

    pub fn entrees(&self) -> &[(String, String)] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_un_fichier_du_bloc_notes() {
        let c = Config::analyser("\u{feff}serveur = exemple.fr:24512\r\n# cle = non\r\ncle=abc\r\n");
        assert_eq!(c.valeur("serveur"), "exemple.fr:24512");
        assert_eq!(c.valeur("cle"), "abc");
        assert_eq!(c.valeur("absent"), "");
    }
}
