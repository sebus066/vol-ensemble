'use strict';
// Calcul d'un vol : montée, croisière par tranches, descente, vents, puis carburant réglementaire. Estimations pour la simulation.
const Vol = (() => {
  const PAX_KG = 104, R = 287.05, G = 9.80665, KT = 1.943844, M_NM = 1852;
  // Une route réelle est plus longue que la ligne tracée : départ, arrivée et approche.
  const EN_PLUS_DEPART = 8, EN_PLUS_ARRIVEE = 12, TRANCHE = 40;
  const NIVEAUX = [[925, 25], [850, 50], [700, 100], [500, 183], [300, 301], [250, 340], [200, 386]];

  const isa = fl => fl < 361 ? 288.15 - .0019812 * fl * 100 : 216.65;
  const pression = fl => fl < 361 ? 101325 * (isa(fl) / 288.15) ** 5.25588 : 22632 * Math.exp(-(fl - 361) * 30.48 * G / (R * 216.65));

  // ---- Avion ----
  /// Traînée minimale déduite de la consommation de référence, une fois par avion.
  function polaire(a) {
    if (a.polaire) return a.polaire;
    const [m, fl, mach, ff] = a.reference, q = .7 * pression(fl) * mach ** 2, cl = m * G / (q * a.surface);
    const k = 1 / (Math.PI * .8 * a.envergure ** 2 / a.surface);
    return a.polaire = { k, cx0: ff / a.tsfc / (q * a.surface) - k * cl * cl - onde(a, mach, cl) };
  }
  /// La traînée monte vite près de la vitesse maximale.
  const onde = (a, mach, cl) => 18 * Math.max(0, mach - (a.mmo - .075) + .08 * Math.max(0, cl - .5)) ** 3;
  function debit(a, masse, fl, mach, dt = 0) {
    const { k, cx0 } = polaire(a), q = .7 * pression(fl) * mach ** 2, cl = masse * G / (q * a.surface);
    const temperature = Math.sqrt((isa(fl) + dt) / isa(fl));
    return q * a.surface * (cx0 + k * cl * cl + onde(a, mach, cl)) * a.tsfc * temperature * (1 + .35 * (mach - a.reference[2]));
  }
  const tas = (mach, fl, dt) => mach * Math.sqrt(1.4 * R * (isa(fl) + dt)) * KT;
  /// Mach d'une vitesse indiquée (kt) : en bas, c'est elle qui limite l'avion.
  const machIndique = (kt, fl) => Math.sqrt(5 * ((101325 / pression(fl) * ((1 + .2 * (kt / 661.47) ** 2) ** 3.5 - 1) + 1) ** (2 / 7) - 1));
  /// Mach qui coûte le moins au mille, en comptant le temps selon le cost index (kg par minute).
  function economique(a, masse, fl, ci, dt, vent) {
    let mieux = null;
    const haut = Math.min(a.mmo - .015, machIndique(fl <= 100 ? 250 : 310, fl));
    for (let mach = Math.min(a.reference[2], haut) - .08; mach <= haut; mach += .0025) {
      const v = tas(mach, fl, dt) + vent, ff = debit(a, masse, fl, mach, dt), cout = (ff + ci * 60) / v;
      if (!mieux || cout < mieux.cout) mieux = { mach, ff, cout, sol: v };
    }
    return mieux;
  }
  /// Niveau le plus haut où l'aile garde sa marge.
  function plafond(a, masse) {
    if (!a.jet) return a.plafond;
    for (let fl = Math.floor(a.plafond / 10) * 10; fl > 100; fl -= 10) {
      if (masse * G / (.7 * pression(fl) * a.reference[2] ** 2 * a.surface) <= .62) return fl;
    }
    return 100;
  }
  const gourmandise = a => Math.sqrt(a.reference[3] / a.reference[0] / .0371);
  const montee = (a, masse, fl) => a.jet
    ? { nm: 112 * (fl / 350) ** 1.35, h: .36 * (fl / 350) ** 1.2, kg: .0245 * masse * gourmandise(a) * (fl / 350) ** 1.05 }
    : { nm: a.tas * .7 * (fl / a.plafond) * .6, h: (fl / a.plafond) * .6, kg: a.conso * 1.35 * (fl / a.plafond) * .6 };
  const descente = (a, masse, fl) => a.jet
    ? { nm: 5 + fl * .31, h: .05 + fl / 350 * .31, kg: .0035 * masse * gourmandise(a) * (fl / 350) }
    : { nm: a.tas * .95 * fl / 300, h: fl / 300, kg: a.conso * .6 * fl / 300 };
  const approche = (a, masse) => a.jet ? { h: .07, kg: .0021 * masse * gourmandise(a) } : { h: .08, kg: a.conso * .08 };
  /// Attente à 1500 ft, à la vitesse la plus économe.
  function attente(a, masse) {
    if (!a.jet) return a.conso * .85;
    const { k, cx0 } = polaire(a);
    return masse * G * 2 * Math.sqrt(cx0 * k) * a.tsfc * 1.03;
  }

  // ---- Vents ----
  /// Vent et écart de température à un endroit et un niveau, d'après les prévisions les plus proches.
  function meteo(vents, p, fl, quand) {
    if (!vents?.length) return { vent: 0, de: 0, dt: 0 };
    let v = vents[0], d = Infinity;
    for (const s of vents) { const e = Route.milles(s, p); if (e < d) { d = e; v = s; } }
    const t = v.hourly, i = Math.max(0, Math.min(t.time.length - 1, Math.round((quand - t.time[0]) / 3600)));
    let h = NIVEAUX.findIndex(n => n[1] >= fl);
    if (h < 0) h = NIVEAUX.length - 1;
    const b = Math.max(0, h - 1), part = h === b ? 0 : Math.max(0, Math.min(1, (fl - NIVEAUX[b][1]) / (NIVEAUX[h][1] - NIVEAUX[b][1])));
    let x = 0, y = 0, dt = 0;
    for (const [n, w] of [[b, 1 - part], [h, part]]) {
      const [hpa, niveau] = NIVEAUX[n], f = t[`wind_speed_${hpa}hPa`]?.[i], de = t[`wind_direction_${hpa}hPa`]?.[i], c = t[`temperature_${hpa}hPa`]?.[i];
      if (f == null || de == null) continue;
      x += w * f * Math.sin(de * Math.PI / 180); y += w * f * Math.cos(de * Math.PI / 180);
      if (c != null) dt += w * (c + 273.15 - isa(niveau));
    }
    return { vent: Math.hypot(x, y), de: (Math.atan2(x, y) * 180 / Math.PI + 360) % 360, dt };
  }
  const arriere = (w, cap) => -w.vent * Math.cos((w.de - cap) * Math.PI / 180);
  function cap(a, b) {
    const d = (b.lng - a.lng) * Math.PI / 180, la = a.lat * Math.PI / 180, lb = b.lat * Math.PI / 180;
    return (Math.atan2(Math.sin(d) * Math.cos(lb), Math.cos(la) * Math.sin(lb) - Math.sin(la) * Math.cos(lb) * Math.cos(d)) * 180 / Math.PI + 360) % 360;
  }
  const entre = (a, b, k) => ({ lat: a.lat + (b.lat - a.lat) * k, lng: a.lng + (b.lng - a.lng) * k });

  // ---- Vol ----
  /// Vole la route au niveau demandé, avec la masse au décollage donnée. Renvoie le temps, le carburant et le passage à chaque point.
  function voler(a, points, fl, masse0, { ci = 30, vents = null, depart = Date.now() / 1000, paliers = true, pair = null } = {}) {
    const branches = points.slice(1).map((p, i) => Route.milles(points[i], p));
    const trace = branches.reduce((s, d) => s + d, 0), total = trace + (a.jet ? EN_PLUS_DEPART + EN_PLUS_ARRIVEE : 3);
    const avant = a.jet ? EN_PLUS_DEPART : 1, m = montee(a, masse0, fl), fin = descente(a, masse0 * .95, fl);
    let masse = masse0, temps = 0, fait = 0, niveau = fl, ventMoyen = 0, dtMoyen = 0, poids = 0, machs = 0, hCroisiere = 0, debitMoyen = 0;
    const marches = [], journal = [];
    const ou = nm => {
      let reste = Math.max(0, nm - avant);
      for (let i = 0; i < branches.length; i++) {
        if (reste <= branches[i] || i === branches.length - 1) return { p: entre(points[i], points[i + 1], branches[i] ? Math.min(1, reste / branches[i]) : 0), cap: cap(points[i], points[i + 1]) };
        reste -= branches[i];
      }
    };
    const avancer = (nm, h, kg) => { fait += nm; temps += h; masse -= kg; };
    // Les passages sont lus sur la courbe du vol.
    const courbe = [[0, 0, masse0, 0]];
    const noter = () => courbe.push([fait, temps, masse, niveau]);
    const phase = (f, deb, altitude) => {
      const n = 4;
      for (let i = 0; i < n; i++) {
        const l = ou(fait + f.nm / n / 2), w = meteo(vents, l.p, altitude(i / n + .125), depart + temps * 3600), v = f.nm / f.h;
        const h = f.nm / n / Math.max(v * .5, v + arriere(w, l.cap));
        avancer(f.nm / n, h, f.kg / n * h / (f.h / n));
        noter();
      }
    };
    phase(m, 0, k => fl * k);
    for (let g = 0; fait < total - fin.nm - .01 && g < 2000; g++) {
      const reste = total - fin.nm - fait, l = ou(fait + Math.min(TRANCHE, reste) / 2), haut = niveau + 20;
      if (paliers && a.jet && reste > 400 && haut <= plafond(a, masse)) {
        const ciNiveau = Math.min(40, ci), cout = n => { const w = meteo(vents, l.p, n, depart + temps * 3600); return economique(a, masse, n, ciNiveau, w.dt, arriere(w, l.cap)).cout; };
        if (cout(haut) < cout(niveau) * .995) { avancer(0, 0, masse * .0008); niveau = haut; marches.push({ nm: fait, fl: haut }); }
      }
      const w = meteo(vents, l.p, niveau, depart + temps * 3600), av = arriere(w, l.cap), pas = Math.min(TRANCHE, reste);
      const e = a.jet ? economique(a, masse, niveau, ci, w.dt, av) : { ff: a.conso, sol: Math.max(a.tas * .3, a.tas + av), mach: 0 };
      const h = pas / e.sol;
      ventMoyen += av * pas; dtMoyen += w.dt * pas; machs += e.mach * pas; poids += pas; hCroisiere += h; debitMoyen += e.ff * h;
      avancer(pas, h, e.ff * h);
      noter();
    }
    phase(fin, 0, k => niveau * (1 - k));
    const ap = approche(a, masse);
    temps += ap.h; masse -= ap.kg;
    let parcouru = 0;
    points.forEach((p, i) => {
      if (i) parcouru += branches[i - 1];
      const x = i === 0 ? 0 : i === points.length - 1 ? fait : parcouru + avant;
      let j = courbe.findIndex(c => c[0] >= x - 1e-6);
      if (j < 1) j = Math.min(1, courbe.length - 1);
      const [c, d] = [courbe[j - 1], courbe[j]], k = d[0] > c[0] ? Math.min(1, (x - c[0]) / (d[0] - c[0])) : 1;
      const dernier = i === points.length - 1;
      const l = i < points.length - 1 ? cap(p, points[i + 1]) : null, sur = x < m.nm ? fl * x / m.nm : x > total - fin.nm ? niveau * Math.max(0, total - x) / fin.nm : marches.filter(s => s.nm <= x).at(-1)?.fl ?? fl;
      const w = meteo(vents, p, sur, depart + temps * 3600);
      journal.push({ nom: p.nom, nm: i ? branches[i - 1] : 0, cap: l, fl: i === 0 || dernier ? null : Math.round(sur / 10) * 10, h: dernier ? temps : c[1] + (d[1] - c[1]) * k, brule: masse0 - (dernier ? masse : c[2] + (d[2] - c[2]) * k), vent: w, phase: x < m.nm ? 'montée' : x > total - fin.nm ? 'descente' : '' });
    });
    return { carburant: masse0 - masse, h: temps, nm: trace, fl, niveauFin: niveau, marches, journal, montee: m, descente: fin,
      ventMoyen: poids ? ventMoyen / poids : 0, dtMoyen: poids ? dtMoyen / poids : 0, mach: poids ? machs / poids : 0, debit: hCroisiere ? debitMoyen / hCroisiere : 0 };
  }

  /// Niveaux possibles : impairs (1) ou pairs (2), au-dessus du 410 de quatre en quatre.
  function niveaux(a, parite) {
    if (!a.jet && a.niveau < 100) return [];
    const l = [];
    for (let n = parite === 2 ? 80 : 70; n <= Math.min(410, a.plafond); n += 20) l.push(n);
    for (let n = parite === 2 ? 430 : 450; n <= a.plafond; n += 40) l.push(n);
    return l;
  }
  /// Niveau qui coûte le moins pour cette route, sans passer sa vie en montée.
  function meilleurNiveau(a, points, masse, parite, options) {
    const nm = points.slice(1).reduce((s, p, i) => s + Route.milles(points[i], p), 0) + 20;
    if (!a.jet) {
      if (a.niveau < 100) return a.niveau + (parite === 2 ? 10 : 0);
      const l = niveaux(a, parite).filter(n => n <= a.niveau + 10 && montee(a, masse, n).nm + descente(a, masse, n).nm < nm * .6);
      return l.at(-1) ?? 70;
    }
    const haut = plafond(a, masse);
    const essais = [];
    for (const fl of niveaux(a, parite)) {
      if (fl > haut || montee(a, masse, fl).nm + descente(a, masse, fl).nm > nm * .65) continue;
      const v = voler(a, points, fl, masse, { ...options, paliers: false }), cout = v.carburant + Math.min(40, options.ci ?? 30) * 60 * v.h;
      essais.push({ fl, cout });
    }
    // À coût presque égal, on vole au plus haut, comme en vrai.
    const seuil = Math.min(...essais.map(e => e.cout)) * 1.015;
    return essais.findLast(e => e.cout <= seuil)?.fl ?? (parite === 2 ? 80 : 70);
  }

  /// Dossier complet. Toutes les masses sont en kg. `degagement` est un aérodrome ou rien.
  function preparer(a, o) {
    const zfw = a.vide + o.passagers * (a.jet ? PAX_KG : 85) + o.fret, avis = [];
    const options = { ci: o.ci, vents: o.vents, depart: o.depart };
    const roulage = a.jet ? Math.round(200 * (a.mtow / 79000) ** .75) : Math.round(a.conso * .1);
    let r = { trajet: zfw * .05, niveau: 0 };
    // La masse dépend du carburant, qui dépend de la masse : quelques tours suffisent.
    for (let tour = 0; tour < 8; tour++) {
      const reserve = attente(a, zfw + (r.reserve ?? 0)) / 2;
      let deg = null;
      if (o.degagement) {
        const points = [o.points.at(-1), { ...o.degagement, nom: o.degagement.code }], est = cap(points[0], points[1]) < 180 ? 1 : 2, m = zfw + reserve;
        // Une route de dégagement n'est jamais droite : 10 % de plus.
        const fl = Math.min(a.jet ? 310 : 999, meilleurNiveau(a, points, m, est, { ...options, vents: null }));
        const v = voler(a, points, fl, m + (r.degagement ?? 0), { ...options, vents: null, ci: 0, paliers: false });
        deg = { code: o.degagement.code, nom: o.degagement.nom, fl, nm: v.nm * 1.1, h: v.h * 1.08, kg: v.carburant * 1.07 };
      }
      const arrivee = zfw + reserve + (deg?.kg ?? 0), alea = Math.max(r.trajet * (a.jet ? .05 : .1), attente(a, arrivee) / 12);
      const decollage = arrivee + alea + o.supplement + r.trajet;
      const fl = o.niveau || (tour < 5 || !r.niveau ? meilleurNiveau(a, o.points, decollage, o.parite, options) : r.niveau);
      const vol = voler(a, o.points, fl, decollage, options);
      const suivant = { vol, trajet: vol.carburant, niveau: fl, reserve, deg, degagement: deg?.kg ?? 0, alea, decollage };
      const stable = tour > 2 && Math.abs(suivant.trajet - r.trajet) < Math.max(1, zfw * 1e-5);
      r = suivant;
      if (stable) break;
    }
    const arrondi = a.mtow > 10000 ? 100 : a.mtow > 3000 ? 10 : 1;
    const exact = roulage + r.trajet + r.alea + r.degagement + r.reserve + o.supplement, bloc = Math.ceil(exact / arrondi) * arrondi;
    const tow = zfw + bloc - roulage, ldw = tow - r.trajet;
    const kg = v => `${Math.ceil(v).toLocaleString('fr-FR')} kg`;
    if (zfw > a.mzfw) avis.push(a.jet ? `Trop de charge : ${kg(zfw - a.mzfw)} au-dessus de la masse maximale sans carburant.` : 'Avion trop chargé.');
    if (bloc > a.plein) avis.push(`Trop loin : il manque ${kg(bloc - a.plein)} de place dans les réservoirs.`);
    if (tow > a.mtow) avis.push(`Trop lourd au décollage de ${kg(tow - a.mtow)}. Retirez de la charge.`);
    if (ldw > a.mlw) avis.push(`Trop lourd à l'atterrissage de ${kg(ldw - a.mlw)}. Retirez de la charge ou du carburant en plus.`);
    const haut = plafond(a, r.decollage);
    if (r.niveau > haut) avis.push(`Le FL ${r.niveau} est trop haut à cette masse : ${haut} au maximum au départ.`);
    if (a.jet && montee(a, r.decollage, r.niveau).nm + descente(a, r.decollage, r.niveau).nm > r.vol.nm + 20) avis.push(`La route est trop courte pour monter au FL ${r.niveau}.`);
    return { ...r, zfw, tow, ldw, bloc, roulage, supplement: o.supplement, arrondi: bloc - exact, avis, plafond: haut, autonomie: r.vol.h + (bloc - roulage - r.trajet) / attente(a, ldw) };
  }
  return { preparer, voler, meilleurNiveau, plafond, attente, economique, cap, meteo, NIVEAUX };
})();
