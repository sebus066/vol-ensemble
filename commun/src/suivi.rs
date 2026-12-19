//! Transforme les positions reçues (20 par seconde) en mouvement fluide.
//!
//! On prolonge la dernière position avec sa vitesse, pour éviter le retard
//! gênant en patrouille, puis on absorbe en douceur l'écart à chaque réception.
use crate::protocole::Etat;

const METRES_PAR_DEGRE: f64 = 111_320.0;
const LISSAGE_S: f64 = 0.25;
const PROLONGATION_MAX_S: f64 = 1.5;
/// Au-delà, c'est une téléportation : on n'essaie pas de lisser.
const SAUT_M: f64 = 300.0;

pub fn ecart_angle(a: f64, b: f64) -> f64 {
    (a - b + 180.0).rem_euclid(360.0) - 180.0
}

/// Décalage (nord, est) en mètres de `a` vers `b`.
pub fn decalage_m(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (
        (b.0 - a.0) * METRES_PAR_DEGRE,
        ecart_angle(b.1, a.1) * METRES_PAR_DEGRE * a.0.to_radians().cos(),
    )
}

pub fn deplacer(p: (f64, f64), nord: f64, est: f64) -> (f64, f64) {
    let cos = p.0.to_radians().cos().max(1e-6);
    let lat = (p.0 + nord / METRES_PAR_DEGRE).clamp(-90.0, 90.0);
    (lat, ecart_angle(p.1 + est / (METRES_PAR_DEGRE * cos), 0.0))
}

pub struct Suivi {
    dernier: Etat,
    t_ms: u32,
    /// Plus petit écart observé entre l'horloge locale et celle de l'émetteur.
    horloge: f64,
    recu: f64,
    /// Vitesses de tangage, roulis et cap, en degrés par seconde.
    rotation: [f64; 3],
    /// Écart nord, est, haut, tangage, roulis, cap à résorber.
    erreur: [f64; 6],
    erreur_a: f64,
}

impl Suivi {
    /// `t` est l'horloge locale en secondes.
    pub fn nouveau(etat: Etat, t_ms: u32, t: f64) -> Self {
        Suivi {
            dernier: etat,
            t_ms,
            horloge: t - t_ms as f64 / 1000.0,
            recu: t,
            rotation: [0.0; 3],
            erreur: [0.0; 6],
            erreur_a: t,
        }
    }

    pub fn recu_a(&self) -> f64 {
        self.recu
    }

    pub fn recevoir(&mut self, etat: Etat, t_ms: u32, t: f64) {
        let dt = t_ms.wrapping_sub(self.t_ms) as i32 as f64 / 1000.0;
        if dt <= 0.0 {
            return;
        }
        let affiche = self.position(t);
        let d = &self.dernier;
        let pas = |a: f32, b: f32| {
            let v = ecart_angle(a as f64, b as f64) / dt;
            if dt < 0.5 && v.abs() < 400.0 { v } else { 0.0 }
        };
        self.rotation = [
            pas(etat.tangage, d.tangage),
            pas(etat.roulis, d.roulis),
            pas(etat.cap, d.cap),
        ];
        // La légère remontée suit la dérive des horloges et les changements de réseau.
        let ecart = t - t_ms as f64 / 1000.0;
        self.horloge = ecart.min(self.horloge + 0.002 * dt);
        if ecart - self.horloge > 2.0 {
            self.horloge = ecart;
        }
        self.dernier = etat;
        self.t_ms = t_ms;
        self.recu = t;
        self.erreur = [0.0; 6];
        self.erreur_a = t;
        let prevu = self.position(t);
        let (n, e) = decalage_m((prevu.lat, prevu.lon), (affiche.lat, affiche.lon));
        let h = affiche.alt - prevu.alt;
        if (n * n + e * e + h * h).sqrt() < SAUT_M {
            self.erreur = [
                n,
                e,
                h,
                ecart_angle(affiche.tangage as f64, prevu.tangage as f64),
                ecart_angle(affiche.roulis as f64, prevu.roulis as f64),
                ecart_angle(affiche.cap as f64, prevu.cap as f64),
            ];
        }
    }

    pub fn position(&self, t: f64) -> Etat {
        let dt = (t - self.horloge - self.t_ms as f64 / 1000.0).clamp(0.0, PROLONGATION_MAX_S);
        let reste = (-(t - self.erreur_a).max(0.0) / LISSAGE_S).exp();
        let err = self.erreur.map(|e| e * reste);
        let mut e = self.dernier.clone();
        (e.lat, e.lon) = deplacer(
            (e.lat, e.lon),
            e.v_nord as f64 * dt + err[0],
            e.v_est as f64 * dt + err[1],
        );
        e.alt += e.v_haut as f64 * dt + err[2];
        // Les rotations changent vite : on les prolonge moins longtemps.
        let dr = dt.min(0.3);
        e.tangage += (self.rotation[0] * dr + err[3]) as f32;
        e.roulis += (self.rotation[1] * dr + err[4]) as f32;
        e.cap = (e.cap as f64 + self.rotation[2] * dr + err[5]).rem_euclid(360.0) as f32;
        e
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Virage à 60 m/s reçu à 20 Hz avec gigue, retard et pertes.
    #[test]
    fn mouvement_fluide_et_precis() {
        let vrai = |t: f64| {
            let w = 0.05; // rad/s
            let (n, e) = (1200.0 * (w * t).sin(), 1200.0 * (1.0 - (w * t).cos()));
            let (lat, lon) = deplacer((42.7, 2.9), n, e);
            Etat {
                lat,
                lon,
                alt: 1000.0,
                cap: (w * t).to_degrees().rem_euclid(360.0) as f32,
                v_nord: (60.0 * (w * t).cos()) as f32,
                v_est: (60.0 * (w * t).sin()) as f32,
                ..Default::default()
            }
        };
        let mut paquets: Vec<(f64, f64)> = (0..1200)
            .filter(|i| i % 13 != 5)
            .map(|i| {
                let t = i as f64 * 0.05;
                (t + 0.03 + 0.02 * ((i * 7919 % 100) as f64 / 100.0), t)
            })
            .collect();
        paquets.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut it = paquets.into_iter().peekable();
        let (r0, t0) = it.next().unwrap();
        let mut s = Suivi::nouveau(vrai(t0), 5000, r0);
        let mut avant = s.position(r0);
        for image in 1..3300 {
            let t = r0 + image as f64 / 60.0;
            while it.peek().is_some_and(|p| p.0 <= t) {
                let (r, e) = it.next().unwrap();
                s.recevoir(vrai(e), 5000 + (e * 1000.0).round() as u32, r);
            }
            let p = s.position(t);
            let (n, e) = decalage_m((avant.lat, avant.lon), (p.lat, p.lon));
            assert!((n.hypot(e) - 1.0).abs() < 0.25, "saccade à {t} : {}", n.hypot(e));
            let v = vrai(t);
            let (n, e) = decalage_m((v.lat, v.lon), (p.lat, p.lon));
            assert!(n.hypot(e) < 4.0, "erreur à {t} : {}", n.hypot(e));
            assert!(ecart_angle(p.cap as f64, v.cap as f64).abs() < 1.0);
            avant = p;
        }
    }

    #[test]
    fn teleportation_immediate_et_antimeridien() {
        let a = Etat { lat: 10.0, lon: 179.9999, ..Default::default() };
        let mut s = Suivi::nouveau(a, 0, 0.0);
        s.recevoir(Etat { lat: 50.0, lon: 3.0, ..Default::default() }, 50, 0.05);
        assert!((s.position(0.05).lat - 50.0).abs() < 1e-6);
        let (_, lon) = deplacer((0.0, 179.9999), 0.0, 100.0);
        assert!(lon < -179.0);
    }
}
