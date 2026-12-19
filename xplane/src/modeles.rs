//! Choisit et charge un modèle 3D pour représenter l'avion d'un autre pilote.
//!
//! Sources : les packs « CSL » présents dans Resources/plugins (fichiers
//! xsb_aircraft.txt), sinon les avions statiques livrés avec X-Plane.
use crate::xplm::*;
use commun::protocole::{feux, Etat};
use std::{
    collections::{BTreeSet, HashMap},
    ffi::CString,
    fs,
    path::{Path, PathBuf},
    ptr::null,
};

const ANCIEN: &[u8] = b"libxplanemp/";
const NOUVEAU: &str = "volensemble/";

#[derive(Clone, Debug, Default)]
pub struct Modele {
    pub nom: String,
    oaci: String,
    compagnie: String,
    pieces: Vec<Piece>,
    /// Hauteur de l'origine du modèle au-dessus de ses roues.
    decalage: f64,
    /// Modèle de pack, à adapter avant chargement.
    pack: bool,
}

#[derive(Clone, Debug)]
struct Piece {
    obj: PathBuf,
    texture: Option<String>,
    texture_lit: Option<String>,
}

pub fn inventaire(xplane: &Path) -> Vec<Modele> {
    let mut fichiers = vec![];
    chercher(&xplane.join("Resources/plugins"), 4, &mut |p| {
        if p.file_name().is_some_and(|n| n == "xsb_aircraft.txt") {
            fichiers.push(p.to_path_buf());
        }
    });
    fichiers.sort();
    let textes: Vec<(PathBuf, String)> = fichiers
        .iter()
        .filter_map(|f| {
            let t = String::from_utf8_lossy(&fs::read(f).ok()?).into_owned();
            Some((f.parent()?.to_path_buf(), t))
        })
        .collect();
    let mut paquets = HashMap::new();
    for (dossier, texte) in &textes {
        for l in texte.lines() {
            if let Some(nom) = l.strip_prefix("EXPORT_NAME") {
                paquets.insert(nom.trim().to_string(), dossier.clone());
            }
        }
    }
    let mut modeles: Vec<Modele> = textes.iter().flat_map(|(_, t)| lire_pack(t, &paquets)).collect();

    let objets = xplane.join("Resources/default scenery");
    let mut statiques = vec![];
    for d in ["sim objects/apt_aircraft", "airport scenery/Aircraft"] {
        chercher(&objets.join(d), 4, &mut |p| {
            if p.extension().is_some_and(|e| e == "obj") {
                statiques.push(p.to_path_buf());
            }
        });
    }
    statiques.sort();
    for obj in statiques {
        let nom = obj.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let oaci = match nom.split('_').next().unwrap_or("") {
            "738" => "B738".to_string(),
            "747United" => "B744".into(),
            "KingAirC90B" => "BE9L".into(),
            "Cessna" => "C172".into(),
            "ask" => "AS21".into(),
            n => n.to_uppercase(),
        };
        let pieces = vec![Piece { obj, texture: None, texture_lit: None }];
        modeles.push(Modele { nom, oaci, pieces, ..Default::default() });
    }
    modeles
}

fn chercher(dossier: &Path, profondeur: u8, f: &mut dyn FnMut(&Path)) {
    for e in fs::read_dir(dossier).into_iter().flatten().flatten() {
        let p = e.path();
        if !p.is_dir() {
            f(&p);
        } else if profondeur > 0 {
            chercher(&p, profondeur - 1, f);
        }
    }
}

fn lire_pack(texte: &str, paquets: &HashMap<String, PathBuf>) -> Vec<Modele> {
    let chemin = |s: &str| {
        let (paquet, reste) = s.split_once([':', '/'])?;
        Some(paquets.get(paquet)?.join(reste.replace(':', "/")))
    };
    let mut modeles: Vec<Modele> = vec![];
    for l in texte.lines() {
        let mots: Vec<&str> = l.split_whitespace().collect();
        match (mots.first().copied(), modeles.last_mut()) {
            (Some("OBJ8_AIRCRAFT"), _) => modeles.push(Modele {
                nom: mots[1..].join(" "),
                pack: true,
                ..Default::default()
            }),
            (Some("OBJ8"), Some(m)) if mots.len() >= 4 => {
                if let Some(obj) = chemin(mots[3]) {
                    let t = |i: usize| mots.get(i).map(|s| s.to_string());
                    m.pieces.push(Piece { obj, texture: t(4), texture_lit: t(5) });
                }
            }
            (Some("VERT_OFFSET"), Some(m)) if mots.len() >= 2 => {
                m.decalage = mots[1].parse().unwrap_or(0.0);
            }
            (Some("ICAO" | "AIRLINE" | "LIVERY"), Some(m)) if mots.len() >= 2 && m.oaci.is_empty() => {
                m.oaci = mots[1].to_uppercase();
                m.compagnie = mots.get(2).unwrap_or(&"").to_uppercase();
            }
            _ => {}
        }
    }
    modeles.retain(|m| !m.pieces.is_empty() && !m.oaci.is_empty());
    modeles
}

/// Types ressemblants, du plus proche au plus éloigné.
fn equivalents(oaci: &str) -> &'static [&'static str] {
    let commence = |l: &[&str]| l.iter().any(|p| oaci.starts_with(p));
    if commence(&["B74", "A38"]) {
        &["B744", "A388"]
    } else if commence(&["A30", "A33", "A34", "A35", "B76", "B77", "B78", "MD11", "DC10"]) {
        &["A333", "B763", "B744"]
    } else if commence(&["MD8", "MD9", "DC9", "B71", "CRJ", "F70", "F100", "E1", "E2", "E7", "BCS", "A22", "RJ"]) {
        &["E190", "A319", "A320"]
    } else if commence(&["A2", "A3"]) {
        &["A320", "B738"]
    } else if commence(&["B7", "B38", "B39", "B3X"]) {
        &["B738", "A320"]
    } else if commence(&["AT4", "AT7", "DH8", "SF34", "SB20"]) {
        &["AT72", "DH8D"]
    } else if commence(&["F1", "F2", "F3", "F4", "F5", "FA18", "RFAL", "EUFI", "MIR", "SU"]) {
        &["F16", "F4"]
    } else if commence(&["C25", "C5", "C6", "C7", "CL", "GL", "FA", "LJ", "E5", "H25", "PC24", "PRM", "HDJT"]) {
        &["E55P", "C750", "SF50", "B738"]
    } else if commence(&["BE9", "B350", "BE2", "BE30", "TBM", "PC12", "PC6", "DHC", "C208", "SW4"]) {
        &["PC12", "BE9L", "C208"]
    } else if commence(&["BE5", "BE6", "BE7", "DA42", "DA62", "PA3", "PA44", "C3", "C4", "P68"]) {
        &["BE58"]
    } else if commence(&["R22", "R44", "R66", "EC", "H1", "AS3", "B4", "S76", "UH", "B505"]) {
        &["B06", "AS50", "EC75"]
    } else if commence(&["DA4", "DA2", "BE36", "BE35", "M20", "RV", "PA46", "COL"]) {
        &["SR22", "DV20"]
    } else if commence(&["DR4", "PA28", "P28"]) {
        &["DR40", "PA28"]
    } else {
        &[]
    }
}

/// Code compagnie d'un indicatif comme AFR1234.
fn compagnie(indicatif: &str) -> &str {
    match indicatif.as_bytes() {
        [a, b, c, d, ..] if [a, b, c].iter().all(|l| l.is_ascii_alphabetic()) && d.is_ascii_digit() => {
            &indicatif[..3]
        }
        _ => "",
    }
}

pub fn choisir<'a>(modeles: &'a [Modele], oaci: &str, indicatif: &str) -> Option<&'a Modele> {
    let oaci = oaci.to_uppercase();
    let cie = compagnie(indicatif).to_uppercase();
    let mut types = vec![oaci.as_str()];
    types.extend(equivalents(&oaci));
    types.extend(["C172", "B738"]);
    types
        .into_iter()
        .filter(|t| !t.is_empty())
        .find_map(|t| {
            let du_type = || modeles.iter().filter(move |m| m.oaci == t);
            du_type()
                .find(|m| !cie.is_empty() && m.compagnie == cie)
                .or_else(|| du_type().find(|m| m.compagnie.is_empty()))
                .or_else(|| du_type().next())
        })
        .or(modeles.first())
}

/// Un modèle chargé et placé dans le monde.
pub struct Figurant {
    pieces: Vec<(Objet, Instance)>,
    parametres: Vec<String>,
    /// Hauteur de l'origine du modèle au-dessus de ses roues.
    pub hauteur: f64,
}

impl Figurant {
    /// `cache` reçoit une copie adaptée des objets ; les packs ne sont pas modifiés.
    pub fn charger(m: &Modele, xplane: &Path, cache: &Path, refs: &mut Enregistrees) -> Result<Self, String> {
        let mut parametres = BTreeSet::new();
        let mut chemins = vec![];
        for (i, p) in m.pieces.iter().enumerate() {
            let octets = fs::read(&p.obj).map_err(|e| format!("{} : {e}", p.obj.display()))?;
            if m.pack {
                let dossier = p.obj.parent().unwrap_or(Path::new(""));
                let prefixe = relatif(cache, dossier);
                let copie = adapter(&octets, p, &prefixe, &mut parametres);
                let nom: String =
                    m.nom.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
                let vers = cache.join(format!("{nom}_{i}.obj"));
                fs::create_dir_all(cache)
                    .and_then(|_| fs::write(&vers, copie))
                    .map_err(|e| format!("{} : {e}", vers.display()))?;
                chemins.push(vers);
            } else {
                chemins.push(p.obj.clone());
            }
        }
        let parametres: Vec<String> = parametres.into_iter().collect();
        for p in &parametres {
            refs.assurer(p);
        }
        let noms: Vec<CString> = parametres.iter().map(|p| c(p)).collect();
        let mut liste: Vec<_> = noms.iter().map(|n| n.as_ptr()).collect();
        liste.push(null());
        let mut f = Figurant {
            pieces: vec![],
            parametres,
            hauteur: m.decalage,
        };
        for chemin in chemins {
            let chemin = chemin.strip_prefix(xplane).unwrap_or(&chemin).to_string_lossy().into_owned();
            unsafe {
                let objet = XPLMLoadObject(c(&chemin).as_ptr());
                if objet.is_null() {
                    return Err(format!("objet illisible : {chemin}"));
                }
                let instance = XPLMCreateInstance(objet, liste.as_ptr());
                f.pieces.push((objet, instance));
                if instance.is_null() {
                    return Err(format!("instance refusée : {chemin}"));
                }
            }
        }
        Ok(f)
    }

    pub fn placer(&self, position: [f64; 3], tangage: f32, roulis: f32, cap: f32, e: &Etat) {
        let info = InfoDessin {
            taille: std::mem::size_of::<InfoDessin>() as i32,
            x: position[0] as f32,
            y: position[1] as f32,
            z: position[2] as f32,
            tangage,
            cap,
            roulis,
        };
        let valeurs: Vec<f32> = self.parametres.iter().map(|p| valeur(p, e)).chain([0.0]).collect();
        for (_, instance) in &self.pieces {
            unsafe { XPLMInstanceSetPosition(*instance, &info, valeurs.as_ptr()) }
        }
    }
}

impl Drop for Figurant {
    fn drop(&mut self) {
        for (objet, instance) in &self.pieces {
            unsafe {
                if !instance.is_null() {
                    XPLMDestroyInstance(*instance);
                }
                XPLMUnloadObject(*objet);
            }
        }
    }
}

fn valeur(parametre: &str, e: &Etat) -> f32 {
    let feu = |bit: u8| if e.feux & bit != 0 { 1.0 } else { 0.0 };
    match parametre.rsplit('/').next().unwrap_or("") {
        "gear_ratio" => e.train,
        "flap_ratio" | "slat_ratio" => e.volets,
        "spoiler_ratio" | "speed_brake_ratio" => e.aerofreins,
        "thrust_ratio" => e.gaz.max(0.0),
        "beacon_lites_on" => feu(feux::BEACON),
        "nav_lites_on" => feu(feux::NAV),
        "strobe_lites_on" => feu(feux::STROBE),
        "landing_lites_on" => feu(feux::ATTERRISSAGE),
        "taxi_lites_on" => feu(feux::ROULAGE),
        _ => 0.0,
    }
}

/// Chemin de `vers` relatif à `depuis`, avec une barre finale.
fn relatif(depuis: &Path, vers: &Path) -> String {
    let (a, b): (Vec<_>, Vec<_>) = (depuis.components().collect(), vers.components().collect());
    let n = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut s = "../".repeat(a.len() - n);
    for p in &b[n..] {
        s.push_str(&p.as_os_str().to_string_lossy());
        s.push('/');
    }
    s
}

/// Applique la livrée et remplace les datarefs du pack par les nôtres,
/// pour ne pas dépendre du plugin d'origine.
fn adapter(obj: &[u8], p: &Piece, prefixe: &str, parametres: &mut BTreeSet<String>) -> Vec<u8> {
    let mut sortie = Vec::with_capacity(obj.len() + 1024);
    for ligne in obj.split(|&o| o == b'\n') {
        let ligne = ligne.strip_suffix(b"\r").unwrap_or(ligne);
        let texte = String::from_utf8_lossy(ligne);
        let mut mots = texte.split_whitespace();
        let premier = mots.next().unwrap_or("");
        if premier.starts_with("TEXTURE") {
            let reste: Vec<&str> = mots.collect();
            let remplace = match premier {
                "TEXTURE" => p.texture.as_deref(),
                "TEXTURE_LIT" => p.texture_lit.as_deref(),
                _ => None,
            };
            if let Some(fichier) = remplace.or(reste.last().copied()) {
                // TEXTURE_NORMAL peut porter une échelle avant le nom du fichier.
                let avant = reste.split_last().map(|(_, r)| r.join(" ")).unwrap_or_default();
                let avant = if remplace.is_some() || avant.is_empty() { String::new() } else { avant + " " };
                sortie.extend(format!("{premier} {avant}{prefixe}{fichier}\n").bytes());
                continue;
            }
        }
        match ligne.windows(ANCIEN.len()).position(|f| f == ANCIEN) {
            Some(i) => {
                let suite = &ligne[i + ANCIEN.len()..];
                let fin = suite.iter().position(u8::is_ascii_whitespace).unwrap_or(suite.len());
                let nom = format!("{NOUVEAU}{}", String::from_utf8_lossy(&suite[..fin]));
                sortie.extend(&ligne[..i]);
                sortie.extend(nom.bytes());
                sortie.extend(&suite[fin..]);
                parametres.insert(nom);
            }
            None => sortie.extend(ligne),
        }
        sortie.push(b'\n');
    }
    sortie
}

/// Datarefs créés par le plugin pour animer les modèles.
#[derive(Default)]
pub struct Enregistrees(HashMap<String, DataRef>);

impl Enregistrees {
    fn assurer(&mut self, nom: &str) {
        self.0.entry(nom.to_string()).or_insert_with(|| creer_dataref(nom));
    }
}

impl Drop for Enregistrees {
    fn drop(&mut self) {
        for d in self.0.values() {
            unsafe { XPLMUnregisterDataAccessor(*d) }
        }
    }
}
