//! Correspondance entre types OACI et avions de Flight Simulator.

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

/// Titres à essayer dans l'ordre : `choix` (modeles.txt, puis avions déjà pilotés), avions
/// installés du même type, puis proches. `le_mien` existe forcément, il sert de dernier recours.
pub fn candidats(oaci: &str, choix: &[(String, String)], installes: &[(String, String)], le_mien: &str) -> Vec<String> {
    let oaci = oaci.to_uppercase();
    let mut liste: Vec<String> = choix
        .iter()
        .filter(|(t, titre)| t.eq_ignore_ascii_case(&oaci) && !titre.is_empty())
        .map(|(_, titre)| titre.clone())
        .collect();
    let famille = TYPES.iter().find(|(types, _, _)| types.iter().any(|t| oaci.starts_with(t)));
    let chercher = |mot: &str| {
        let titres = installes.iter().map(|(_, t)| t).filter(|t| t.to_lowercase().contains(mot));
        titres.min_by_key(|t| t.len()).cloned()
    };
    if !oaci.is_empty() {
        let mut memes: Vec<&String> = installes.iter().filter(|(t, _)| *t == oaci).map(|(_, titre)| titre).collect();
        memes.sort_by_key(|t| t.len());
        liste.extend(memes.into_iter().take(3).cloned());
        liste.extend(chercher(&oaci.to_lowercase()));
    }
    if let Some((_, mots, connus)) = famille {
        liste.extend(mots.iter().filter_map(|m| chercher(m)));
        liste.extend(connus.iter().map(|t| t.to_string()));
    }
    if !le_mien.is_empty() {
        liste.push(le_mien.to_string());
    }
    let mut vus = std::collections::HashSet::new();
    liste.retain(|t| vus.insert(t.clone()));
    liste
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

    #[test]
    fn ordre_des_candidats() {
        let installes = ["Cessna 172 Classic Floats", "Cessna 172 Classic"].map(|t| (String::new(), t.to_string()));
        let choix = vec![("c172".to_string(), "Mon 172".to_string())];
        assert_eq!(
            candidats("C172", &choix, &installes, "DA62 Asobo"),
            ["Mon 172", "Cessna 172 Classic", "Cessna Skyhawk G1000 Asobo", "DA62 Asobo"]
        );
        assert_eq!(candidats("ZZZZ", &[], &[], "DA62 Asobo"), ["DA62 Asobo"]);
        // Le type déclaré suffit, même si le titre ne dit rien.
        let installes = [("DR40".to_string(), "Avion 7".to_string())];
        assert_eq!(candidats("DR40", &[], &installes, "Baron")[0], "Avion 7");
    }
}
