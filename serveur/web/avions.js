'use strict';
// Avions du dossier de vol. Masses d'après les fiches publiques des constructeurs, consommation de croisière estimée.
// Jets : vide, sans carburant max, décollage max, atterrissage max, carburant max (kg), sièges, surface (m²), envergure (m),
// croisière de référence [masse kg, FL, Mach, kg/h], poussée spécifique (kg/h par newton), plafond (FL), piste utile (m).
const FLOTTE = (() => {
  const jet = (nom, vide, mzfw, mtow, mlw, plein, sieges, surface, envergure, reference, tsfc, plafond, piste, mmo) =>
    ({ nom, jet: true, vide, mzfw, mtow, mlw, plein, sieges, surface, envergure, reference, tsfc, plafond, piste, mmo });
  // Hélice : vitesse propre (kt), consommation (kg/h), niveau habituel, densité du carburant (kg/L, essence affichée en litres).
  const helice = (nom, vide, mtow, plein, sieges, tas, conso, niveau, plafond, piste, densite) =>
    ({ nom, jet: false, vide, mzfw: mtow, mtow, mlw: mtow, plein, sieges, tas, conso, niveau, plafond, piste, densite });
  return {
    A319: jet('Airbus A319', 40800, 58500, 75500, 62500, 18700, 144, 122.6, 35.8, [60000, 350, .78, 2250], .0600, 398, 1800, .82),
    A320: jet('Airbus A320', 42600, 64300, 79000, 67400, 18700, 180, 122.6, 35.8, [66000, 350, .78, 2450], .0600, 398, 1900, .82),
    A321: jet('Airbus A321', 48500, 73800, 93500, 77800, 23700, 200, 122.6, 35.8, [78000, 330, .78, 2900], .0600, 398, 2100, .82),
    A20N: jet('Airbus A320neo', 44300, 64300, 79000, 67400, 18600, 180, 122.6, 35.8, [66000, 350, .78, 2080], .0520, 398, 1900, .82),
    A21N: jet('Airbus A321neo', 50100, 75600, 97000, 79200, 18400, 200, 122.6, 35.8, [80000, 330, .78, 2500], .0520, 398, 2100, .82),
    A332: jet('Airbus A330-200', 120600, 170000, 242000, 182000, 109000, 250, 361.6, 60.3, [190000, 380, .82, 5300], .0560, 411, 2300, .86),
    A333: jet('Airbus A330-300', 124500, 175000, 242000, 187000, 76500, 300, 361.6, 60.3, [200000, 370, .82, 5600], .0560, 411, 2400, .86),
    A339: jet('Airbus A330-900neo', 132000, 181000, 251000, 191000, 109000, 300, 361.6, 64, [200000, 370, .82, 4900], .0510, 415, 2400, .86),
    A359: jet('Airbus A350-900', 142000, 195700, 280000, 207000, 110500, 315, 443, 64.8, [230000, 370, .85, 5500], .0510, 431, 2400, .89),
    B738: jet('Boeing 737-800', 41400, 62700, 79000, 66300, 20800, 178, 124.6, 35.8, [65000, 350, .785, 2400], .0600, 410, 2000, .82),
    B38M: jet('Boeing 737 MAX 8', 45000, 65900, 82100, 69300, 20700, 178, 127, 35.9, [68000, 350, .785, 2100], .0530, 410, 2000, .82),
    B748: jet('Boeing 747-8', 220100, 295300, 447700, 312100, 190900, 410, 554, 68.4, [360000, 340, .855, 10000], .0540, 431, 2900, .9),
    B77W: jet('Boeing 777-300ER', 167800, 237600, 351500, 251200, 145500, 360, 436.8, 64.8, [290000, 330, .84, 8000], .0540, 431, 2800, .89),
    B789: jet('Boeing 787-9', 128800, 181400, 254000, 192700, 101400, 290, 360, 60.1, [210000, 370, .85, 4900], .0510, 431, 2500, .9),
    B78X: jet('Boeing 787-10', 135500, 192800, 254000, 201800, 101400, 330, 360, 60.1, [215000, 370, .85, 5100], .0510, 411, 2600, .9),
    MD82: jet('McDonnell Douglas MD-82', 35400, 55300, 67800, 58900, 17700, 150, 112.3, 32.9, [58000, 330, .76, 2900], .0680, 370, 2200, .84),
    E190: jet('Embraer 190', 28000, 40900, 51800, 44000, 12900, 98, 92.5, 28.7, [45000, 350, .78, 1850], .0640, 410, 1700, .82),
    CRJ9: jet('Bombardier CRJ900', 21800, 32000, 38300, 34000, 8800, 88, 71, 24.9, [34000, 350, .78, 1500], .0650, 410, 1800, .83),
    C750: jet('Cessna Citation X', 10000, 11060, 16300, 14400, 5800, 8, 49, 19.4, [14500, 430, .85, 880], .0640, 490, 1600, .92),
    SF50: helice('Cirrus Vision Jet', 1650, 2720, 900, 5, 300, 195, 280, 310, 900, .8),
    BE9L: helice('Beechcraft King Air C90', 3150, 4580, 1160, 7, 235, 220, 220, 300, 900, .8),
    BE58: helice('Beechcraft Baron 58', 1800, 2490, 452, 5, 185, 80, 90, 200, 800, .72),
    SR22: helice('Cirrus SR22', 1020, 1540, 250, 4, 170, 46, 90, 175, 700, .72),
    RV10: helice("Van's RV-10", 730, 1225, 163, 4, 165, 32, 80, 180, 600, .72),
    C172: helice('Cessna 172', 770, 1157, 145, 4, 110, 23, 55, 140, 600, .72),
    DR40: helice('Robin DR400', 600, 1000, 115, 4, 115, 23, 45, 140, 500, .72),
    P28A: helice('Piper PA-28', 730, 1110, 130, 4, 110, 25, 55, 140, 600, .72),
  };
})();
