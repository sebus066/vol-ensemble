//! Format binaire des messages (petit-boutiste), avant chiffrement.

pub const VERSION: u8 = 1;

pub mod feux {
    pub const BEACON: u8 = 1;
    pub const NAV: u8 = 2;
    pub const STROBE: u8 = 4;
    pub const ATTERRISSAGE: u8 = 8;
    pub const ROULAGE: u8 = 16;
}

/// État d'un avion. Unités : degrés, mètres, mètres par seconde, ratios 0 à 1.
/// Tangage positif nez en haut, roulis positif à droite, cap vrai.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Etat {
    pub indicatif: String,
    /// Type OACI, par exemple A320 ou C172.
    pub type_avion: String,
    pub lat: f64,
    pub lon: f64,
    /// Altitude au-dessus du niveau de la mer.
    pub alt: f64,
    /// Hauteur de ce point au-dessus des roues, avion posé.
    pub hauteur: f32,
    pub tangage: f32,
    pub roulis: f32,
    pub cap: f32,
    pub v_nord: f32,
    pub v_est: f32,
    pub v_haut: f32,
    pub train: f32,
    pub volets: f32,
    pub aerofreins: f32,
    pub gaz: f32,
    pub feux: u8,
    pub au_sol: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// `t_ms` est l'horloge de l'émetteur.
    Etat { session: u64, seq: u32, t_ms: u32, etat: Etat },
    Depart { session: u64, seq: u32 },
    /// Réponse du serveur à chaque état reçu.
    Accuse { session: u64, t_ms: u32, pilotes: u8 },
    /// Un simulateur qui sait charger un plan de vol. `connu` est le dernier reçu, `bilan` ce qu'il en a fait.
    /// Les versions d'avant la 0.5.0 ignorent ce message et le suivant.
    DemandePlan { session: u64, connu: u64, bilan: String },
    /// Plan envoyé par le groupe : « lat lon nom » sur chaque ligne.
    Plan { session: u64, numero: u64, points: String },
    /// Le serveur demande les pistes, SID et STAR d'un aérodrome, connues du simulateur seul (depuis la 0.6.0).
    DemandeProcedures { session: u64, terrain: String },
    /// Réponse en plusieurs parties, car elle dépasse souvent un paquet.
    Procedures { session: u64, terrain: String, partie: u8, total: u8, texte: String },
}

/// Taille d'un plan ou d'un bilan, pour que le message tienne dans un seul paquet.
pub const LONG_MAX: usize = 1150;

const TEXTE: usize = 8;

fn texte(s: &str) -> [u8; TEXTE] {
    let mut sortie = [0; TEXTE];
    for (o, c) in sortie.iter_mut().zip(s.bytes().filter(u8::is_ascii_graphic)) {
        *o = c.to_ascii_uppercase();
    }
    sortie
}

struct Lecteur<'a>(&'a [u8]);

impl Lecteur<'_> {
    fn prendre<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (debut, reste) = self.0.split_first_chunk::<N>()?;
        self.0 = reste;
        Some(*debut)
    }
    fn u8(&mut self) -> Option<u8> {
        self.prendre::<1>().map(|o| o[0])
    }
    fn u32(&mut self) -> Option<u32> {
        self.prendre().map(u32::from_le_bytes)
    }
    fn u64(&mut self) -> Option<u64> {
        self.prendre().map(u64::from_le_bytes)
    }
    fn f32(&mut self) -> Option<f32> {
        self.prendre().map(f32::from_le_bytes).filter(|v| v.is_finite())
    }
    fn f64(&mut self) -> Option<f64> {
        self.prendre().map(f64::from_le_bytes).filter(|v| v.is_finite())
    }
    fn texte(&mut self) -> Option<String> {
        let octets = self.prendre::<TEXTE>()?;
        Some(octets.iter().filter(|c| c.is_ascii_graphic()).map(|&c| c as char).collect())
    }
    /// Tout ce qui reste.
    fn long(&mut self) -> Option<String> {
        let octets = std::mem::take(&mut self.0);
        (octets.len() <= LONG_MAX).then(|| String::from_utf8(octets.to_vec()).ok())?
    }
}

impl Message {
    pub fn coder(&self) -> Vec<u8> {
        let mut s = vec![VERSION];
        match self {
            Message::Etat { session, seq, t_ms, etat: e } => {
                s.push(1);
                s.extend(session.to_le_bytes());
                s.extend(seq.to_le_bytes());
                s.extend(t_ms.to_le_bytes());
                s.extend(texte(&e.indicatif));
                s.extend(texte(&e.type_avion));
                for v in [e.lat, e.lon, e.alt] {
                    s.extend(v.to_le_bytes());
                }
                for v in [
                    e.hauteur, e.tangage, e.roulis, e.cap, e.v_nord, e.v_est, e.v_haut, e.train, e.volets,
                    e.aerofreins, e.gaz,
                ] {
                    s.extend(v.to_le_bytes());
                }
                s.push(e.feux);
                s.push(e.au_sol as u8);
            }
            Message::Depart { session, seq } => {
                s.push(2);
                s.extend(session.to_le_bytes());
                s.extend(seq.to_le_bytes());
            }
            Message::Accuse { session, t_ms, pilotes } => {
                s.push(3);
                s.extend(session.to_le_bytes());
                s.extend(t_ms.to_le_bytes());
                s.push(*pilotes);
            }
            Message::DemandePlan { session, connu, bilan } => {
                s.push(4);
                s.extend(session.to_le_bytes());
                s.extend(connu.to_le_bytes());
                s.extend(bilan.as_bytes());
            }
            Message::Plan { session, numero, points } => {
                s.push(5);
                s.extend(session.to_le_bytes());
                s.extend(numero.to_le_bytes());
                s.extend(points.as_bytes());
            }
            Message::DemandeProcedures { session, terrain } => {
                s.push(6);
                s.extend(session.to_le_bytes());
                s.extend(texte(terrain));
            }
            Message::Procedures { session, terrain, partie, total, texte: t } => {
                s.push(7);
                s.extend(session.to_le_bytes());
                s.extend(texte(terrain));
                s.extend([*partie, *total]);
                s.extend(t.as_bytes());
            }
        }
        s
    }

    pub fn decoder(octets: &[u8]) -> Option<Message> {
        let mut l = Lecteur(octets);
        if l.u8()? != VERSION {
            return None;
        }
        let message = match l.u8()? {
            1 => Message::Etat {
                session: l.u64()?,
                seq: l.u32()?,
                t_ms: l.u32()?,
                etat: Etat {
                    indicatif: l.texte()?,
                    type_avion: l.texte()?,
                    lat: l.f64().filter(|v| v.abs() <= 90.0)?,
                    lon: l.f64().filter(|v| v.abs() <= 180.0)?,
                    alt: l.f64().filter(|v| v.abs() < 200_000.0)?,
                    hauteur: l.f32()?.clamp(0.0, 15.0),
                    tangage: l.f32()?,
                    roulis: l.f32()?,
                    cap: l.f32()?,
                    v_nord: l.f32()?,
                    v_est: l.f32()?,
                    v_haut: l.f32()?,
                    train: l.f32()?.clamp(0.0, 1.0),
                    volets: l.f32()?.clamp(0.0, 1.0),
                    aerofreins: l.f32()?.clamp(0.0, 1.0),
                    gaz: l.f32()?.clamp(-1.0, 1.0),
                    feux: l.u8()?,
                    au_sol: l.u8()? != 0,
                },
            },
            2 => Message::Depart { session: l.u64()?, seq: l.u32()? },
            3 => Message::Accuse { session: l.u64()?, t_ms: l.u32()?, pilotes: l.u8()? },
            4 => Message::DemandePlan { session: l.u64()?, connu: l.u64()?, bilan: l.long()? },
            5 => Message::Plan { session: l.u64()?, numero: l.u64()?, points: l.long()? },
            6 => Message::DemandeProcedures { session: l.u64()?, terrain: l.texte()? },
            7 => Message::Procedures {
                session: l.u64()?,
                terrain: l.texte()?,
                partie: l.u8()?,
                total: l.u8()?,
                texte: l.long()?,
            },
            _ => return None,
        };
        l.0.is_empty().then_some(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exemple() -> Message {
        Message::Etat {
            session: 7,
            seq: 3,
            t_ms: 1234,
            etat: Etat {
                indicatif: "FGSEB".into(),
                type_avion: "C172".into(),
                lat: 42.74,
                lon: 2.87,
                alt: 1500.5,
                cap: 271.0,
                train: 1.0,
                feux: feux::NAV | feux::BEACON,
                au_sol: true,
                ..Default::default()
            },
        }
    }

    #[test]
    fn aller_retour() {
        for m in [
            exemple(),
            Message::Depart { session: 1, seq: 2 },
            Message::Accuse { session: 1, t_ms: 2, pilotes: 2 },
            Message::DemandePlan { session: 1, connu: 2, bilan: "Enregistré".into() },
            Message::Plan { session: 1, numero: 3, points: "42.7 2.8 LFMP".into() },
            Message::DemandeProcedures { session: 1, terrain: "LFMP".into() },
            Message::Procedures { session: 1, terrain: "LFMP".into(), partie: 0, total: 2, texte: "P 15,33\n".into() },
        ] {
            assert_eq!(Message::decoder(&m.coder()), Some(m));
        }
    }

    #[test]
    fn refuse_les_messages_abimes() {
        let bon = exemple().coder();
        for n in 0..bon.len() {
            assert!(Message::decoder(&bon[..n]).is_none());
        }
        let long = Message::Plan { session: 1, numero: 1, points: "A".repeat(LONG_MAX + 1) };
        assert!(Message::decoder(&long.coder()).is_none());
        let mut nan = bon.clone();
        nan[34..42].copy_from_slice(&f64::NAN.to_le_bytes()); // latitude
        assert!(Message::decoder(&nan).is_none());
    }
}
