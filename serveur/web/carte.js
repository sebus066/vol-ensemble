'use strict';
const $ = id => document.getElementById(id);
const COULEURS = ['#d21f6b', '#1d55d6', '#c75a00', '#0b7d6e', '#7a35c9', '#a31515', '#39700f', '#0d6f9e'];
const PIED = 0.3048, NOEUD = 1.943844, MILLE = 1852;
// Vus de dessus, nez vers le haut.
const AVIONS = {
  leger: 'M0-14c1.500 0 2.200 1.300 2.400 3l.3 4H14.500c.8 0 1.100.6 1 1.300l-.4 2.400c-.1.6-.5.900-1.100.900H2.300L1.500 8H5.200c.6 0 .8.4.8 1v1.600c0 .5-.3.800-.8.800H.8L0 13l-.8-1.600h-4.400c-.5 0-.8-.3-.8-.8V9c0-.6.2-1 .8-1h3.700l-.8-10.400H-14c-.6 0-1-.3-1.100-.9l-.4-2.400c-.1-.7.2-1.300 1-1.300h11.800l.3-4c.2-1.700.9-3 2.400-3z',
  ligne: 'M0-16c1.600 0 2.200 2.400 2.200 4.600v5.200L15.500 4v3L2.200 3v6.600l4.600 3.500v2.300L0 13.600l-6.800 1.800v-2.300l4.600-3.500V3L-15.500 7V4L-2.200-6.200v-5.200c0-2.200.6-4.600 2.200-4.600z',
};
const DE_LIGNE = /^(A[123]\d|B7|B3|MD|DC|E1|E2|E7|CRJ|BCS|F70|F100|C25|C5[56]|C6|C7|GL|CL|FA|LJ)/;

const carte = L.map('carte', { zoomControl: false, zoomSnap: 0.5 }).setView([46.6, 2.5], 6);
L.control.scale({ position: 'bottomright', imperial: false }).addTo(carte);
L.control.zoom({ position: 'bottomright', zoomInTitle: 'Agrandir', zoomOutTitle: 'Réduire' }).addTo(carte);
const tous = L.control({ position: 'bottomright' });
tous.onAdd = () => {
  const d = L.DomUtil.create('div', 'leaflet-bar');
  d.innerHTML = '<a href="#" id="tous" role="button" title="Voir tout le monde" aria-label="Voir tout le monde"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 8V4.500A1.500 1.500 0 0 1 4.500 3H8M16 3h3.500A1.500 1.500 0 0 1 21 4.500V8M21 16v3.500a1.500 1.500 0 0 1-1.500 1.500H16M8 21H4.500A1.500 1.500 0 0 1 3 19.500V16"/><circle cx="12" cy="12" r="3"/></svg></a>';
  L.DomEvent.disableClickPropagation(d);
  return d;
};
tous.addTo(carte);

// Le bandeau ouvre un volet à la fois. « Carte » ferme le volet.
const VOLETS = {
  pilotes: ['Pilotes', 'Touchez un pilote pour le suivre'],
  plan: ['Plan de vol', 'Partagé avec tout le groupe'],
  couches: ['Couches', 'Choisissez ce que la carte affiche'],
  aeroports: ["Cartes d'aéroport", 'Partagées avec tout le groupe'],
};
function ouvrirVolet(nom) {
  if (!VOLETS[nom]) nom = 'carte';
  for (const b of document.querySelectorAll('[data-onglet]')) b.setAttribute('aria-pressed', b.dataset.onglet === nom);
  for (const s of document.querySelectorAll('[data-volet]')) s.hidden = s.dataset.volet !== nom;
  $('volet').hidden = nom === 'carte';
  if (VOLETS[nom]) [$('titre-volet').textContent, $('sous-titre').textContent] = VOLETS[nom];
  $('volet').scrollTop = 0;
  if (nom === 'plan') Plan.preparer();
  try { localStorage.setItem('volet', nom); } catch {}
}
for (const b of document.querySelectorAll('[data-onglet]')) b.onclick = () => ouvrirVolet(b.getAttribute('aria-pressed') === 'true' ? 'carte' : b.dataset.onglet);
$('fermer-volet').onclick = () => ouvrirVolet('carte');
let volet = innerWidth < 900 ? 'carte' : 'pilotes';
try { volet = localStorage.getItem('volet') || volet; } catch {}
carte.attributionControl.setPrefix(false);

const FONDS = {
  Plan: L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', {
    maxZoom: 19, attribution: '© <a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a>',
  }),
  Relief: L.tileLayer('https://{s}.tile.opentopomap.org/{z}/{x}/{y}.png', {
    maxZoom: 19, maxNativeZoom: 17,
    attribution: '© <a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a>, SRTM, © <a href="https://opentopomap.org">OpenTopoMap</a>',
  }),
  Photo: L.tileLayer('https://data.geopf.fr/wmts?SERVICE=WMTS&REQUEST=GetTile&VERSION=1.0.0&LAYER=ORTHOIMAGERY.ORTHOPHOTOS&STYLE=normal&FORMAT=image/jpeg&TILEMATRIXSET=PM&TILEMATRIX={z}&TILEROW={y}&TILECOL={x}', {
    maxZoom: 19, attribution: '© <a href="https://geoservices.ign.fr">IGN</a>',
  }),
};
function choisirFond(nom) {
  for (const [n, fond] of Object.entries(FONDS)) n === nom ? fond.addTo(carte) : fond.remove();
  for (const b of $('fonds').children) b.setAttribute('aria-pressed', b.textContent === nom);
  try { localStorage.setItem('fond', nom); } catch {}
}
for (const nom of Object.keys(FONDS)) {
  const b = document.createElement('button');
  b.type = 'button';
  b.textContent = nom;
  if (nom === 'Photo') b.title = 'Photo aérienne, détaillée en France';
  b.onclick = () => choisirFond(nom);
  $('fonds').append(b);
}
let fond = 'Plan';
try { fond = localStorage.getItem('fond') || fond; } catch {}
choisirFond(FONDS[fond] ? fond : 'Plan');

// Le fond s'efface plus ou moins selon la carte aéronautique : chacune garde son réglage.
const couches = { fond: { '': 100, VFR: 60, IFR: 40 }, aero: { VFR: 100, IFR: 100 } };
try {
  const garde = JSON.parse(localStorage.getItem('couches')) ?? {};
  for (const c in couches) Object.assign(couches[c], garde[c]);
} catch {}
carte.createPane('aero').style.zIndex = 250;
function reglerCouches() {
  const mode = document.body.dataset.aero ?? '';
  $('reglage-aero').hidden = !mode;
  for (const [c, pane] of [['fond', 'tilePane'], ['aero', 'aero']]) {
    const curseur = $('opacite-' + c), v = couches[c][mode] ?? 100;
    curseur.value = v;
    curseur.nextElementSibling.textContent = `${v} %`;
    carte.getPane(pane).style.opacity = v / 100;
  }
  // Un fond effacé perd aussi ses couleurs, pour laisser lire la carte aéronautique.
  carte.getPane('tilePane').style.filter = $('opacite-fond').value < 100 ? `saturate(${$('opacite-fond').value}%)` : '';
}
for (const c in couches) {
  $('opacite-' + c).oninput = e => { couches[c][document.body.dataset.aero ?? ''] = +e.target.value; reglerCouches(); };
  $('opacite-' + c).onchange = () => { try { localStorage.setItem('couches', JSON.stringify(couches)); } catch {} };
}

const AERO = { 'Sans aéro': null, VFR: 'VFR', IFR: 'IFR' };
async function choisirAero(nom) {
  for (const b of $('aero').children) b.setAttribute('aria-pressed', b.textContent === nom);
  document.body.dataset.aero = AERO[nom] ?? '';
  reglerCouches();
  try { localStorage.setItem('aero', nom); } catch {}
  try {
    await Aero.choisir(carte, AERO[nom]);
  } catch {
    choisirAero('Sans aéro');
  }
}
for (const nom of Object.keys(AERO)) {
  const b = document.createElement('button');
  b.type = 'button';
  b.textContent = nom;
  if (AERO[nom]) b.title = `Carte ${nom} de la France et de l'Espagne. Touchez la carte pour lire les détails.`;
  b.onclick = () => choisirAero(nom);
  $('aero').append(b);
}
let aero = 'Sans aéro';
try { aero = localStorage.getItem('aero') || aero; } catch {}
choisirAero(nomConnu(aero));
function nomConnu(nom) { return nom in AERO ? nom : 'Sans aéro'; }

Superposition.demarrer(carte);

const avions = new Map();
let suivi = null, cadre = false;
Meteo.demarrer(carte);
Plan.demarrer(carte);
Dossier.demarrer();
ouvrirVolet(volet);

/// Le volet cache une partie de la carte : on cadre dans ce qui reste.
function marges() {
  const v = $('volet').getBoundingClientRect(), ouvert = !$('volet').hidden;
  return innerWidth < 900
    ? { paddingTopLeft: [50, 60], paddingBottomRight: [70, (ouvert ? v.height : 0) + 40] }
    : { paddingTopLeft: [ouvert ? v.right + 50 : 60, 60], paddingBottomRight: [90, 60] };
}
function voirTous() {
  suivi = null;
  if (avions.size) carte.fitBounds(L.latLngBounds([...avions.values()].map(a => a.position)), { ...marges(), maxZoom: 14 });
  afficherChoix();
}
function suivre(id) {
  suivi = suivi === id ? null : id;
  if (suivi !== null) carte.setZoom(Math.max(carte.getZoom(), 12), { animate: false });
  afficherChoix();
}
function afficherChoix() {
  for (const [id, a] of avions) {
    a.ligne.setAttribute('aria-pressed', id === suivi);
    a.champs.suivi.textContent = id === suivi ? 'Suivi' : '';
  }
}
$('tous').onclick = e => { e.preventDefault(); voirTous(); };
carte.on('dragstart', () => { suivi = null; afficherChoix(); });

function creer(d) {
  const couleur = COULEURS[(d.id - 1) % COULEURS.length];
  const ligneAir = DE_LIGNE.test(d.type);
  const taille = ligneAir ? 44 : 36;
  const marque = L.marker([d.lat, d.lon], {
    icon: L.divIcon({
      className: 'avion', iconSize: [taille, taille],
      html: `<svg viewBox="-18 -18 36 36"><path fill="${couleur}" d="${AVIONS[ligneAir ? 'ligne' : 'leger']}"/></svg>`,
    }),
    alt: d.nom, keyboard: false,
  }).addTo(carte);
  const etiquette = document.createElement('span');
  etiquette.textContent = d.nom;
  marque.bindTooltip(etiquette, { permanent: true, direction: 'right', offset: [taille / 2, 0], className: 'etiquette' });
  marque.on('click', () => suivre(d.id));

  const li = document.createElement('li'), ligne = document.createElement('button');
  ligne.type = 'button';
  ligne.className = 'pilote';
  ligne.title = 'Suivre cet avion sur la carte';
  ligne.innerHTML = '<div class="nom"><i></i><b></b><span></span><em></em></div><div class="mesures"><div><small>Altitude</small><span></span></div><div><small>Vitesse</small><span></span></div><div><small>Cap</small><span></span></div></div>';
  ligne.querySelector('i').style.background = couleur;
  ligne.onclick = () => suivre(d.id);
  li.append(ligne);
  $('pilotes').append(li);
  const [altitude, vitesse, cap] = ligne.querySelectorAll('.mesures span');
  return {
    marque, ligne, li, position: L.latLng(d.lat, d.lon), ecart: [0, 0], recu: performance.now(), d,
    trace: L.polyline([], { color: couleur, weight: 3, opacity: .75, interactive: false }).addTo(carte),
    // Relie le dernier point connu à l'avion.
    fil: L.polyline([], { color: couleur, weight: 3, opacity: .75, interactive: false }).addTo(carte), dernier: null,
    svg: marque.getElement().querySelector('svg'),
    champs: { nom: ligne.querySelector('b'), type: ligne.querySelector('.nom span'), suivi: ligne.querySelector('em'), altitude, vitesse, cap },
  };
}

function estimer(a, t) {
  const s = Math.min((t - a.recu) / 1000 + a.d.age, 6);
  return [a.d.lat + a.d.vn * s / 111320, a.d.lon + a.d.ve * s / (111320 * Math.max(.01, Math.cos(a.d.lat * Math.PI / 180)))];
}

function actualiser(liste) {
  const t = performance.now();
  for (const [id, a] of avions) {
    if (liste.some(d => d.id === id)) continue;
    a.marque.remove(); a.trace.remove(); a.fil.remove(); a.li.remove();
    avions.delete(id);
    if (suivi === id) suivi = null;
  }
  let nouveau = false;
  for (const d of liste) {
    let a = avions.get(d.id);
    if (!a) { a = creer(d); avions.set(d.id, a); nouveau = true; }
    a.d = d;
    a.recu = t;
    // L'écart entre la position affichée et la nouvelle est effacé en douceur.
    const [lat, lon] = estimer(a, t);
    const e = [a.position.lat - lat, a.position.lng - lon];
    a.ecart = Math.hypot(...e) < .02 ? e : [0, 0];
    const kt = Math.hypot(d.vn, d.ve) * NOEUD, montee = d.vh / PIED * 60;
    a.champs.nom.textContent = d.nom || 'Sans nom';
    a.champs.type.textContent = d.type;
    a.champs.altitude.textContent = Math.round(d.alt / PIED).toLocaleString('fr-FR') + ' ft' + (d.sol || Math.abs(montee) < 200 ? '' : montee > 0 ? ' ↑' : ' ↓');
    a.champs.vitesse.textContent = d.sol && kt < 2 ? 'Au sol' : Math.round(kt) + ' kt';
    a.champs.cap.textContent = String(Math.round(d.cap) % 360).padStart(3, '0') + '°';
  }
  if (nouveau) { chargerTraces(); afficherChoix(); }
  if (liste.length && !cadre) { cadre = true; voirTous(); }
  $('etat').classList.remove('panne');
  $('nombre-pilotes').textContent = liste.length || '';
  $('vide').hidden = liste.length > 0;
  $('etat').textContent = liste.length === 0 ? 'Personne en vol pour le moment' : liste.length === 1 ? '1 pilote connecté' : liste.length + ' pilotes connectés';
  const deux = [...avions.values()];
  $('distance').hidden = deux.length !== 2;
  if (deux.length === 2) {
    const m = deux[0].position.distanceTo(deux[1].position), ft = Math.round(Math.abs(deux[0].d.alt - deux[1].d.alt) / PIED);
    const loin = m < 1000 ? Math.round(m) + ' m' : (m / MILLE).toLocaleString('fr-FR', { maximumFractionDigits: 1 }) + ' NM';
    $('distance').textContent = `Entre vous : ${loin}, ${ft.toLocaleString('fr-FR')} ft d'écart`;
  }
}

async function lire(nom) {
  const r = await fetch(nom, { cache: 'no-store', signal: AbortSignal.timeout(5000) });
  if (!r.ok) throw new Error(r.status);
  return r.json();
}
async function chargerTraces() {
  try {
    for (const { id, points } of await lire('traces.json')) {
      const a = avions.get(id);
      if (!a) continue;
      a.trace.setLatLngs(points);
      a.dernier = points.at(-1);
    }
  } catch {}
}
async function boucle() {
  if (!document.hidden) {
    try {
      actualiser(await lire('avions.json'));
    } catch {
      $('etat').classList.add('panne');
      $('etat').textContent = 'Serveur injoignable, nouvel essai…';
    }
  }
  setTimeout(boucle, 1000);
}
new ResizeObserver(() => document.body.style.setProperty('--volet', $('volet').offsetHeight + 'px')).observe($('volet'));
boucle();
setInterval(() => { if (!document.hidden && avions.size) chargerTraces(); }, 5000);

let avant = performance.now();
function image(t) {
  const reste = Math.exp(-(t - avant) / 400);
  avant = t;
  for (const [id, a] of avions) {
    a.ecart = a.ecart.map(e => e * reste);
    const [lat, lon] = estimer(a, t);
    a.position = L.latLng(lat + a.ecart[0], lon + a.ecart[1]);
    a.marque.setLatLng(a.position);
    if (a.dernier) a.fil.setLatLngs([a.dernier, a.position]);
    a.svg.style.transform = `rotate(${a.d.cap}deg)`;
    if (id === suivi) {
      const { paddingTopLeft: p, paddingBottomRight: q } = marges();
      const centre = carte.project(a.position).subtract([(p[0] - q[0]) / 2, (p[1] - q[1]) / 2]);
      carte.setView(carte.unproject(centre), carte.getZoom(), { animate: false });
    }
  }
  requestAnimationFrame(image);
}
requestAnimationFrame(image);
