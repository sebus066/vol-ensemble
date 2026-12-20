//! Pistes, SID et STAR d'un aérodrome, dans les données du simulateur qui les a lues.
use crate::fms::Plan;
use std::collections::{BTreeMap, BTreeSet};

/// Une SID ou une STAR, avec ses pistes (aucune : toutes) et les points qui la relient à la route.
#[derive(Debug, Default)]
pub struct Procedure {
    pub pistes: BTreeSet<String>,
    /// Points au bout des transitions, du tronc commun et des tronçons de piste, du plus au moins prioritaire.
    pub bouts: [BTreeSet<String>; 3],
}

impl Procedure {
    pub fn bouts(&self) -> &BTreeSet<String> {
        self.bouts.iter().find(|b| !b.is_empty()).unwrap_or(&self.bouts[0])
    }
}

#[derive(Debug, Default)]
pub struct Terrain {
    pub pistes: BTreeSet<String>,
    pub sid: BTreeMap<String, Procedure>,
    pub star: BTreeMap<String, Procedure>,
}

/// Ce qui, dans les choix du plan, existe pour ce simulateur. Le reste est vide.
#[derive(Debug, Default, PartialEq)]
pub struct Choix {
    pub piste: String,
    pub procedure: String,
    /// Point de la route où commence ou finit la procédure.
    pub point: String,
    /// Ce point est une transition nommée de la procédure.
    pub transition: bool,
}

impl Terrain {
    /// Ce que la carte propose au choix, une ligne par procédure.
    pub fn texte(&self) -> String {
        let mettre = |v: &BTreeSet<String>| if v.is_empty() { "*".into() } else { v.iter().cloned().collect::<Vec<_>>().join(",") };
        let mut texte = format!("P {}\n", mettre(&self.pistes));
        for (lettre, liste) in [('D', &self.sid), ('A', &self.star)] {
            for (nom, p) in liste.iter().filter(|(_, p)| !p.bouts().is_empty()) {
                texte += &format!("{lettre} {nom} {} {}\n", mettre(&p.pistes), mettre(p.bouts()));
            }
        }
        texte
    }

    /// Garde la piste et la procédure que ce simulateur connaît. Les autres vont dans `refus`.
    fn choisir(&self, star: bool, piste: &str, nom: &str, point: Option<&str>, refus: &mut Vec<String>) -> Choix {
        let mut choix = Choix::default();
        if self.pistes.contains(piste) {
            choix.piste = piste.into();
        } else if !piste.is_empty() {
            refus.push(format!("piste {piste}"));
        }
        if nom.is_empty() {
            return choix;
        }
        let dessert = |p: &Procedure| choix.piste.is_empty() || p.pistes.is_empty() || p.pistes.contains(piste);
        match (if star { &self.star } else { &self.sid }.get(nom), point) {
            (Some(p), Some(point)) if p.bouts().contains(point) && dessert(p) => {
                choix.transition = p.bouts[0].contains(point);
                (choix.procedure, choix.point) = (nom.into(), point.into());
            }
            _ => refus.push(format!("{} {nom}", if star { "STAR" } else { "SID" })),
        }
        choix
    }

    /// Quand aucune procédure n'a été choisie, dit lesquelles mènent de la route au terrain.
    fn conseil(&self, star: bool, terrain: &str, point: &str) -> Option<String> {
        let (genre, lien, liste) = if star { ("STAR", "depuis", &self.star) } else { ("SID", "vers", &self.sid) };
        if liste.is_empty() {
            return None;
        }
        let dire = |noms: BTreeSet<&String>| {
            let suite = if noms.len() > 12 { "…" } else { "" };
            noms.into_iter().take(12).cloned().collect::<Vec<_>>().join(", ") + suite
        };
        let noms: BTreeSet<_> = liste.iter().filter(|(_, p)| p.bouts().contains(point)).map(|(nom, _)| nom).collect();
        Some(if noms.is_empty() {
            format!("Aucune {genre} de {terrain} {lien} {point}, mais {lien} : {}.", dire(liste.values().flat_map(Procedure::bouts).collect()))
        } else {
            format!("{genre} {lien} {point} : {}.", dire(noms))
        })
    }
}

/// Vérifie les choix du plan au départ et à l'arrivée. Les phrases vont dans le compte rendu au groupe.
pub fn verifier(plan: &Plan, depart: &Terrain, arrivee: &Terrain, ou: &str) -> (Choix, Choix, Vec<String>) {
    let route = plan.points.get(1..plan.points.len().saturating_sub(1)).unwrap_or(&[]);
    let nom = |p: Option<&crate::fms::Point>| p.map(|p| p.nom.clone());
    let (premier, dernier) = (nom(route.first()), nom(route.last()));
    let mut refus = vec![];
    let sid = depart.choisir(false, &plan.piste_depart, &plan.sid, premier.as_deref(), &mut refus);
    let star = arrivee.choisir(true, &plan.piste_arrivee, &plan.star, dernier.as_deref(), &mut refus);
    let mut bilan = vec![];
    if !refus.is_empty() {
        bilan.push(format!("Refusés, à choisir {ou} : {}.", refus.join(", ")));
    }
    for (star, t, choix, point, terrain) in
        [(false, depart, &sid, premier, plan.points.first()), (true, arrivee, &star, dernier, plan.points.last())]
    {
        if !choix.procedure.is_empty() {
            bilan.push(format!("{} {}.", if star { "STAR" } else { "SID" }, choix.procedure));
        } else if let (Some(point), Some(terrain)) = (point, terrain) {
            bilan.extend(t.conseil(star, &terrain.nom, &point));
        }
    }
    (sid, star, bilan)
}
