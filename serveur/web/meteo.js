'use strict';
// Météo des aérodromes : METAR et TAF relayés par le serveur depuis aviationweather.gov.
const Meteo = (() => {
  const ETATS = {
    VFR: ['#2f8a3e', 'Bonnes conditions à vue'], MVFR: ['#1d6fd6', 'Conditions à vue médiocres'],
    IFR: ['#c4161c', 'Conditions aux instruments'], LIFR: ['#a3159a', 'Très mauvaises conditions'],
  };
  const NUAGES = { FEW: 'peu', SCT: 'épars', BKN: 'fragmentés', OVC: 'couvert', OVX: 'ciel invisible' };
  const stations = new Map(), marques = L.layerGroup();
  let carte = null, affichee = false, recu = 0, attente = null;

  const rad = d => d * Math.PI / 180;
  function vent(m) {
    if (m.wspd == null) return 'Vent inconnu';
    if (!m.wspd) return 'Vent calme';
    return `Vent ${m.wdir === 'VRB' || m.wdir == null ? 'variable' : `${String(m.wdir).padStart(3, '0')}°`}, ${m.wspd} kt${m.wgst ? `, rafales ${m.wgst} kt` : ''}`;
  }
  function visibilite(m) {
    if (/\bCAVOK\b/.test(m.rawOb)) return 'Visibilité 10 km ou plus';
    const v = /(?:KT|MPS)(?: \d{3}V\d{3})? (\d{4})(?:NDV)?\b/.exec(m.rawOb)?.[1];
    return v && (v === '9999' ? 'Visibilité 10 km ou plus' : `Visibilité ${v < 5000 ? +v + ' m' : v / 1000 + ' km'}`);
  }
  function nuages(m) {
    if (/\b(CAVOK|NSC|SKC|CLR|NCD)\b/.test(m.rawOb)) return 'Pas de nuage gênant';
    const l = (m.clouds ?? []).filter(n => NUAGES[n.cover]).map(n => NUAGES[n.cover] + (n.base == null ? '' : ` ${n.base.toLocaleString('fr-FR')} ft`));
    return l.length && `Nuages : ${l.join(', ')}`;
  }
  /// Le bout de piste le plus face au vent. Les pistes et le vent des METAR sont donnés par rapport au nord vrai.
  function piste(m, terrain) {
    const p = face(m, terrain);
    return p && `Piste face au vent : ${p.nom} (${Math.round(p.face)} kt de face, ${Math.round(p.travers)} kt de travers)`;
  }
  function face(m, terrain) {
    if (!terrain || !m.wspd || typeof m.wdir !== 'number') return null;
    let mieux = null;
    for (const [nom, , , la1, lo1, la2, lo2] of terrain.pistes) {
      if (la1 == null || la2 == null) continue;
      const cap = Math.atan2((lo2 - lo1) * Math.cos(rad(la1)), la2 - la1), bouts = nom.split('/');
      for (const i of [0, 1]) {
        const ecart = rad(m.wdir) - cap - i * Math.PI, face = m.wspd * Math.cos(ecart);
        if (!mieux || face > mieux.face + .5) mieux = { nom: bouts[i], face, travers: Math.abs(m.wspd * Math.sin(ecart)) };
      }
    }
    return mieux;
  }
  function age(m) {
    const min = Math.max(0, Math.round(Date.now() / 60000 - m.obsTime / 60));
    return min < 90 ? `Relevé il y a ${min} min` : `Relevé ancien : ${Math.round(min / 60)} h`;
  }
  /// Les lignes à lire pour un aérodrome, ou la station la plus proche s'il n'en a pas.
  function lire(code, position) {
    let s = stations.get(code), titre = `Météo ${code}`;
    if (!s && position) {
      let d = 60_000;
      for (const t of stations.values()) {
        const e = L.latLng(t.m.lat, t.m.lon).distanceTo(position);
        if (e < d) { d = e; s = t; }
      }
      if (s) titre = `Météo la plus proche : ${s.m.icaoId}, à ${Math.round(d / 1000)} km`;
    }
    if (!s) return null;
    const { m, taf } = s, terrain = Aero.terrain(m.icaoId);
    return [titre, ETATS[m.fltCat]?.[1], vent(m), piste(m, terrain), visibilite(m), nuages(m),
      [m.temp != null && `${Math.round(m.temp)} °C`, m.altim != null && `QNH ${Math.round(m.altim)}`].filter(Boolean).join(', '),
      age(m), m.rawOb, taf && taf.replace(/ (?=(BECMG|TEMPO|PROB\d\d|FM\d{6})\b)/g, '\n')].filter(Boolean);
  }

  async function prendre(nom) {
    const r = await fetch(nom, { cache: 'no-store', signal: AbortSignal.timeout(50_000) });
    if (!r.ok) throw new Error(r.status);
    return r;
  }
  /// Garde la météo à jour, sans la redemander plus d'une fois toutes les cinq minutes.
  function charger() {
    if (Date.now() - recu < 300_000) return Promise.resolve();
    return attente ??= (async () => {
      try {
        const [metars, tafs] = await Promise.all([prendre('metar.json').then(r => r.json()), prendre('taf.txt').then(r => r.text()).catch(() => '')]);
        const prevus = new Map(tafs.split(/\n(?=TAF\b)/).map(t => [/^TAF(?: (?:AMD|COR))* ([A-Z]{4})/.exec(t)?.[1], t.replace(/\s+/g, ' ').trim()]));
        stations.clear();
        for (const m of metars) if (typeof m.lat === 'number' && typeof m.lon === 'number') stations.set(m.icaoId, { m, taf: prevus.get(m.icaoId) });
        recu = Date.now();
        dessiner();
      } finally { attente = null; }
    })();
  }
  function dessiner() {
    marques.clearLayers();
    for (const { m } of stations.values()) {
      const oriente = m.wspd && typeof m.wdir === 'number', boite = document.createElement('div');
      boite.innerHTML = `<svg viewBox="-20 -20 40 40"><g transform="rotate(${oriente ? m.wdir : 0})">${oriente ? '<path d="M0-19V-8M-4-12l4 5 4-5"/>' : ''}</g><circle r="6.500"/></svg><span></span>`;
      boite.style.setProperty('--etat', ETATS[m.fltCat]?.[0] ?? '#66707a');
      boite.lastChild.textContent = m.wspd ? `${m.wspd}${m.wgst ? `G${m.wgst}` : ''} kt` : 'calme';
      const marque = L.marker([m.lat, m.lon], { pane: 'meteo', alt: `Météo ${m.icaoId}`, title: m.icaoId, icon: L.divIcon({ className: 'station', iconSize: [40, 40], html: boite }) });
      marque.on('click', async () => {
        if (Plan.enEdition()) return Plan.ajouter(marque.getLatLng());
        await Aero.charger().catch(() => {});
        Notam.fermer();
        Aero.ouvrirFiche(marque.getLatLng(), [lire(m.icaoId)], Aero.terrain(m.icaoId));
      });
      marques.addLayer(marque);
    }
  }
  function afficher(oui) {
    affichee = oui;
    for (const b of $('meteo').children) b.setAttribute('aria-pressed', (b.dataset.oui === '1') === oui);
    try { localStorage.setItem('meteo', oui); } catch {}
    oui ? marques.addTo(carte) : marques.remove();
    $('etat-meteo').textContent = oui && !stations.size ? 'Chargement de la météo…' : '';
    if (oui) charger().then(() => { $('etat-meteo').textContent = ''; }, () => { $('etat-meteo').textContent = 'Météo indisponible. Nouvel essai dans une minute.'; });
  }
  return {
    charger, lire,
    /// Direction et force du vent au sol, si elles sont connues.
    vent(code) { const m = stations.get(code)?.m; return m?.wspd && typeof m.wdir === 'number' ? { de: m.wdir, kt: m.wspd } : null; },
    resume(code) { const m = stations.get(code)?.m; return m && `${vent(m)}${m.altim != null ? `, QNH ${Math.round(m.altim)}` : ''}`; },
    demarrer(c) {
      carte = c;
      carte.createPane('meteo').style.zIndex = 450;
      const grossir = () => carte.getContainer().classList.toggle('loin', carte.getZoom() < 8);
      carte.on('zoomend', grossir);
      grossir();
      for (const b of $('meteo').children) b.onclick = () => afficher(b.dataset.oui === '1');
      let oui = false;
      try { oui = localStorage.getItem('meteo') === 'true'; } catch {}
      afficher(oui);
      setInterval(() => { if (affichee && !document.hidden) afficher(true); }, 60_000);
    },
  };
})();
