'use strict';
// Cartes d'aéroport (PDF ou image) posées sur la carte. Le serveur les garde pour tout le groupe.
const Superposition = (() => {
  const $ = id => document.getElementById(id);
  const TAILLE_MAX = 2800, VOISIN_KM = 40;
  const poses = new Map();
  let carte = null, attente = null, travail = null;

  // ---- Cartes rangées sur le serveur, réglages d'affichage dans ce navigateur ----
  const lireLocal = (cle, defaut) => { try { return JSON.parse(localStorage.getItem(cle)) ?? defaut; } catch { return defaut; } };
  const ecrireLocal = (cle, v) => { try { localStorage.setItem(cle, JSON.stringify(v)); } catch { /* navigation privée */ } };
  const reglages = lireLocal('plaques', {});
  const regler = p => { reglages[p.id] = { opacite: p.opacite, visible: p.visible }; ecrireLocal('plaques', reglages); };
  let code = lireLocal('code-carte', '');

  /// Le serveur demande un code pour ajouter ou retirer une carte. Renvoie null si l'utilisateur renonce.
  async function modifier(adresse, options) {
    for (;;) {
      const r = await fetch(adresse, { ...options, headers: { 'X-Code': code } });
      if (r.status !== 403) {
        if (!r.ok) throw new Error(r.status);
        ecrireLocal('code-carte', code);
        return r.json();
      }
      const saisi = await demanderCode(code ? 'Ce code ne convient pas.' : '');
      if (saisi === null) return null;
      code = saisi;
    }
  }
  function demanderCode(erreur) {
    $('erreur-code').textContent = erreur;
    $('code-carte').value = '';
    $('acces').returnValue = '';
    $('acces').showModal();
    return new Promise(ok => {
      $('acces').onclose = () => ok($('acces').returnValue === 'ok' ? $('code-carte').value.replace(/[^0-9a-z]/gi, '') : null);
    });
  }

  let tour = 0;
  /// Affiche les cartes ajoutées par les autres et enlève celles qui ont été retirées.
  async function actualiser() {
    const t = ++tour;
    let liste;
    try {
      const r = await fetch('cartes.json', { cache: 'no-store' });
      if (!r.ok) return;
      liste = await r.json();
    } catch { return; }
    // Une carte a été ajoutée ou retirée entre-temps : cette liste est dépassée.
    if (t !== tour) return;
    for (const id of [...poses.keys()]) if (!liste.some(p => p.id === id)) poses.get(id)();
    for (const p of liste) if (!poses.has(p.id)) montrer(p);
  }

  // ---- Affichage ----
  const versMonde = ({ lat, lng }) => [(lng + 180) / 360, .5 - Math.log(Math.tan(Math.PI / 4 + lat * Math.PI / 360)) / (2 * Math.PI)];
  const versPosition = ([x, y]) => L.latLng(Math.atan(Math.sinh(Math.PI * (1 - 2 * y))) * 180 / Math.PI, x * 360 - 180);
  /// Deux repères suffisent : déplacement, rotation et échelle.
  function caler([[p, m], [q, n]]) {
    const dx = q[0] - p[0], dy = q[1] - p[1], ex = n[0] - m[0], ey = n[1] - m[1], d = dx * dx + dy * dy;
    const a = (ex * dx + ey * dy) / d, b = (ey * dx - ex * dy) / d;
    return { a, b, x: m[0] - a * p[0] + b * p[1], y: m[1] - b * p[0] - a * p[1] };
  }
  const placer = ({ a, b, x, y }, [u, v]) => [a * u - b * v + x, b * u + a * v + y];

  const Plaque = L.Layer.extend({
    initialize(plaque) { this.plaque = plaque; },
    onAdd(c) {
      const i = this.image = document.createElement('img');
      i.className = 'plaque leaflet-zoom-animated';
      i.alt = '';
      i.src = `cartes/${this.plaque.id}.jpg`;
      i.style.opacity = this.plaque.opacite;
      c.getPane('plaques').append(i);
      this.dessiner();
    },
    onRemove() { this.image.remove(); },
    getEvents() { return { viewreset: this.dessiner, zoom: this.dessiner, zoomend: this.dessiner, zoomanim: this.animer }; },
    dessiner() { this.poser(carte.latLngToLayerPoint(this.origine()), carte.getZoom()); },
    animer(e) { this.poser(carte._latLngToNewLayerPoint(this.origine(), e.zoom, e.center), e.zoom); },
    origine() { return versPosition([this.plaque.x, this.plaque.y]); },
    poser(o, zoom) {
      const t = 256 * 2 ** zoom, { a, b } = this.plaque;
      this.image.style.transform = `matrix(${a * t}, ${b * t}, ${-b * t}, ${a * t}, ${o.x}, ${o.y})`;
    },
  });

  function cadrer(p) {
    const coins = [[0, 0], [p.l, 0], [0, p.h], [p.l, p.h]].map(c => versPosition(placer(p, c)));
    suivi = null;
    afficherChoix();
    carte.fitBounds(L.latLngBounds(coins), { ...marges(), animate: false });
  }
  const compter = () => { $('nombre-plaques').textContent = poses.size || ''; };
  function montrer(p) {
    Object.assign(p, { opacite: .7, visible: true }, reglages[p.id]);
    const couche = new Plaque(p), li = document.createElement('li');
    if (p.visible) couche.addTo(carte);
    li.innerHTML = `<div><input type="checkbox"><button type="button" class="nom-plaque" title="Aller à cette carte"></button><button type="button" class="retirer" title="Retirer cette carte du serveur">✕</button></div>
      <label><span>Opacité</span><input type="range" min="10" max="100" step="5"><output></output></label>`;
    const [coche, curseur] = li.querySelectorAll('input'), valeur = li.querySelector('output'), nom = li.querySelector('.nom-plaque');
    nom.textContent = p.nom;
    coche.checked = p.visible;
    coche.setAttribute('aria-label', `Afficher ${p.nom}`);
    coche.onchange = () => { p.visible = coche.checked; p.visible ? couche.addTo(carte) : couche.remove(); regler(p); };
    curseur.value = Math.round(p.opacite * 100);
    valeur.textContent = curseur.value + ' %';
    curseur.oninput = () => {
      p.opacite = curseur.value / 100;
      valeur.textContent = curseur.value + ' %';
      if (p.visible) couche.image.style.opacity = p.opacite;
    };
    curseur.onchange = () => regler(p);
    nom.onclick = () => cadrer(p);
    const enlever = () => { couche.remove(); li.remove(); poses.delete(p.id); delete reglages[p.id]; compter(); };
    li.querySelector('.retirer').onclick = async () => {
      if (!confirm(`Retirer « ${p.nom} » pour tout le groupe ?`)) return;
      try {
        if (await modifier(`cartes/${p.id}.jpg`, { method: 'DELETE' }) === null) return;
      } catch (e) {
        // Déjà retirée par quelqu'un d'autre.
        if (e.message !== '404') return alert("La carte n'a pas pu être retirée. Vérifiez la connexion au serveur.");
      }
      tour++;
      enlever();
    };
    $('plaques').append(li);
    poses.set(p.id, enlever);
    compter();
  }

  // ---- Atelier : fichier, page, calage ----
  const DEBUT_AIRAC = Date.UTC(2026, 10, 26), CYCLE = 28 * 864e5;
  function adresseVac(code) {
    const d = new Date(DEBUT_AIRAC + Math.floor((Date.now() - DEBUT_AIRAC) / CYCLE) * CYCLE);
    const mois = 'JAN FEB MAR APR MAY JUN JUL AUG SEP OCT NOV DEC'.split(' ')[d.getUTCMonth()];
    return `https://www.sia.aviation-civile.gouv.fr/media/dvd/eAIP_${String(d.getUTCDate()).padStart(2, '0')}_${mois}_${d.getUTCFullYear()}/Atlas-VAC/PDF_AIPparSSection/VAC/AD/AD-2.${code}.pdf`;
  }
  function etape(nom) {
    for (const e of ['fichier', 'page', 'calage']) $('etape-' + e).hidden = e !== nom;
  }
  const terrain = () => travail.donnees.aerodromes.find(a => a.code === $('code').value.trim().toUpperCase());
  function changerTerrain() {
    const t = terrain(), code = $('code').value.trim().toUpperCase();
    $('nom-terrain').textContent = t ? `(${t.nom})` : '';
    $('sia').toggleAttribute('hidden', !t || !t.vac && !code.startsWith('LF'));
    if (t) $('sia').href = t.vac || adresseVac(code);
  }
  async function ajouter(code) {
    etape('fichier');
    $('message').textContent = '';
    $('fichier').value = '';
    travail = { donnees: { aerodromes: [], points: [] } };
    $('atelier').showModal();
    const courant = travail;
    try { courant.donnees = await Aero.charger(); } catch { $('message').textContent = 'Les données aéronautiques ne se chargent pas.'; }
    if (travail !== courant) return;
    if (!$('codes').children.length) $('codes').append(...courant.donnees.aerodromes.map(a => new Option(a.nom, a.code)));
    if (!code) {
      const [x, y] = versMonde(carte.getCenter());
      code = courant.donnees.aerodromes.reduce((m, a) => { const d = Math.hypot(a.x - x, a.y - y); return d < m.d ? { d, code: a.code } : m; }, { d: 2e-3, code: '' }).code;
    }
    $('code').value = code;
    changerTerrain();
  }

  async function lire(fichier) {
    if (!fichier) return;
    const courant = travail;
    $('message').textContent = 'Lecture du fichier…';
    try {
      if (fichier.type === 'application/pdf' || /\.pdf$/i.test(fichier.name)) {
        const pdfjs = await import('./pdf.mjs');
        pdfjs.GlobalWorkerOptions.workerSrc = 'pdf.worker.mjs';
        const pdf = await pdfjs.getDocument({ data: await fichier.arrayBuffer(), isEvalSupported: false, fontExtraProperties: true }).promise;
        if (travail !== courant) return;
        await choisirPage(pdf, courant, pdfjs.OPS);
      } else {
        const i = await createImageBitmap(fichier), k = Math.min(1, TAILLE_MAX / Math.max(i.width, i.height)), c = document.createElement('canvas');
        c.width = Math.round(i.width * k);
        c.height = Math.round(i.height * k);
        c.getContext('2d').drawImage(i, 0, 0, c.width, c.height);
        if (travail === courant) commencerCalage(c, $('code').value.trim().toUpperCase() || fichier.name.replace(/\.\w+$/, ''), '');
      }
    } catch {
      if (travail === courant) { etape('fichier'); $('message').textContent = "Ce fichier ne s'ouvre pas. Choisissez un PDF ou une image."; }
    }
  }
  async function rendre(page, grand) {
    const v = page.getViewport({ scale: 1 }), c = document.createElement('canvas');
    const viewport = page.getViewport({ scale: grand / Math.max(v.width, v.height) });
    c.width = Math.round(viewport.width);
    c.height = Math.round(viewport.height);
    await page.render({ canvasContext: c.getContext('2d'), viewport }).promise;
    return c;
  }
  /// Texte d'une page, sans espaces. Le SIA nomme ses lettres « MT65 » pour A : pdf.js ne les traduit pas seul.
  async function lireTexte(page, { setFont, showText }) {
    const { fnArray, argsArray } = await page.getOperatorList();
    let noms, texte = '';
    fnArray.forEach((f, i) => {
      if (f === setFont) noms = page.commonObjs.has(argsArray[i][0]) ? page.commonObjs.get(argsArray[i][0]).differences : null;
      if (f === showText) for (const g of argsArray[i][0]) if (g?.unicode) {
        const m = /^MT(\d+)$/.exec(noms?.[g.originalCharCode]);
        texte += m ? String.fromCharCode(m[1]) : g.unicode;
      }
    });
    return texte.replace(/\s/g, '');
  }
  // Dans l'ordre proposé : l'atterrissage à vue d'abord.
  const GENRES = { ATT: 'atterrissage à vue', APP: 'approche à vue', ADC: 'aérodrome', GMC: 'roulage', APDC: 'parkings' };
  async function choisirPage(pdf, courant, ops) {
    $('pages').replaceChildren();
    etape('page');
    const liste = [];
    for (let n = 1; n <= pdf.numPages; n++) {
      const page = await pdf.getPage(n), texte = await lireTexte(page, ops);
      let trouve = texte.match(/AD2([A-Z]{4})(APP|ATT|GMC|APDC|ADC|TXT)\d\d/);
      // En Espagne la carte à vue est la page 1.1, les suivantes portent surtout du texte.
      const espagne = !trouve && texte.match(/AD2-?([A-Z]{4})VAC\d\.1(?!\d\.)/);
      if (espagne) trouve = [espagne[0], espagne[1], 'APP'];
      // Les pages de texte de l'atlas n'ont rien à poser.
      if (trouve?.[2] !== 'TXT') liste.push({ page, n, trouve, rang: trouve ? Object.keys(GENRES).indexOf(trouve[2]) : 9 });
    }
    for (const { page, n, trouve } of liste.sort((a, b) => a.rang - b.rang)) {
      if (travail !== courant) return;
      const vignette = await rendre(page, 300);
      if (travail !== courant) return;
      const b = document.createElement('button'), nom = trouve ? `${trouve[1]} ${GENRES[trouve[2]]}` : `Page ${n}`;
      b.type = 'button';
      b.append(vignette, nom);
      b.onclick = async () => {
        b.disabled = true;
        const image = await rendre(page, TAILLE_MAX);
        if (travail !== courant) return;
        if (trouve && courant.donnees.aerodromes.some(a => a.code === trouve[1])) $('code').value = trouve[1];
        commencerCalage(image, trouve ? nom : `${$('code').value.trim().toUpperCase()} page ${n}`.trim(), trouve?.[2]);
      };
      $('pages').append(b);
    }
    if (!$('pages').children.length) { etape('fichier'); $('message').textContent = 'Aucune carte dans ce PDF.'; }
  }

  /// Endroits dont la position est connue, près du terrain.
  function reperes() {
    const t = terrain(), liste = [];
    if (!t) return liste;
    for (const [nom, , , la1, lo1, la2, lo2] of t.pistes) {
      if (la1 == null || la2 == null) continue;
      const [un, deux] = nom.split('/');
      liste.push({ nom: `Bout de piste ${un}`, m: versMonde({ lat: la1, lng: lo1 }) }, { nom: `Bout de piste ${deux}`, m: versMonde({ lat: la2, lng: lo2 }) });
    }
    const unite = Math.cos(versPosition([t.x, t.y]).lat * Math.PI / 180) * 40075;
    // Les points espagnols ne nomment pas leur terrain : on garde ceux dont c'est l'aéroport le plus proche.
    const cartes = t.vac ? travail.donnees.aerodromes.filter(a => a.vac) : [];
    const ecart = (p, a) => Math.hypot(p.x - a.x, p.y - a.y);
    const duTerrain = p => t.vac ? !/^[A-Z]{2}-/.test(p.nom) && cartes.every(a => ecart(p, a) >= ecart(p, t)) : p.nom.startsWith(t.code.slice(2) + '-');
    const proches = travail.donnees.points.map(p => ({ p, km: Math.hypot(p.x - t.x, p.y - t.y) * unite }))
      .filter(({ p, km }) => km < VOISIN_KM && (p.genre === 'VFR' ? duTerrain(p) : p.freq)).sort((a, b) => a.km - b.km);
    for (const { p } of proches) liste.push({ nom: p.genre === 'VFR' ? `Point ${t.vac ? p.nom : p.nom.split('-')[1]}${p.texte ? ` (${p.texte})` : ''}` : `${p.genre} ${p.nom}`, m: [p.x, p.y], vfr: p.genre === 'VFR' });
    return liste;
  }
  /// Cadre noir du plan, sans le titre ni les tableaux : le plus haut rectangle entre deux longs traits horizontaux.
  function cadrePlan(d, l, h) {
    const noir = (x, y) => { const i = 4 * (y * l + x); return d[i] < 130 && d[i + 1] < 130 && d[i + 2] < 130; };
    // Plus long trait d'une ligne, malgré les petites coupures. Certaines pages sont un peu de travers.
    const trait = (n, est) => {
      let debut = -1, fin = -1, m = [0, 0];
      for (let i = 0; i < n; i++) if (est(i)) {
        if (debut < 0 || i - fin > n / 100) debut = i;
        fin = i;
        if (fin - debut > m[1] - m[0]) m = [debut, fin];
      }
      return m;
    };
    const lignes = [];
    for (let y = 0; y < h; y++) {
      const [x0, x1] = trait(l, x => noir(x, y) || (y > 1 && noir(x, y - 2)) || (y + 2 < h && noir(x, y + 2)));
      if (x1 - x0 < l * .6) continue;
      const avant = lignes.at(-1);
      if (avant && y - avant.bas <= 3) { avant.bas = y; avant.x0 = Math.min(avant.x0, x0); avant.x1 = Math.max(avant.x1, x1); } else lignes.push({ haut: y, bas: y, x0, x1 });
    }
    // Un côté est un trait vertical proche du bout des traits horizontaux.
    const cote = (x, haut, bas, sens) => {
      for (let e = -8; e <= 12; e++) {
        const c = x + sens * e;
        if (c < 0 || c >= l) continue;
        let n = 0;
        for (let y = haut; y < bas; y += 3) n += noir(c, y) || (c > 1 && noir(c - 2, y)) || (c + 2 < l && noir(c + 2, y));
        if (n * 3 > (bas - haut) * .75) return true;
      }
      return false;
    };
    let mieux = null;
    for (let i = 1; i < lignes.length; i++) {
      const a = lignes[i - 1], b = lignes[i], x0 = Math.max(a.x0, b.x0), x1 = Math.min(a.x1, b.x1), haut = a.bas, bas = b.haut;
      if (bas - haut < h * .2 || (mieux && bas - haut <= mieux[3] - mieux[1])) continue;
      if (cote(x0, haut, bas, 1) && cote(x1, haut, bas, -1)) mieux = [x0, haut, x1, bas];
    }
    return mieux;
  }
  function plan(image) {
    const { width: l, height: h } = image, c = cadrePlan(image.getContext('2d').getImageData(0, 0, l, h).data, l, h), bord = 4;
    return c && [c[0] + bord, c[1] + bord, c[2] - bord, c[3] - bord];
  }
  function commencerCalage(image, nom, genre) {
    Object.assign(travail, { image, nom, zoom: 0, cadre: genre ? plan(image) : null, rogne: false, points: [null, null], choix: reperes(), actif: 0 });
    travail.choix.push({ nom: 'Autre endroit, à toucher sur la grande carte', libre: true });
    const { choix } = travail, vfr = choix.filter(c => c.vfr);
    let defaut = [0, Math.min(1, choix.length - 1)];
    // Sur une carte d'approche la piste est minuscule : deux points éloignés sont plus précis.
    if (genre === 'APP' && vfr.length > 1) {
      let loin = 0;
      for (const a of vfr) for (const b of vfr) {
        const d = Math.hypot(a.m[0] - b.m[0], a.m[1] - b.m[1]);
        if (d > loin) { loin = d; defaut = [choix.indexOf(a), choix.indexOf(b)]; }
      }
    }
    if (choix.length === 1) defaut = [0, 0];
    $('reperes').replaceChildren(...[0, 1].map(i => {
      const l = document.createElement('label'), s = document.createElement('select');
      s.append(...choix.map((c, n) => new Option(c.nom, n)));
      s.value = defaut[i];
      s.onchange = () => { travail.points[i] = null; travail.actif = i; rafraichir(); };
      s.onfocus = () => { travail.actif = i; rafraichir(); };
      l.append(`Repère ${i + 1} `, s);
      return l;
    }));
    image.className = 'page';
    $('feuille').replaceChildren(image);
    etape('calage');
    const c = travail.cadre ?? [0, 0, image.width, image.height];
    zoomer(Math.min($('vue').clientWidth / (c[2] - c[0]), 1));
    $('vue').scrollTo(c[0] * travail.zoom, c[1] * travail.zoom);
    rafraichir();
  }
  function zoomer(k, centre) {
    const v = $('vue'), avant = travail.zoom || k, cx = centre?.[0] ?? v.clientWidth / 2, cy = centre?.[1] ?? v.clientHeight / 2;
    k = Math.max(.1, Math.min(3, k));
    const x = (v.scrollLeft + cx) / avant, y = (v.scrollTop + cy) / avant;
    travail.zoom = k;
    $('feuille').style.width = travail.image.width * k + 'px';
    $('feuille').style.height = travail.image.height * k + 'px';
    v.scrollTo(x * k - cx, y * k - cy);
    rafraichir();
  }
  function rafraichir() {
    const t = travail, choix = i => t.choix[$('reperes').querySelectorAll('select')[i].value];
    for (const m of $('feuille').querySelectorAll('.marque, .cadre')) m.remove();
    t.points.forEach((p, i) => {
      if (!p) return;
      const m = document.createElement('i');
      m.className = 'marque';
      m.dataset.n = i + 1;
      m.style.left = p.image[0] * t.zoom + 'px';
      m.style.top = p.image[1] * t.zoom + 'px';
      $('feuille').append(m);
    });
    if (t.cadre) {
      const m = document.createElement('i'), [x0, y0, x1, y1] = t.cadre.map(v => v * t.zoom);
      m.className = 'cadre';
      Object.assign(m.style, { left: x0 + 'px', top: y0 + 'px', width: x1 - x0 + 'px', height: y1 - y0 + 'px' });
      $('feuille').append(m);
    }
    $('rogner').setAttribute('aria-pressed', t.rogne);
    $('rogner').textContent = t.cadre ? 'Garder toute la page' : 'Garder une partie';
    $('vue').classList.toggle('rogne', t.rogne);
    [...$('reperes').children].forEach((l, i) => l.classList.toggle('actif', i === t.actif && !t.rogne));
    const [a, b] = t.points, proches = a && b && (Math.hypot(a.image[0] - b.image[0], a.image[1] - b.image[1]) < 20 || Math.hypot(a.monde[0] - b.monde[0], a.monde[1] - b.monde[1]) < 1e-7);
    $('poser').disabled = !a || !b || proches;
    $('aide').textContent = t.rogne ? 'Tracez un rectangle autour de la partie à garder.'
      : proches ? 'Les deux repères sont au même endroit : changez-en un.'
      : a && b ? 'Les deux repères sont placés. Touchez à nouveau pour corriger le repère choisi.'
      : `Touchez sur la carte ci-dessous : ${choix(t.actif).libre ? 'un endroit facile à reconnaître' : choix(t.actif).nom.replace(/^[BP]/, c => 'le ' + c.toLowerCase())}. Agrandissez pour être précis.`;
  }
  const dansImage = e => {
    const r = $('feuille').getBoundingClientRect();
    return [(e.clientX - r.left) / travail.zoom, (e.clientY - r.top) / travail.zoom];
  };
  async function marquer(e) {
    const t = travail;
    if (t.rogne) return;
    const i = t.actif, image = dansImage(e), k = t.cadre;
    if (k && (image[0] < k[0] || image[1] < k[1] || image[0] > k[2] || image[1] > k[3])) {
      $('aide').textContent = 'Touchez dans la partie gardée, celle qui reste claire.';
      return;
    }
    const c = t.choix[$('reperes').querySelectorAll('select')[i].value];
    let monde = c.m;
    if (c.libre) {
      monde = await demander("Touchez le même endroit sur la grande carte.");
      if (travail !== t) return;
      $('atelier').showModal();
      if (!monde) return;
    }
    t.points[i] = { image, monde };
    if (!t.points[1 - i]) t.actif = 1 - i;
    rafraichir();
  }
  /// Laisse toucher la grande carte, puis revient à l'atelier.
  function demander(texte) {
    $('atelier').close();
    $('consigne').firstElementChild.textContent = texte;
    $('consigne').hidden = false;
    return new Promise(ok => { attente = p => { attente = null; $('consigne').hidden = true; ok(p); }; });
  }

  async function poser() {
    const t = travail, c = t.cadre?.map(Math.round) ?? [0, 0, t.image.width, t.image.height];
    const calage = caler(t.points.map(p => [[p.image[0] - c[0], p.image[1] - c[1]], p.monde]));
    const coupe = document.createElement('canvas');
    coupe.width = c[2] - c[0];
    coupe.height = c[3] - c[1];
    const ctx = coupe.getContext('2d');
    ctx.fillStyle = '#fff';
    ctx.fillRect(0, 0, coupe.width, coupe.height);
    ctx.drawImage(t.image, -c[0], -c[1]);
    const image = await new Promise(ok => coupe.toBlob(ok, 'image/jpeg', .9));
    const { a, b, x, y } = calage, adresse = 'cartes?' + new URLSearchParams({ l: coupe.width, h: coupe.height, a, b, x, y }) + '&nom=' + encodeURIComponent(t.nom);
    $('poser').disabled = true;
    $('aide').textContent = 'Envoi au serveur…';
    let p = null, erreur = '';
    try { p = await modifier(adresse, { method: 'POST', body: image }); } catch (e) {
      erreur = e.message === '507' ? 'Le serveur est plein : retirez des cartes, puis recommencez.' : "La carte n'a pas pu être enregistrée sur le serveur. Réessayez.";
    }
    if (p) tour++;
    if (travail !== t) { if (p) montrer(p); return; }
    if (!p) { rafraichir(); if (erreur) $('aide').textContent = erreur; return; }
    $('atelier').close();
    montrer(p);
    cadrer(p);
  }

  return {
    ajouter, modifier,
    choixEnCours: () => attente !== null,
    demarrer(c) {
      carte = c;
      carte.createPane('plaques').style.zIndex = 300;
      carte.getPane('plaques').style.pointerEvents = 'none';
      carte.on('click', e => setTimeout(() => attente?.(versMonde(e.latlng))));
      $('consigne').lastElementChild.onclick = () => attente?.(null);
      $('ajouter').onclick = () => ajouter();
      $('code').oninput = changerTerrain;
      $('fichier').onchange = e => lire(e.target.files[0]);
      $('atelier').ondragover = e => e.preventDefault();
      $('atelier').ondrop = e => { e.preventDefault(); if (!$('etape-fichier').hidden) lire(e.dataTransfer.files[0]); };
      $('fermer').onclick = () => $('atelier').close();
      // Fermé pour toucher la grande carte : le travail continue.
      $('atelier').onclose = () => { if (!attente) travail = null; };
      $('plus').onclick = () => zoomer(travail.zoom * 1.5);
      $('moins').onclick = () => zoomer(travail.zoom / 1.5);
      $('poser').onclick = poser;
      $('rogner').onclick = () => {
        if (travail.cadre) travail.cadre = null;
        else travail.rogne = !travail.rogne;
        rafraichir();
      };
      $('feuille').onclick = marquer;
      $('vue').addEventListener('wheel', e => {
        if (!e.ctrlKey && !e.metaKey) return;
        e.preventDefault();
        const r = $('vue').getBoundingClientRect();
        zoomer(travail.zoom * Math.exp(-e.deltaY / 200), [e.clientX - r.left, e.clientY - r.top]);
      }, { passive: false });
      let depart = null;
      $('feuille').onpointerdown = e => {
        if (!travail.rogne) return;
        depart = dansImage(e);
        $('feuille').setPointerCapture(e.pointerId);
      };
      $('feuille').onpointermove = e => {
        if (!depart) return;
        const p = dansImage(e), { width, height } = travail.image, borne = (v, m) => Math.max(0, Math.min(m, v));
        travail.cadre = [borne(Math.min(p[0], depart[0]), width), borne(Math.min(p[1], depart[1]), height), borne(Math.max(p[0], depart[0]), width), borne(Math.max(p[1], depart[1]), height)];
        rafraichir();
      };
      $('feuille').onpointerup = $('feuille').onpointercancel = () => {
        if (!depart) return;
        depart = null;
        const k = travail.cadre;
        if (k && (k[2] - k[0] < 50 || k[3] - k[1] < 50)) travail.cadre = null;
        // Le clic qui suit ne doit pas poser de repère.
        setTimeout(() => { if (travail) { travail.rogne = false; rafraichir(); } });
      };
      $('annuler-code').onclick = () => $('acces').close();
      actualiser();
      setInterval(() => { if (!document.hidden) actualiser(); }, 20_000);
      document.addEventListener('visibilitychange', () => { if (!document.hidden) actualiser(); });
    },
  };
})();
