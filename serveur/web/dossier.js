'use strict';
// Dossier de vol IFR : route, SID et STAR, carburant, masses et passage aux points, à partir du formulaire.
const Dossier = (() => {
  const PISTE_IFR_M = 1200, VENTS_MAX = 12, ATTENTE_PROCEDURES = 12, ATTENTE_METEO_MS = 3000, NOUVEL_ESSAI_MS = 60_000;
  const lireLocal = (cle, defaut) => { try { return JSON.parse(localStorage.getItem(cle)) ?? defaut; } catch { return defaut; } };
  const ecrireLocal = (cle, v) => { try { localStorage.setItem(cle, JSON.stringify(v)); } catch { /* navigation privée */ } };
  const el = (balise, texte, classe, ...enfants) => {
    const e = document.createElement(balise);
    if (texte != null) e.textContent = texte;
    if (classe) e.className = classe;
    e.append(...enfants.filter(Boolean));
    return e;
  };
  const rad = d => d * Math.PI / 180, pause = ms => new Promise(ok => setTimeout(ok, ms));
  const duree = h => { const m = Math.round(h * 60); return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')}`; };
  const heure = s => new Date(s * 1000).toISOString().slice(11, 16);
  const nombre = v => Math.round(v).toLocaleString('fr-FR');
  const champ = nom => $('vol').elements[nom];
  const code = nom => champ(nom).value.trim().toUpperCase();
  const reel = nom => Math.max(0, parseFloat(champ(nom).value) || 0);

  let vol = null, tour = 0;
  function dire(texte, panne = false) {
    $('etat-dossier').textContent = texte;
    $('etat-dossier').classList.toggle('panne', panne);
  }

  // ---- Avion ----
  /// Les réglages sont gardés par type, dans ce navigateur : chacun a son avion.
  let reglages = lireLocal('flotte', {});
  function choisirAvion(type) {
    const a = FLOTTE[type], r = reglages[type] ?? {};
    champ('avion').value = type;
    champ('passagers').value = r.passagers ?? Math.round(a.sieges * (a.jet ? .8 : .5));
    champ('passagers').max = a.sieges;
    champ('fret').value = r.fret ?? 0;
    champ('vide').value = r.vide ?? a.vide;
    champ('supplement').value = r.supplement ?? 0;
    champ('ci').value = r.ci ?? 30;
    champ('ci').closest('label').hidden = !a.jet;
  }
  function garderAvion() {
    const type = champ('avion').value;
    reglages[type] = Object.fromEntries(['passagers', 'fret', 'vide', 'supplement', 'ci'].map(n => [n, reel(n)]));
    ecrireLocal('flotte', reglages);
    ecrireLocal('mon-avion', type);
  }
  function listerAvions() {
    const pilotes = new Map();
    for (const { d } of avions.values()) if (FLOTTE[d.type]) pilotes.set(d.type, [...pilotes.get(d.type) ?? [], d.nom]);
    champ('avion').replaceChildren(...Object.entries(FLOTTE).map(([type, a]) => new Option(`${a.nom}${pilotes.has(type) ? ` (${pilotes.get(type).join(', ')})` : ''}`, type)));
    const garde = lireLocal('mon-avion', '');
    return FLOTTE[garde] ? garde : pilotes.keys().next().value ?? 'A320';
  }

  // ---- Pistes, SID et STAR ----
  const connues = new Map(), muets = new Map();
  let sansCode = false;
  /// Le serveur demande les procédures à un simulateur connecté. Renvoie null si personne ne répond.
  async function procedures(terrain) {
    if (connues.has(terrain)) return connues.get(terrain);
    if (sansCode || Date.now() - (muets.get(terrain) ?? 0) < NOUVEL_ESSAI_MS) return null;
    for (let i = 0; i < ATTENTE_PROCEDURES; i++) {
      const r = await Superposition.modifier('procedures', { method: 'POST', body: terrain });
      if (!r) { sansCode = true; return null; }
      if (r.texte != null) {
        const p = { pistes: [], sid: [], star: [] };
        for (const l of r.texte.split('\n')) {
          const [genre, nom, pistes, bouts] = l.split(' '), liste = t => !t || t === '*' ? [] : t.split(',');
          if (genre === 'P') p.pistes = liste(nom);
          if (genre === 'D' || genre === 'A') p[genre === 'D' ? 'sid' : 'star'].push({ nom, pistes: liste(pistes), bouts: liste(bouts) });
        }
        connues.set(terrain, p);
        return p;
      }
      if (!r.simulateur) return null;
      await pause(1000);
    }
    muets.set(terrain, Date.now());
    return null;
  }
  const dessert = (p, piste) => !piste || !p.pistes.length || p.pistes.includes(piste);
  /// Piste la plus face au vent parmi celles qui ont une procédure, la plus longue si le vent est faible.
  function pisteFace(terrain, noms, vent) {
    let mieux = '', note = -Infinity;
    for (const nom of noms) {
      let cap = parseInt(nom, 10) * 10 + terrain.declinaison, long = 0;
      for (const [paire, l, , la1, lo1, la2, lo2] of terrain.pistes) {
        const i = paire.split('/').indexOf(nom);
        if (i < 0) continue;
        long = l ?? 0;
        if (la1 != null && la2 != null) cap = Math.atan2((lo2 - lo1) * Math.cos(rad(la1)), la2 - la1) * 180 / Math.PI + i * 180;
      }
      const face = vent ? vent.kt * Math.cos(rad(vent.de - cap)) : 0, n = face + Math.min(long, 3000) / 400;
      if (n > note) { note = n; mieux = nom; }
    }
    return mieux;
  }
  const nomsDePistes = terrain => terrain.pistes.filter(p => (p[1] ?? 0) >= 500).flatMap(p => p[0].split('/'));

  /// Remplit une liste en gardant le choix fait s'il existe encore.
  function remplir(nom, options, choisi) {
    const s = champ(nom);
    s.replaceChildren(...options.map(([valeur, texte]) => new Option(texte, valeur)));
    s.value = options.some(([v]) => v === choisi) ? choisi : '';
  }
  const COTES = { depart: ['pisteDepart', 'sid', 'vers'], arrivee: ['pisteArrivee', 'star', 'depuis'] };
  function proposer(cote, c) {
    const [nomPiste, genre, lien] = COTES[cote];
    remplir(nomPiste, [['', `Auto${c.auto ? ` (${c.auto})` : ''}`], ...c.pistes.map(p => [p, p])], champ(nomPiste).value);
    // Tant que la piste est libre, toutes les procédures sont proposées : celle qu'on choisit décide de la piste.
    const imposee = champ(nomPiste).value, liste = (c.p?.[genre] ?? []).filter(s => dessert(s, imposee));
    const detail = s => `${s.nom} ${lien} ${s.bouts.join(', ')}${imposee || !s.pistes.length ? '' : `, piste ${s.pistes.join(', ')}`}`;
    remplir(genre, [['', c.procedure && !champ(genre).value ? `Auto (${c.procedure.nom})` : liste.length ? 'Auto' : 'Aucune connue'], ['-', 'Aucune'],
      ...liste.map(s => [s.nom, detail(s)])], champ(genre).value);
  }

  /// Piste et procédures permises d'un côté du vol.
  async function cote(nom, terrain) {
    const p = await procedures(terrain.code), [nomPiste, genre] = COTES[nom], liste = p?.[genre] ?? [];
    const pistes = p?.pistes.length ? p.pistes : nomsDePistes(terrain);
    const choix = champ(genre).value, choisie = liste.find(s => s.nom === choix), utiles = choisie ? [choisie] : liste;
    const servies = pistes.filter(q => !utiles.length || utiles.some(s => dessert(s, q)));
    const auto = pisteFace(terrain, servies.length ? servies : pistes, Meteo.vent(terrain.code));
    const voulue = champ(nomPiste).value, piste = pistes.includes(voulue) ? voulue : auto;
    const permises = choix === '-' ? [] : liste.filter(s => dessert(s, piste) && s.bouts.length);
    const imposee = permises.find(s => s.nom === choix);
    return { p, pistes, auto, piste, permises: imposee ? [imposee] : permises, procedure: null };
  }

  // ---- Calcul ----
  const bouts = c => [...new Set(c.permises.flatMap(s => s.bouts))];
  function calculerRoute(d, a, b, niveau, dep, arr) {
    const [da, db] = [a, b].map(t => ({ lat: t.lat, lng: t.lng, nom: t.code }));
    const essais = [[bouts(dep), bouts(arr)], [bouts(dep), []], [[], bouts(arr)], [[], []]];
    let r = null;
    for (const [sorties, entrees] of essais) {
      try { r = Route.calculer(d, da, db, niveau, sorties, entrees); } catch { continue; }
      if (r.points.length > 2) break;
    }
    return r;
  }
  function suivrePlan(a, b) {
    const points = Plan.points();
    if (points[0]?.nom !== a.code || points.at(-1)?.nom !== b.code) throw new Error(`Le plan de la carte ne va pas de ${a.code} à ${b.code}.`);
    return { points, demande: Vol.cap(a, b) < 180 ? 1 : 2 };
  }
  /// Aérodrome IFR le plus proche de l'arrivée où l'avion peut se poser, équipé d'un ILS si possible.
  function degagementAuto(d, b, avion, depart) {
    const permis = d.aerodromes.filter(a => a.ifr && a.statut === 'CAP' && a !== b && Math.max(...a.pistes.map(p => p[1] ?? 0)) >= Math.max(avion.piste, avion.jet ? PISTE_IFR_M : 0));
    const note = a => { const nm = Route.milles(a, b); return nm < 25 || nm > 300 ? Infinity : nm + (a.ils.length ? 0 : 60) + (a === depart ? 40 : 0); };
    const mieux = permis.sort((x, y) => note(x) - note(y))[0];
    return mieux && note(mieux) < Infinity ? mieux : null;
  }
  const previsions = new Map();
  /// Vents à quelques points de la route. Sans eux, le vol est calculé en air calme.
  async function vents(points) {
    const total = points.slice(1).reduce((s, p, i) => s + Route.milles(points[i], p), 0), n = Math.max(2, Math.min(VENTS_MAX, Math.ceil(total / 80))), lieux = [];
    for (let i = 0; i < n; i++) {
      let reste = total * i / (n - 1), k = 0;
      while (k < points.length - 2 && reste > Route.milles(points[k], points[k + 1])) reste -= Route.milles(points[k], points[++k]);
      const nm = Route.milles(points[k], points[k + 1]), part = nm ? Math.min(1, reste / nm) : 0;
      lieux.push(['lat', 'lng'].map(c => (points[k][c] + (points[k + 1][c] - points[k][c]) * part).toFixed(2)).join(','));
    }
    const cle = lieux.join(';'), garde = previsions.get(cle);
    if (garde && Date.now() - garde.quand < 1800_000) return garde.liste;
    try {
      const r = await fetch(`vents.json?p=${cle}`, { signal: AbortSignal.timeout(25_000) });
      if (!r.ok) return null;
      const liste = [(await r.json())].flat().map(v => ({ lat: v.latitude, lng: v.longitude, hourly: v.hourly }));
      previsions.set(cle, { quand: Date.now(), liste });
      return liste;
    } catch { return null; }
  }
  function depart() {
    const [h, m] = (champ('heure').value || heure(Date.now() / 1000)).split(':').map(Number), t = new Date();
    t.setUTCHours(h, m, 0, 0);
    // Une heure déjà passée est celle de demain.
    return t / 1000 + (t < Date.now() - 2 * 3600_000 ? 86400 : 0);
  }

  async function calculer() {
    const moi = ++tour, perime = () => moi !== tour;
    dire('Calcul…');
    garderAvion();
    // Une météo lente n'arrête pas le calcul : il est refait quand elle arrive.
    let tard = false;
    const meteo = Meteo.charger().then(() => { if (tard && !perime()) calculer(); }, () => {});
    const [d] = await Promise.all([Aero.charger().catch(() => null), Plan.preparer(), Promise.race([meteo, pause(ATTENTE_METEO_MS).then(() => { tard = true; })])]);
    if (perime()) return;
    if (!d) return dire('Les données aéronautiques sont injoignables.', true);
    const codes = ['depart', 'arrivee'].map(code), [a, b] = codes.map(Aero.terrain), absent = codes.filter(c => !Aero.terrain(c));
    if (absent.length) return dire(`${absent.map(c => c || 'Aérodrome vide').join(' et ')} : introuvable en France et en Espagne.`, true);
    if (a === b) return dire("Le départ et l'arrivée sont les mêmes.", true);
    const type = champ('avion').value, avion = { ...FLOTTE[type], vide: reel('vide') || FLOTTE[type].vide };
    const niveau = parseInt(champ('niveau').value.replace(/\D/g, ''), 10) || 0;
    if (niveau && (niveau < 20 || niveau > avion.plafond)) return dire(`Cet avion vole entre les niveaux 20 et ${avion.plafond}.`, true);
    const voulu = code('degagement'), sans = ['AUCUN', 'NON', '-'].includes(voulu);
    const degagement = sans ? null : voulu ? Aero.terrain(voulu) : degagementAuto(d, b, avion, a);
    if (voulu && !sans && !degagement) return dire(`${voulu} : dégagement introuvable en France et en Espagne.`, true);
    if (degagement === b) return dire("Le dégagement est l'aérodrome d'arrivée.", true);
    const attente = setTimeout(() => dire('Le simulateur cherche les pistes, SID et STAR…'), 1500);
    try {
      const [dep, arr] = await Promise.all([cote('depart', a), cote('arrivee', b)]);
      if (perime()) return;
      const enPlan = champ('route').value === 'plan';
      const options = { ci: avion.jet ? reel('ci') : 0, passagers: Math.round(reel('passagers')), fret: reel('fret'), supplement: reel('supplement'), degagement, niveau, depart: depart() };
      const preparer = (r, vents, fl) => Vol.preparer(avion, { ...options, niveau: fl, points: r.points, parite: r.demande, vents });
      const route = fl => enPlan ? suivrePlan(a, b) : calculerRoute(d, a, b, fl, dep, arr);
      let r = route(niveau), air = await vents(r.points);
      if (perime()) return;
      let v = preparer(r, air, niveau);
      // Les voies ouvertes dépendent du niveau, qui dépend de la route.
      if (!enPlan && r.fl !== v.niveau) { r = route(v.niveau); v = preparer(r, air, v.niveau); }
      // Procédures qui rejoignent vraiment la route.
      const milieu = r.points.slice(1, -1), lier = (c, p) => { c.procedure = (p && c.permises.find(s => s.bouts.includes(p.nom))) ?? null; };
      lier(dep, milieu[0]);
      lier(arr, milieu.at(-1));
      proposer('depart', dep);
      proposer('arrivee', arr);
      const inconnu = [[dep, a], [arr, b]].filter(([c]) => !c.p).map(([, t]) => t.code);
      $('etat-procedures').textContent = inconnu.length
        ? sansCode ? 'Le code de la carte est nécessaire pour lire les SID et STAR.' : `SID et STAR de ${inconnu.join(' et ')} inconnues : mettez un simulateur en vol, X-Plane ou Flight Simulator, avec Vol ensemble à jour.` : '';
      for (const [c, choix, genre] of [[dep, 'sid', 'SID'], [arr, 'star', 'STAR']]) {
        const nom = champ(choix).value;
        if (nom && nom !== '-' && c.procedure?.nom !== nom) v.avis.push(`La ${genre} ${nom} ne rejoint pas la route.`);
      }
      for (const [t, c] of [[a, dep], [b, arr]]) {
        const long = t.pistes.find(p => p[0].split('/').includes(c.piste))?.[1];
        if (long && long < avion.piste) v.avis.push(`Piste ${c.piste} de ${t.code} courte pour cet avion : ${nombre(long)} m.`);
      }
      vol = { d, a, b, avion, type, options, points: r.points, dep, arr, v, air };
      dire('');
      afficher();
    } catch (e) {
      dire(e.message, true);
    } finally { clearTimeout(attente); }
  }

  // ---- Résultat ----
  const table = (lignes, classe) => el('table', null, classe, ...lignes.map(([titre, valeurs, genre]) => el('tr', null, genre, el('th', titre), ...valeurs.map(x => typeof x === 'string' ? el('td', x) : x))));
  const section = (titre, ...enfants) => el('section', null, '', el('h3', titre), ...enfants);
  function texteRoute() {
    const { d, points, dep, arr } = vol, milieu = points.slice(1, -1);
    const bout = (t, c) => t.code + (c.piste ? `/${c.piste}` : '');
    const route = milieu.length > 1 ? Route.texte(d, milieu, true) : milieu[0]?.nom ?? 'DCT';
    return [bout(vol.a, dep), dep.procedure?.nom, route, arr.procedure?.nom, bout(vol.b, arr)].filter(Boolean).join(' ');
  }
  function afficher() {
    const { a, b, avion, type, options, v, dep, arr, points, d, air } = vol, t0 = options.depart;
    const niveaux = [v.niveau, ...v.vol.marches.map(m => m.fl)].map(n => `FL ${String(n).padStart(3, '0')}`).join(' puis ');
    const vent = Math.round(v.vol.ventMoyen), litres = kg => avion.densite === .72 ? ` (${nombre(kg / avion.densite)} L)` : '';
    const kg = x => `${nombre(x)} kg`, limite = (x, max) => [el('td', kg(x), x > max ? 'trop' : ''), kg(max)];
    const resume = el('section', null, '',
      el('p', `${a.code} → ${b.code}, ${avion.nom}`, 'resume'),
      el('p', `${nombre(v.vol.nm)} NM, ${duree(v.vol.h)}, ${niveaux}${v.vol.mach ? `, Mach ${v.vol.mach.toFixed(2).slice(1)}` : ''}. Départ ${heure(t0)} UTC, arrivée ${heure(t0 + v.vol.h * 3600)} UTC.`, 'detail'),
      ...v.avis.map(x => el('p', x, 'avis')));
    const carburant = section('Carburant', table([
      ['Roulage', ['', kg(v.roulage)]],
      [`Trajet ${a.code} ${b.code}`, [duree(v.vol.h), kg(v.trajet)]],
      [`Réserve de route ${avion.jet ? 5 : 10} %`, ['', kg(v.alea)]],
      [v.deg ? `Dégagement ${v.deg.code}` : 'Sans dégagement', [v.deg ? duree(v.deg.h) : '', kg(v.degagement)]],
      ['Réserve finale', ['0 h 30', kg(v.reserve)]],
      ...(v.supplement ? [['En plus', ['', kg(v.supplement)]]] : []),
      ['À embarquer', [duree(v.autonomie), `${kg(v.bloc)}${litres(v.bloc)}`], 'fort'],
    ]));
    const masses = section('Masses', table([
      ['', [el('th', 'Prévue'), el('th', 'Maximum')]],
      ['Sans carburant', limite(v.zfw, avion.mzfw)], ['Au décollage', limite(v.tow, avion.mtow)],
      ["À l'atterrissage", limite(v.ldw, avion.mlw)], ['Carburant', limite(v.bloc, avion.plein)],
    ]));
    const tonnes = x => (x / 1000).toFixed(1), saisie = !avion.jet ? null : section('À taper au MCDU', table([
      ['FROM/TO', [`${a.code}/${b.code}`]], ['ALTN', [v.deg?.code ?? 'aucun']], ['COST INDEX', [String(Math.round(options.ci))]],
      ['CRZ FL', [`FL${v.niveau}`]], ['TRIP WIND', [vent ? `${vent < 0 ? 'HD' : 'TL'}${String(Math.abs(vent)).padStart(3, '0')}` : '0']],
      ['ZFW', [tonnes(v.zfw)]], ['BLOCK', [tonnes(v.bloc)], 'fort'],
    ]));
    const voies = Route.voies(d, points), j = v.vol.journal, entete = el('tr', null, '', ...['Point', 'Voie', 'Cap', 'NM', 'FL', 'Vent', 'UTC', 'Reste'].map(x => el('th', x)));
    const journal = el('table', null, 'journal', el('thead', null, '', entete), el('tbody', null, '', ...j.map((p, i) => el('tr', null, '', el('th', p.nom),
      ...[i === 1 ? dep.procedure?.nom ?? '' : i && i === j.length - 1 ? arr.procedure?.nom ?? '' : i ? voies[i - 1] || 'DCT' : '',
        i ? `${Plan.cap(points[i - 1], points[i])}°` : '', i ? nombre(p.nm) : '', p.fl ? String(p.fl).padStart(3, '0') : '',
        air && p.fl ? `${String(Math.round(p.vent.de / 10) * 10 || 360).padStart(3, '0')}°/${Math.round(p.vent.vent)}` : '',
        heure(t0 + p.h * 3600), kg(v.bloc - v.roulage - p.brule)].map(x => el('td', x))))));
    const temps = [a, b, vol.options.degagement].filter(Boolean).map(t => Meteo.lire(t.code, t)).filter(Boolean);
    $('resultat').replaceChildren(resume, section('Route', el('p', texteRoute(), 'route')), el('div', null, 'colonnes', carburant, masses, saisie),
      section('Passage aux points', el('div', null, 'large', journal)),
      temps.length ? section('Météo', ...temps.map(l => el('p', l.join('\n'), 'meteo'))) : null,
      el('p', `Estimations pour la simulation, jamais pour un vrai vol. ${air ? 'Vents en altitude : Open-Meteo, CC BY 4.0.' : 'Vents en altitude indisponibles : calcul en air calme.'} Les masses sont celles d'un ${type} courant : corrigez la masse à vide d'après votre simulateur.`, 'source'));
    $('resultat').hidden = $('actions').hidden = false;
  }
  function choix() {
    const { dep, arr, v } = vol;
    return [dep.piste && `DEPRWY ${dep.piste}`, dep.procedure && `SID ${dep.procedure.nom}`, arr.piste && `DESRWY ${arr.piste}`, arr.procedure && `STAR ${arr.procedure.nom}`, `CRZ ${v.niveau}`].filter(Boolean);
  }

  function ouvrir() {
    const points = Plan.points(), terrain = p => p && Aero.terrain(p.nom);
    choisirAvion(listerAvions());
    if (!champ('heure').value) champ('heure').value = heure(Math.ceil((Date.now() / 1000 + 1200) / 300) * 300);
    for (const [nom, p] of [['depart', points[0]], ['arrivee', points.length > 1 && points.at(-1)]]) if (!champ(nom).value && terrain(p)) champ(nom).value = p.nom;
    for (const c of Object.keys(COTES)) if (!champ(COTES[c][0]).options.length) proposer(c, { p: null, pistes: [], auto: '', piste: '' });
    $('dossier').showModal();
  }
  return {
    demarrer() {
      $('ouvrir-dossier').onclick = async () => { await Plan.preparer(); ouvrir(); };
      $('fermer-dossier').onclick = () => $('dossier').close();
      $('vol').onsubmit = e => { e.preventDefault(); calculer(); };
      $('vol').onchange = e => {
        const nom = e.target.name;
        if (nom === 'avion') choisirAvion(e.target.value);
        // Un autre aérodrome ou une autre piste n'a pas les mêmes procédures.
        for (const [c, [piste, genre]] of Object.entries(COTES)) {
          if (nom === c) champ(piste).value = '';
          if (nom === c || nom === piste) champ(genre).value = '';
        }
        if (vol) calculer();
      };
      $('envoyer-dossier').onclick = () => Plan.envoyer(vol.points, choix(), $('envoyer-dossier'));
      $('poser-route').onclick = () => { const v = vol.v.vol, kt = v.mach ? v.nm / Math.max(.2, v.h) : vol.avion.tas; if (Plan.remplacer(vol.points, kt)) $('dossier').close(); };
      $('imprimer').onclick = () => print();
    },
  };
})();
