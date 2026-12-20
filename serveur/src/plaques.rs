//! Cartes d'aéroport posées par le groupe, rangées à côté de la clé.
use crate::carte::chaine;
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const TAILLE_MAX: usize = 8 << 20;
const NOMBRE_MAX: usize = 200;
const NOM_MAX: usize = 60;

pub struct Plaques {
    pub donnees: PathBuf,
    dossier: PathBuf,
    code: String,
}

impl Plaques {
    /// `donnees` est le dossier qui contient la clé du groupe.
    pub fn ouvrir(donnees: &Path) -> io::Result<Plaques> {
        let dossier = donnees.join("cartes");
        fs::create_dir_all(&dossier)?;
        let fichier = donnees.join("code-carte.txt");
        let code = match fs::read_to_string(&fichier) {
            Ok(c) => c.trim().to_string(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let c = commun::crypto::nouvelle_cle_hex();
                let c = format!("{}-{}", &c[..5], &c[5..10]);
                fs::write(&fichier, format!("{c}\n"))?;
                c
            }
            Err(e) => return Err(e),
        };
        if simple(&code).is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "code-carte.txt est vide"));
        }
        Ok(Plaques { donnees: donnees.to_path_buf(), dossier, code })
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn autorise(&self, code: &str) -> bool {
        simple(code) == simple(&self.code)
    }

    fn numeros(&self) -> Vec<u64> {
        let mut n: Vec<u64> = fs::read_dir(&self.dossier)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| f.file_name().to_str()?.strip_suffix(".json")?.parse().ok())
            .collect();
        n.sort_unstable();
        n
    }

    fn chemin(&self, id: u64, suffixe: &str) -> PathBuf {
        self.dossier.join(format!("{id}.{suffixe}"))
    }

    pub fn liste(&self) -> String {
        let l: Vec<String> =
            self.numeros().into_iter().filter_map(|id| fs::read_to_string(self.chemin(id, "json")).ok()).collect();
        format!("[{}]", l.join(","))
    }

    pub fn image(&self, id: u64) -> Option<Vec<u8>> {
        fs::read(self.chemin(id, "jpg")).ok()
    }

    /// Range l'image et renvoie sa fiche, ou le statut HTTP de l'erreur.
    pub fn ajouter(&self, parametres: &str, image: &[u8]) -> Result<String, &'static str> {
        let valeur = |cle: &str| {
            parametres.split('&').find_map(|p| p.split_once('=').filter(|(c, _)| *c == cle)).map(|(_, v)| v)
        };
        let nombre = |cle: &str| valeur(cle)?.parse::<f64>().ok().filter(|v| v.is_finite());
        const INVALIDE: &str = "400 Bad Request";
        if !image.starts_with(&[0xff, 0xd8, 0xff]) {
            return Err(INVALIDE);
        }
        let nom: String = decoder(valeur("nom").unwrap_or("")).chars().take(NOM_MAX).collect();
        let mut fiche = format!("\"nom\":{}", chaine(&nom));
        for cle in ["l", "h", "a", "b", "x", "y"] {
            fiche += &format!(",\"{cle}\":{:?}", nombre(cle).ok_or(INVALIDE)?);
        }
        if self.numeros().len() >= NOMBRE_MAX {
            return Err("507 Insufficient Storage");
        }
        let mut id = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_millis() as u64);
        let erreur = |e: io::Error| {
            eprintln!("Carte non enregistrée : {e}");
            "500 Internal Server Error"
        };
        // Réserve un numéro jamais utilisé, même si deux cartes arrivent ensemble.
        let mut fichier = loop {
            match fs::OpenOptions::new().write(true).create_new(true).open(self.chemin(id, "jpg")) {
                Ok(f) => break f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => id += 1,
                Err(e) => return Err(erreur(e)),
            }
        };
        let fiche = format!("{{\"id\":{id},{fiche}}}");
        // La fiche vient en dernier : une carte incomplète n'apparaît jamais.
        let provisoire = self.chemin(id, "tmp");
        io::Write::write_all(&mut fichier, image)
            .and_then(|_| fs::write(&provisoire, &fiche))
            .and_then(|_| fs::rename(&provisoire, self.chemin(id, "json")))
            .map_err(|e| {
                let _ = fs::remove_file(self.chemin(id, "jpg"));
                let _ = fs::remove_file(&provisoire);
                erreur(e)
            })?;
        Ok(fiche)
    }

    pub fn retirer(&self, id: u64) -> io::Result<()> {
        fs::remove_file(self.chemin(id, "json"))?;
        fs::remove_file(self.chemin(id, "jpg"))
    }
}

/// Le code se tape avec ou sans tiret, en majuscules ou non.
fn simple(code: &str) -> String {
    code.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

fn decoder(s: &str) -> String {
    let (o, mut r, mut i) = (s.as_bytes(), vec![], 0);
    while i < o.len() {
        let code = (o[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        r.push(code.unwrap_or(o[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&r).into_owned()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn essai(nom: &str) -> (PathBuf, Plaques) {
        let d = std::env::temp_dir().join(format!("vol-ensemble-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let p = Plaques::ouvrir(&d).unwrap();
        (d, p)
    }

    #[test]
    fn range_et_retire() {
        let (d, p) = essai("range");
        let q = "nom=LFMP%20%C3%A0%20vue%22&l=10&h=20&a=1e-9&b=-2e-9&x=0.5&y=0.25";
        let jpeg = [0xff, 0xd8, 0xff, 1];
        assert!(p.ajouter(q, b"<html>").is_err());
        assert!(p.ajouter("nom=x&l=NaN", &jpeg).is_err());
        let fiche = p.ajouter(q, &jpeg).unwrap();
        assert!(fiche.ends_with(r#""nom":"LFMP à vue\"","l":10.0,"h":20.0,"a":1e-9,"b":-2e-9,"x":0.5,"y":0.25}"#), "{fiche}");
        p.ajouter(q, &jpeg).unwrap();
        // Un redémarrage garde les cartes et le code.
        let p2 = Plaques::ouvrir(&d).unwrap();
        assert!(p2.autorise(&p.code().to_uppercase().replace('-', " ")) && !p2.autorise(""));
        let ids = p2.numeros();
        assert_eq!(ids.len(), 2);
        assert_eq!(p2.image(ids[0]).unwrap(), jpeg);
        p2.retirer(ids[0]).unwrap();
        assert!(p.image(ids[0]).is_none() && p.liste().matches("\"id\"").count() == 1);
        fs::remove_dir_all(d).unwrap();
    }
}
