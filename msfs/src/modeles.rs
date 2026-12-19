//! Correspondance entre types OACI et avions de Flight Simulator.
use crate::simconnect::Modele;
use commun::config::Config;

/// Mots cherchés dans les titres d'avions, et titres connus de MSFS 2020.
const TYPES: &[(&[&str], &[&str], &[&str])] = &[
    (&["C172"], &["172", "skyhawk"], &["Cessna Skyhawk G1000 Asobo"]),
    (&["C152", "C150"], &["152"], &["Cessna 152 Asobo"]),
    (&["C208"], &["208", "caravan"], &["Cessna 208B Grand Caravan EX"]),
    (&["A19N", "A20N", "A21N", "A318", "A319", "A320", "A321"], &["a320", "a321", "a319"], &["Airbus A320 Neo Asobo"]),
    (&["B37", "B38", "B39", "B73"], &["737"], &["Airbus A320 Neo Asobo"]),
    (&["B78", "B77", "B76", "A30", "A33", "A34", "A35", "MD11"], &["787", "a330", "777"], &["Boeing 787-10 Asobo"]),
    (&["B74", "A38"], &["747", "a380"], &["Boeing 747-8i Asobo"]),
    (&["MD8", "MD9", "CRJ", "E1", "E2", "E7", "BCS", "A22", "F70", "F100"], &["crj", "e190", "a320"], &["Airbus A320 Neo Asobo"]),
    (&["C25", "C5", "C6", "C7", "SF50", "E5", "CL", "GL", "FA", "LJ", "PC24"], &["cj4", "longitude", "pc-24", "vision"], &["Cessna CJ4 Citation Asobo"]),
    (&["BE9", "BE20", "BE30", "B350", "AT4", "AT7", "DH8"], &["king air", "b350", "c90"], &["Beechcraft King Air 350i Asobo"]),
    (&["TBM", "PC12", "PC6", "EVOT", "PA46"], &["tbm", "pc-12"], &["TBM 930 Asobo"]),
    (&["DA62", "DA42", "BE58", "BE5", "BE6", "BE7", "PA3", "PA44", "P68", "C310", "C340", "C402", "C414", "C421"], &["da62", "baron"], &["DA62 Asobo"]),
    (&["SR2", "COL", "M20", "RV"], &["sr22"], &["SR22 Asobo"]),
    (&["DR4", "PA28", "P28"], &["dr400", "dr 400", "robin", "172", "skyhawk"], &["DR400 Asobo", "Cessna Skyhawk G1000 Asobo"]),
    (&["DA4", "DV20"], &["da40"], &["DA40-NG Asobo"]),
    (&["PA18", "J3", "L5", "SAVG"], &["savage", "cub"], &["Savage Cub Asobo"]),
    (&["F1", "F2", "F3", "F4", "F5", "RFAL", "EUFI", "MIR", "SU"], &["f/a-18", "f18", "f-18"], &["Extra 330 Asobo"]),
];

/// Avions connus : `choix` (type, modèle) décidés ou déjà pilotés, `disque` (type, titre)
/// lus dans les fichiers, `liste` (titre, livrée) donnée par Flight Simulator 2024.
pub struct Catalogue<'a> {
    pub choix: &'a [(String, Modele)],
    pub disque: &'a [(String, String)],
    pub liste: &'a [Modele],
}

/// Modèles à essayer dans l'ordre. `le_mien` existe forcément, il sert de dernier recours.
pub fn candidats(oaci: &str, c: &Catalogue, le_mien: &Modele) -> Vec<Modele> {
    let oaci = oaci.to_uppercase();
    // Sans livrée, Flight Simulator 2024 peut créer un avion invisible.
    let completer = |(titre, livree): Modele| match c.liste.iter().find(|(t, l)| *t == titre && !l.is_empty()) {
        Some((_, l)) if livree.is_empty() => (titre, l.clone()),
        _ => (titre, livree),
    };
    let choisis = c.choix.iter().filter(|(t, (titre, _))| t.eq_ignore_ascii_case(&oaci) && !titre.is_empty());
    let mut modeles: Vec<Modele> = choisis.map(|(_, m)| completer(m.clone())).collect();

    let famille = TYPES.iter().find(|(types, _, _)| types.iter().any(|t| oaci.starts_with(t)));
    // Les titres les plus courts désignent en général l'avion de base.
    let chercher = |mot: &str, combien: usize| {
        let tous = c.liste.iter().map(|(t, _)| t).chain(c.disque.iter().map(|(_, t)| t));
        let mut v: Vec<&String> = tous.filter(|t| t.to_lowercase().contains(mot)).collect();
        v.sort_by_key(|t| (t.len(), t.as_str()));
        v.dedup();
        v.into_iter().take(combien).cloned().collect::<Vec<_>>()
    };
    let mut titres = vec![];
    if !oaci.is_empty() {
        let mut memes: Vec<&String> = c.disque.iter().filter(|(t, _)| *t == oaci).map(|(_, titre)| titre).collect();
        memes.sort_by_key(|t| t.len());
        titres.extend(memes.into_iter().take(4).cloned());
        titres.extend(chercher(&oaci.to_lowercase(), 4));
    }
    if let Some((_, mots, connus)) = famille {
        titres.extend(mots.iter().flat_map(|m| chercher(m, 4)));
        titres.extend(connus.iter().map(|t| t.to_string()));
    }
    modeles.extend(titres.into_iter().map(|t| completer((t, String::new()))));
    if !le_mien.0.is_empty() {
        modeles.push(le_mien.clone());
    }
    let mut vus = std::collections::HashSet::new();
    modeles.retain(|m| vus.insert(m.clone()));
    modeles
}

/// Lignes « C172 = titre », avec la livrée après une tabulation.
pub fn lire_choix(texte: &str) -> Vec<(String, Modele)> {
    let decouper = |v: &str| {
        let (t, l) = v.split_once('\t').unwrap_or((v, ""));
        (t.trim().to_string(), l.trim().to_string())
    };
    Config::analyser(texte).entrees().iter().map(|(k, v)| (k.clone(), decouper(v))).collect()
}

pub fn ecrire_choix(oaci: &str, (titre, livree): &Modele) -> String {
    format!("{oaci} = {titre}\t{livree}\n")
}

/// Type OACI à partir de ATC MODEL, qui vaut « C172 » ou « TT:ATCCOM.AC_MODEL_A20N.0.text ».
pub fn type_oaci(atc_model: &str, titre: &str) -> String {
    let s = match atc_model.find("AC_MODEL") {
        Some(i) => atc_model[i + 8..].trim_start_matches(['_', ' ']).split('.').next().unwrap_or(""),
        None => atc_model.rsplit(':').next().unwrap_or(""),
    };
    let s = s.trim().to_uppercase();
    let plausible = (2..=4).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric());
    if plausible {
        return s;
    }
    let titre = titre.to_lowercase();
    TYPES
        .iter()
        .find(|(_, mots, _)| mots.iter().any(|m| titre.contains(m)))
        .map_or(String::new(), |(types, _, _)| match types[0] {
            "A19N" => "A320".into(),
            "B37" => "B738".into(),
            "B78" => "B789".into(),
            "B74" => "B748".into(),
            "C25" => "C25C".into(),
            "BE9" => "B350".into(),
            "TBM" => "TBM9".into(),
            "SR2" => "SR22".into(),
            "DR4" => "DR40".into(),
            "DA4" => "DA40".into(),
            "MD8" => "E190".into(),
            "F1" => "F18S".into(),
            t => t.into(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types() {
        assert_eq!(type_oaci("TT:ATCCOM.AC_MODEL_A20N.0.text", ""), "A20N");
        assert_eq!(type_oaci("ATCCOM.AC_MODEL C172.0.text", ""), "C172");
        assert_eq!(type_oaci("B738", ""), "B738");
        assert_eq!(type_oaci("$$:Skyhawk", "Cessna Skyhawk G1000 Asobo"), "C172");
        assert_eq!(type_oaci("", "Truc inconnu"), "");
    }

    fn m(t: &str, l: &str) -> Modele {
        (t.into(), l.into())
    }

    #[test]
    fn ordre_des_candidats() {
        let liste = [m("Cessna 172 Classic Floats", "A"), m("Cessna 172 Classic", ""), m("Cessna 172 Classic", "Bleue")];
        let choix = lire_choix("c172 = Mon 172\tRouge\nC172 = Cessna 172 Classic\n");
        let c = Catalogue { choix: &choix, disque: &[], liste: &liste };
        assert_eq!(
            candidats("C172", &c, &m("DA62 Asobo", "")),
            [
                m("Mon 172", "Rouge"),
                m("Cessna 172 Classic", "Bleue"),
                m("Cessna 172 Classic Floats", "A"),
                m("Cessna Skyhawk G1000 Asobo", ""),
                m("DA62 Asobo", "")
            ]
        );
        assert_eq!(candidats("ZZZZ", &c, &m("DA62 Asobo", "")), [m("DA62 Asobo", "")]);
        // Le type déclaré suffit, même si le titre ne dit rien.
        let disque = [("DR40".to_string(), "Avion 7".to_string())];
        let c = Catalogue { choix: &[], disque: &disque, liste: &[m("Avion 7", "Club")] };
        assert_eq!(candidats("DR40", &c, &m("Baron", ""))[0], m("Avion 7", "Club"));
    }

    #[test]
    fn choix_relus() {
        let modele = m("Robin DR400", "Club");
        assert_eq!(lire_choix(&ecrire_choix("DR40", &modele)), [("DR40".to_string(), modele)]);
    }
}
