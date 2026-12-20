'use strict';
// Cartes VFR et IFR dessinées à partir des données du SIA et d'ENAIRE (voir outils/carte-aero.py et carte-espagne.py).
const Aero = (() => {
  const BLEU = '#1d4fa3', ROUGE = '#c4161c', VERT = '#2f8a3e', VIOLET = '#75579a', NUIT = '#173a7a', POLICE = '"Avenir Next", "Segoe UI", system-ui, sans-serif';
  const STYLES = {
    CTR: { trait: BLEU, l: 2, tirets: [8, 4], fond: 'rgb(29 79 163 / .12)' },
    TMA: { trait: BLEU, l: 1.5 }, CTA: { trait: BLEU, l: 1.5 }, LTA: { trait: VIOLET, l: 1, tirets: [10, 5] },
    RMZ: { trait: BLEU, l: 1.5, tirets: [2, 4] }, TMZ: { trait: BLEU, l: 1.5, tirets: [2, 4] }, 'RMZ-TMZ': { trait: BLEU, l: 1.5, tirets: [2, 4] },
    FIZ: { trait: BLEU, l: 1.5, tirets: [2, 4] }, ATZ: { trait: BLEU, l: 1, tirets: [3, 3] },
    P: { trait: ROUGE, l: 2, fond: 'rgb(196 22 28 / .2)' }, R: { trait: ROUGE, l: 1.3, fond: 'rgb(196 22 28 / .06)' },
    D: { trait: ROUGE, l: 1.2, tirets: [6, 4] }, SIV: { trait: VERT, l: 1.2, tirets: [12, 4, 3, 4] }, FIR: { trait: '#555', l: 1.4, tirets: [14, 5] },
  };
  const VFR_PLAFOND = 11500, ROUTE_HAUTE = 19500, TUILE = 256;
  const BALISES = new Set(['VOR-DME', 'VOR', 'NDB', 'TACAN', 'VORTAC', 'DME', 'DME-ATT']);
  let donnees = null, mode = null, couche = null, carte = null;
  const etiquettes = new Map();

  const mx = lon => (lon + 180) / 360;
  const my = lat => .5 - Math.log(Math.tan(Math.PI / 4 + lat * Math.PI / 360)) / (2 * Math.PI);
  /// Liste lat, lon, lat, lon… vers des coordonnées entre 0 et 1, avec son cadre.
  function projeter(plat) {
    const p = new Float64Array(plat.length), c = [1, 1, 0, 0];
    for (let i = 0; i < plat.length; i += 2) {
      const x = p[i] = mx(plat[i + 1]), y = p[i + 1] = my(plat[i]);
      c[0] = Math.min(c[0], x); c[1] = Math.min(c[1], y); c[2] = Math.max(c[2], x); c[3] = Math.max(c[3], y);
    }
    return { p, c };
  }
  const plage = (bas, haut) => `${bas} → ${haut}`;

  function preparer(d) {
    const contours = d.contours.map(projeter);
    const point = ([genre, nom, lat, lon, route, freq, texte]) => ({ lat, lng: lon, genre, nom, route, freq, texte, x: mx(lon), y: my(lat) });
    return {
      date: d.date,
      espaces: d.espaces.map(([genre, nom, classe, bas, haut, plancher, n, freqs]) => ({ genre, nom, classe, bas, haut, plancher, freqs, ...contours[n] })),
      aerodromes: d.aerodromes.map(([code, nom, lat, lon, alt, statut, ifr, pistes, freqs, ils, declinaison, vac]) => ({ lat, lng: lon, declinaison, vac, code, nom, alt, statut, ifr, pistes, freqs, ils, x: mx(lon), y: my(lat) })),
      routes: d.routes.map(([nom, bas, haut, plancher, nm, cap, sens, de, vers, plat]) => ({ nom, bas, haut, plancher, nm, cap, sens, de, vers, haute: plancher >= ROUTE_HAUTE, ...projeter(plat) })),
      points: d.points.map(point),
    };
  }

  const visible = {
    espace: (e, z) => mode === 'VFR'
      ? e.genre !== 'FIR' && e.plancher < VFR_PLAFOND && z >= (e.genre === 'CTR' || e.genre === 'P' ? 6 : e.genre === 'ATZ' ? 10 : 7)
      : ['CTR', 'TMA', 'CTA', 'FIR'].includes(e.genre) && (e.genre === 'FIR' || z >= 7),
    aerodrome: (a, z) => mode === 'VFR' ? z >= (a.ifr ? 7 : 9) : a.ifr && z >= 7,
    point: (p, z) => BALISES.has(p.genre) ? z >= 7
      : p.genre === 'VFR' ? mode === 'VFR' && z >= 10
      : mode === 'IFR' && z >= (p.route ? 7 : 10),
  };

  /// Place les textes une fois par niveau de zoom, sans chevauchement, du plus important au moins important.
  function placer(z) {
    const cle = mode + z;
    if (etiquettes.has(cle)) return etiquettes.get(cle);
    const t = TUILE * 2 ** z, places = [], cases = new Map(), ctx = document.createElement('canvas').getContext('2d');
    function essayer(x, y, lignes, style, angle = 0) {
      ctx.font = style.police;
      const l = Math.max(...lignes.map(s => ctx.measureText(s).width)) + 6, h = lignes.length * style.h + 3;
      const c = Math.abs(Math.cos(angle)), s = Math.abs(Math.sin(angle)), dl = (l * c + h * s) / 2, dh = (l * s + h * c) / 2;
      const cx = x + (style.aDroite ? l / 2 + style.aDroite : 0), r = [cx - dl, y - dh, cx + dl, y + dh];
      const voisines = [];
      for (let i = Math.floor(r[0] / 128); i <= r[2] / 128; i++) for (let j = Math.floor(r[1] / 128); j <= r[3] / 128; j++) voisines.push(i + ':' + j);
      if (voisines.some(k => cases.get(k)?.some(o => r[0] < o[2] && r[2] > o[0] && r[1] < o[3] && r[3] > o[1]))) return false;
      for (const k of voisines) cases.has(k) ? cases.get(k).push(r) : cases.set(k, [r]);
      places.push({ x: cx, y, lignes, style, angle, l, h, r });
      return true;
    }
    const gras = (n, couleur, plus) => ({ police: `600 ${n}px ${POLICE}`, h: n + 2, couleur, ...plus });
    for (const a of donnees.aerodromes) if (visible.aerodrome(a, z)) essayer(a.x * t, a.y * t, z >= 10 ? [a.code, `${a.alt} ft`] : [a.code], gras(11, mode === 'VFR' ? '#7a1250' : NUIT, { aDroite: 9 }));
    for (const p of donnees.points) if (BALISES.has(p.genre) && visible.point(p, z) && z >= 8) essayer(p.x * t, p.y * t, p.freq && z >= 9 ? [p.nom, p.freq] : [p.nom], gras(11, '#0c6b63', { aDroite: 9 }));
    if (mode === 'IFR') {
      for (const basse of [true, false]) for (const r of donnees.routes) {
        if (r.haute === basse || r.p.length < 4 || z < 7) continue;
        const n = r.p.length, dx = (r.p[n - 2] - r.p[0]) * t, dy = (r.p[n - 1] - r.p[1]) * t, long = Math.hypot(dx, dy);
        if (long < 64) continue;
        let angle = Math.atan2(dy, dx);
        if (Math.abs(angle) > Math.PI / 2) angle += angle > 0 ? -Math.PI : Math.PI;
        essayer(r.p[0] * t + dx / 2, r.p[1] * t + dy / 2, z >= 9 && long > 90 ? [r.nom, r.bas] : [r.nom], gras(10.5, r.haute ? VIOLET : NUIT, { fond: true }), angle);
      }
    }
    if (mode === 'VFR' && z >= 8) {
      const ordre = { P: 0, CTR: 1, R: 2, TMA: 3, CTA: 3, 'RMZ-TMZ': 4, FIZ: 4, ATZ: 6, RMZ: 4, TMZ: 4, D: 5 };
      for (const e of donnees.espaces.filter(e => e.genre in ordre && visible.espace(e, z)).sort((a, b) => ordre[a.genre] - ordre[b.genre])) {
        const [x0, y0, x1, y1] = e.c.map(v => v * t);
        if (x1 - x0 < 60 || y1 - y0 < 34) continue;
        const nom = 'PRD'.includes(e.genre) ? e.nom : `${e.genre} ${e.nom}${e.classe ? ' · ' + e.classe : ''}`;
        essayer((x0 + x1) / 2, (y0 + y1) / 2, [nom, plage(e.bas.split(' / ')[0], e.haut)], gras(10.5, STYLES[e.genre].trait));
      }
    }
    for (const p of donnees.points) if (!BALISES.has(p.genre) && visible.point(p, z) && z >= (p.genre === 'VFR' ? 11 : p.route ? 8 : 11)) essayer(p.x * t, p.y * t, [p.nom], gras(10, p.genre === 'VFR' ? '#7a1250' : '#333', { aDroite: 6 }));
    etiquettes.set(cle, places);
    return places;
  }

  function tracer(ctx, p, t, ox, oy) {
    ctx.beginPath();
    for (let i = 0; i < p.length; i += 2) ctx.lineTo(p[i] * t - ox, p[i + 1] * t - oy);
  }
  function symbole(ctx, p, x, y) {
    ctx.setLineDash([]);
    ctx.beginPath();
    if (p.genre === 'NDB') {
      ctx.fillStyle = '#0c6b63';
      ctx.arc(x, y, 2, 0, 7); ctx.fill();
      ctx.beginPath(); ctx.arc(x, y, 6, 0, 7); ctx.setLineDash([1.5, 2]);
      ctx.strokeStyle = '#0c6b63'; ctx.lineWidth = 2; ctx.stroke();
    } else if (BALISES.has(p.genre)) {
      for (let i = 0; i < 6; i++) ctx.lineTo(x + 7 * Math.cos(i * Math.PI / 3), y + 7 * Math.sin(i * Math.PI / 3));
      ctx.closePath();
      ctx.fillStyle = '#fff'; ctx.fill(); ctx.strokeStyle = '#0c6b63'; ctx.lineWidth = 1.7; ctx.stroke();
      ctx.beginPath(); ctx.arc(x, y, 1.8, 0, 7); ctx.fillStyle = '#0c6b63'; ctx.fill();
    } else {
      ctx.moveTo(x, y - 4.5); ctx.lineTo(x + 4.2, y + 3); ctx.lineTo(x - 4.2, y + 3); ctx.closePath();
      ctx.fillStyle = p.genre === 'VFR' ? '#7a1250' : p.route ? NUIT : '#fff'; ctx.fill();
      ctx.strokeStyle = p.genre === 'VFR' ? '#fff' : NUIT; ctx.lineWidth = 1; ctx.stroke();
    }
  }
  function aerodrome(ctx, a, x, y) {
    const couleur = mode === 'VFR' ? '#7a1250' : NUIT, piste = a.pistes.find(p => p[2]) ?? a.pistes[0];
    ctx.setLineDash([]);
    ctx.beginPath(); ctx.arc(x, y, 5.5, 0, 7);
    ctx.fillStyle = a.ifr ? couleur : '#fff'; ctx.fill(); ctx.strokeStyle = couleur; ctx.lineWidth = 1.7; ctx.stroke();
    const qfu = piste && parseInt(piste[0], 10);
    if (!qfu) return;
    const r = qfu * Math.PI / 18, dx = 8 * Math.sin(r), dy = -8 * Math.cos(r);
    ctx.beginPath(); ctx.moveTo(x - dx, y - dy); ctx.lineTo(x + dx, y + dy);
    ctx.strokeStyle = '#fff'; ctx.lineWidth = 4; ctx.stroke(); ctx.strokeStyle = couleur; ctx.lineWidth = 2; ctx.stroke();
  }

  function dessiner(ctx, coords) {
    const z = coords.z, t = TUILE * 2 ** z, ox = coords.x * TUILE, oy = coords.y * TUILE, m = 12;
    const cadre = [(ox - m) / t, (oy - m) / t, (ox + TUILE + m) / t, (oy + TUILE + m) / t];
    const touche = c => c[0] < cadre[2] && c[2] > cadre[0] && c[1] < cadre[3] && c[3] > cadre[1];
    const dedans = p => p.x > cadre[0] && p.x < cadre[2] && p.y > cadre[1] && p.y < cadre[3];
    ctx.lineJoin = 'round';
    for (const e of donnees.espaces) {
      if (!touche(e.c) || !visible.espace(e, z)) continue;
      const s = STYLES[e.genre], discret = mode === 'IFR' && e.genre !== 'FIR';
      tracer(ctx, e.p, t, ox, oy);
      ctx.closePath();
      if (s.fond) { ctx.fillStyle = s.fond; ctx.fill(); }
      ctx.globalAlpha = discret ? .35 : 1;
      ctx.setLineDash(s.tirets ?? []);
      ctx.strokeStyle = e.classe === 'E' ? VIOLET : s.trait;
      ctx.lineWidth = s.l;
      ctx.stroke();
      ctx.globalAlpha = 1;
    }
    if (mode === 'IFR') {
      ctx.setLineDash([]);
      for (const haute of [true, false]) for (const r of donnees.routes) {
        if (r.haute !== haute || !touche(r.c)) continue;
        tracer(ctx, r.p, t, ox, oy);
        ctx.strokeStyle = haute ? VIOLET : NUIT; ctx.lineWidth = haute ? 1 : 1.8; ctx.stroke();
      }
    }
    for (const p of donnees.points) if (dedans(p) && visible.point(p, z)) symbole(ctx, p, p.x * t - ox, p.y * t - oy);
    for (const a of donnees.aerodromes) if (dedans(a) && visible.aerodrome(a, z)) aerodrome(ctx, a, a.x * t - ox, a.y * t - oy);
    ctx.setLineDash([]);
    ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    for (const e of placer(z)) {
      if (e.r[0] > ox + TUILE || e.r[2] < ox || e.r[1] > oy + TUILE || e.r[3] < oy) continue;
      ctx.save();
      ctx.translate(e.x - ox, e.y - oy);
      ctx.rotate(e.angle);
      ctx.font = e.style.police;
      if (e.style.fond) { ctx.fillStyle = 'rgb(255 255 255 / .9)'; ctx.fillRect(-e.l / 2, -e.h / 2, e.l, e.h); }
      ctx.strokeStyle = 'rgb(255 255 255 / .9)'; ctx.lineWidth = 3; ctx.fillStyle = e.style.couleur;
      e.lignes.forEach((s, i) => {
        const y = (i - (e.lignes.length - 1) / 2) * e.style.h + .5;
        if (!e.style.fond) ctx.strokeText(s, 0, y);
        ctx.fillText(s, 0, y);
      });
      ctx.restore();
    }
  }

  const Couche = L.GridLayer.extend({
    createTile(coords) {
      const tuile = document.createElement('canvas'), d = Math.min(devicePixelRatio || 1, 2);
      tuile.width = tuile.height = TUILE * d;
      const ctx = tuile.getContext('2d');
      ctx.scale(d, d);
      dessiner(ctx, coords);
      return tuile;
    },
  });

  function contient({ p }, x, y) {
    let dans = false;
    for (let i = 0, j = p.length - 2; i < p.length; j = i, i += 2)
      if ((p[i + 1] > y) !== (p[j + 1] > y) && x < (p[j] - p[i]) * (y - p[i + 1]) / (p[j + 1] - p[i + 1]) + p[i]) dans = !dans;
    return dans;
  }
  function eloignement({ p }, x, y) {
    let d = Infinity;
    for (let i = 0; i + 3 < p.length; i += 2) {
      const dx = p[i + 2] - p[i], dy = p[i + 3] - p[i + 1];
      const k = Math.max(0, Math.min(1, ((x - p[i]) * dx + (y - p[i + 1]) * dy) / (dx * dx + dy * dy || 1)));
      d = Math.min(d, Math.hypot(p[i] + k * dx - x, p[i + 1] + k * dy - y));
    }
    return d;
  }
  /// Ce qui se trouve sous le point touché, en texte.
  function decrire(position) {
    const z = Math.min(Math.round(carte.getZoom()), couche.options.maxNativeZoom), pixel = 1 / (256 * 2 ** carte.getZoom());
    const x = mx(position.lng), y = my(position.lat), pres = p => Math.hypot(p.x - x, p.y - y) < 14 * pixel, fiches = [];
    for (const a of donnees.aerodromes) if (pres(a) && visible.aerodrome(a, z)) fiches.push([`${a.code} ${a.nom}`, `Altitude ${a.alt} ft`,
      ...a.pistes.map(([nom, long]) => `Piste ${nom}${long ? `, ${long} m` : ''}`), ...(mode === 'IFR' ? a.ils : []), a.freqs.filter(f => !f.startsWith('VDF')).join(', ')]);
    for (const p of donnees.points) if (pres(p) && visible.point(p, z)) fiches.push([p.nom, [p.genre === 'WPT' ? 'Point IFR' : p.genre === 'VFR' ? 'Point VFR' : p.genre, p.freq].filter(Boolean).join(' '), p.texte]);
    if (mode === 'IFR') for (const r of donnees.routes) if (eloignement(r, x, y) < 7 * pixel) fiches.push([`Route ${r.nom}`, `${r.de} à ${r.vers}, ${r.nm} NM${r.cap ? `, route magnétique ${r.cap.padStart(3, '0')}°` : ''}`, plage(r.bas, r.haut)]);
    for (const e of donnees.espaces.filter(e => visible.espace(e, z) && e.genre !== 'FIR' && contient(e, x, y)).sort((a, b) => a.plancher - b.plancher))
      fiches.push(['PRD'.includes(e.genre) ? e.nom : `${e.genre} ${e.nom}`, (e.classe ? `Classe ${e.classe}, ` : '') + plage(e.bas, e.haut), e.freqs.join(', ')]);
    return fiches;
  }
  function toucher(e) {
    if (!couche || Superposition.choixEnCours() || Plan.enEdition()) return;
    const fiches = decrire(e.latlng);
    if (!fiches.length) return;
    const z = Math.round(carte.getZoom()), pixel = 1 / (256 * 2 ** carte.getZoom());
    const terrain = donnees.aerodromes.find(a => visible.aerodrome(a, z) && Math.hypot(a.x - mx(e.latlng.lng), a.y - my(e.latlng.lat)) < 14 * pixel);
    const point = donnees.points.find(p => visible.point(p, z) && Math.hypot(p.x - mx(e.latlng.lng), p.y - my(e.latlng.lat)) < 14 * pixel);
    Notam.fermer();
    ouvrirFiche(e.latlng, fiches, terrain, terrain && Meteo.lire(terrain.code, terrain), point);
    // La météo arrive ensuite si elle n'était pas encore là.
    if (terrain && !Meteo.lire(terrain.code, terrain)) { const p = fenetre; Meteo.charger().then(() => { if (p === fenetre && p.isOpen()) ouvrirFiche(e.latlng, fiches, terrain, Meteo.lire(terrain.code, terrain)); }, () => {}); }
  }
  let fenetre = null;
  function ouvrirFiche(position, fiches, terrain, temps, point) {
    const boite = document.createElement('div');
    if (temps) fiches = [fiches[0], temps, ...fiches.slice(1)];
    if (terrain) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'bouton';
      b.textContent = `Poser une carte de ${terrain.code}`;
      b.onclick = () => { carte.closePopup(); Superposition.ajouter(terrain.code); };
      boite.append(b);
    }
    const notam = Notam.bloc(terrain ?? point ?? position, terrain?.code, !!(terrain ?? point), () => {
      const zone = boite.parentElement, haut = zone.scrollTop;
      fenetre.update();
      zone.scrollTop = haut;
    });
    if (terrain) boite.append(notam);
    for (const [i, [titre, ...lignes]] of fiches.entries()) {
      const b = document.createElement('b');
      b.textContent = titre;
      boite.append(b);
      for (const l of lignes.filter(Boolean)) {
        const p = document.createElement('p');
        p.textContent = l;
        boite.append(p);
      }
      if (!terrain && !i) boite.append(notam);
    }
    fenetre = L.popup({ className: 'fiche', maxWidth: innerWidth < 900 ? 235 : 270, maxHeight: 280, autoPan: suivi === null, autoPanPaddingTopLeft: [innerWidth < 900 ? 14 : marges().paddingTopLeft[0] - 36, innerWidth < 900 ? 60 : 14], autoPanPaddingBottomRight: [70, marges().paddingBottomRight[1] - 26] }).setLatLng(position).setContent(boite).openOn(carte);
  }

  async function charger() {
    if (!donnees) {
      const prendre = async nom => {
        const r = await fetch(nom);
        if (!r.ok) throw new Error(r.status);
        return preparer(await r.json());
      };
      const [france, espagne] = await Promise.all([prendre('aero.json'), prendre('espagne.json')]);
      donnees ??= { dates: [france.date, espagne.date] };
      for (const quoi of ['espaces', 'aerodromes', 'routes', 'points']) donnees[quoi] ??= [...france[quoi], ...espagne[quoi]];
      await document.fonts.ready;
    }
    return donnees;
  }

  return {
    charger, ouvrirFiche,
    donnees: () => donnees,
    terrain: code => donnees?.aerodromes.find(a => a.code === code),
    async choisir(c, nouveau) {
      if (!carte) {
        carte = c;
        carte.on('click', toucher);
      }
      mode = nouveau;
      if (nouveau) await charger();
      // L'utilisateur a pu changer d'avis pendant le chargement.
      if (mode !== nouveau) return;
      couche?.remove();
      carte.closePopup();
      const [france, espagne] = (donnees?.dates ?? []).map(d => new Date(d).toLocaleDateString('fr-FR', { month: 'long', year: 'numeric' }));
      couche = mode && new Couche({ pane: 'aero', tileSize: TUILE, maxZoom: 19, maxNativeZoom: 14, noWrap: true,
        attribution: `Données adaptées : <a href="https://www.sia.aviation-civile.gouv.fr">SIA</a> (${france}) et <a href="https://www.enaire.es">ENAIRE</a> (${espagne}), simulation uniquement` }).addTo(carte);
    },
  };
})();
