'use strict';
// Plan de vol du groupe : chacun peut le modifier, tout le monde voit le même.
const Plan = (() => {
  const POINTS_MAX = 100, ANNEE_DECLINAISON = 2020, DERIVE_PAR_AN = .17;
  let carte = null, points = [], vitesse = 110, rev = 0, edition = false, modifie = false, envoi = null, dessin = null;

  const rad = d => d * Math.PI / 180;
  const duree = h => { const m = Math.round(h * 60); return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')}`; };
  const milles = (a, b) => L.latLng(a).distanceTo(b) / MILLE;
  const nombre = (v, n = 1) => v.toLocaleString('fr-FR', { maximumFractionDigits: v < 100 ? n : 0 });
  function declinaison(lat, lng) {
    let d = Infinity, v = 0;
    for (const a of Aero.donnees()?.aerodromes ?? []) {
      const e = Math.hypot(a.lat - lat, (a.lng - lng) * Math.cos(rad(lat)));
      if (e < d) { d = e; v = a.declinaison; }
    }
    return v + (new Date().getFullYear() - ANNEE_DECLINAISON) * DERIVE_PAR_AN;
  }
  function cap(a, b) {
    const d = rad(b.lng - a.lng), y = Math.sin(d) * Math.cos(rad(b.lat));
    const x = Math.cos(rad(a.lat)) * Math.sin(rad(b.lat)) - Math.sin(rad(a.lat)) * Math.cos(rad(b.lat)) * Math.cos(d);
    const vrai = Math.atan2(y, x) * 180 / Math.PI - declinaison((a.lat + b.lat) / 2, (a.lng + b.lng) / 2);
    return String(Math.round((vrai + 720) % 360) || 360).padStart(3, '0');
  }

  // ---- Points ----
  /// Accroche l'aérodrome, le point VFR ou la balise sous le doigt.
  function accrocher(position, sauf = -1) {
    const ici = carte.latLngToContainerPoint(position), d = Aero.donnees();
    let mieux = null, ecart = 22;
    const voir = (o, nom) => {
      const e = carte.latLngToContainerPoint([o.lat, o.lng]).distanceTo(ici);
      if (e < ecart) { ecart = e; mieux = { lat: o.lat, lng: o.lng, nom }; }
    };
    const zone = carte.getBounds().pad(.05), z = carte.getZoom();
    for (const a of d?.aerodromes ?? []) if (zone.contains(a)) voir(a, a.code);
    if (z >= 8) for (const p of d?.points ?? []) if (zone.contains(p) && (p.genre === 'VFR' ? z >= 10 : p.freq || document.body.dataset.aero === 'IFR')) voir(p, p.nom);
    if (mieux) return mieux;
    const pris = new Set(points.filter((_, i) => i !== sauf).map(p => p.nom));
    let n = 1;
    while (pris.has(`Point ${n}`)) n++;
    return { lat: position.lat, lng: position.lng, nom: `Point ${n}` };
  }
  const meme = (a, b) => a && b && Math.abs(a.lat - b.lat) < 1e-5 && Math.abs(a.lng - b.lng) < 1e-5;
  function inserer(i, p) {
    if (points.length >= POINTS_MAX) return dire(`Le plan est limité à ${POINTS_MAX} points.`);
    if (meme(points[i - 1], p) || meme(points[i], p)) return;
    points.splice(i, 0, p);
    changer();
  }
  function changer() {
    modifie = true;
    afficher();
    clearTimeout(envoi);
    envoi = setTimeout(enregistrer, 700);
  }
  const dire = texte => { $('etat-plan').textContent = texte; };
  let enCours = false;
  async function enregistrer() {
    if (enCours) return;
    enCours = true;
    modifie = false;
    const corps = [vitesse, ...points.map(p => `${p.lat.toFixed(6)} ${p.lng.toFixed(6)} ${p.nom}`)].join('\n');
    try {
      const r = await Superposition.modifier('plan', { method: 'POST', body: corps });
      if (r) { rev = r.rev; dire(''); } else { modifie = true; dire('Plan non partagé : le code de la carte est nécessaire.'); }
    } catch {
      modifie = true;
      dire('Plan non partagé : serveur injoignable.');
      envoi = setTimeout(enregistrer, 10_000);
      return;
    } finally { enCours = false; }
    // Modifié pendant l'envoi : on renvoie la dernière version.
    if (modifie && !$('etat-plan').textContent) envoi = setTimeout(enregistrer, 300);
  }
  async function recevoir() {
    if (modifie || enCours || saisie) return;
    try {
      const d = await lire('plan.json');
      if (modifie || enCours || saisie || d.rev === rev) return;
      rev = d.rev;
      vitesse = d.v;
      points = d.points.map(([lat, lng, nom]) => ({ lat, lng, nom }));
      if (points.length) preparer();
      afficher();
    } catch { /* l'état du serveur est déjà affiché */ }
  }
  let saisie = false;

  // ---- Affichage ----
  function afficher() {
    dessiner();
    $('nombre-points').textContent = points.length || '';
    if (document.activeElement !== $('vitesse')) $('vitesse').value = vitesse;
    let total = 0;
    const d = Aero.donnees(), voies = d && points.length > 1 ? Route.voies(d, points) : [];
    $('points').replaceChildren(...points.map((p, i) => {
      const li = document.createElement('li');
      if (i) {
        const a = points[i - 1], nm = milles(a, p), branche = document.createElement('p');
        total += nm;
        branche.className = 'branche';
        branche.innerHTML = '<b></b><span></span><span></span><span></span>';
        [branche.children[0].textContent, branche.children[1].textContent, branche.children[2].textContent, branche.children[3].textContent] = [d ? `${cap(a, p)}°` : '…', `${nombre(nm)} NM`, duree(nm / vitesse), voies[i - 1] ?? ''];
        li.append(branche);
      }
      const ligne = document.createElement('div'), nom = document.createElement('button'), x = document.createElement('button');
      nom.type = x.type = 'button';
      nom.className = 'nom-plaque';
      nom.textContent = p.nom;
      nom.title = 'Aller à ce point';
      nom.onclick = () => { suivi = null; afficherChoix(); carte.setView(p, Math.max(carte.getZoom(), 11)); };
      x.className = 'retirer';
      x.textContent = '✕';
      x.setAttribute('aria-label', `Retirer ${p.nom}`);
      x.onclick = () => { points.splice(points.indexOf(p), 1); changer(); };
      ligne.append(nom, x);
      li.append(ligne);
      // Les deux bouts du vol affichent leur météo.
      const temps = (i === 0 || i === points.length - 1) && Meteo.resume(p.nom);
      if (temps) { const t = document.createElement('p'); t.className = 'temps'; t.textContent = temps; li.append(t); }
      return li;
    }));
    $('total').hidden = points.length < 2;
    $('total').textContent = `Total : ${nombre(total)} NM, ${duree(total / vitesse)} sans vent`;
    $('outils-plan').hidden = !points.length;
    // Le texte d'une route n'a d'intérêt qu'en IFR, entre des points publiés.
    const ifr = d && points.length > 2 && points.every(p => /^[A-Z0-9]{2,5}$/.test(p.nom));
    $('texte-route').hidden = !ifr;
    $('texte-route').textContent = ifr ? Route.texte(d, points) : '';
    $('mcdu').hidden = points.length < 2 || !terrain(points[0]) || !terrain(points.at(-1));
    $('aide-plan').hidden = points.length > 0 || edition;
  }
  const terrain = p => /^[A-Z]{4}$/.test(p.nom);

  /// Met une route calculée à la place du plan du groupe. Renvoie faux si l'utilisateur renonce.
  function remplacer(route, kt) {
    const pareil = route.length === points.length && route.every((p, i) => p.nom === points[i].nom);
    if (!pareil && points.length && !confirm('Remplacer le plan de vol du groupe ?')) return false;
    points = route.slice(0, POINTS_MAX).map(({ lat, lng, nom }) => ({ lat, lng, nom }));
    vitesse = Math.min(900, Math.max(20, Math.round(kt)));
    changer();
    voir();
    return true;
  }

  // ---- Envoi aux simulateurs ----
  let envoye = 0;
  const etatEnvoi = texte => { for (const e of document.querySelectorAll('.etat-envoi')) e.textContent = texte; };
  /// `choix` : lignes « SID ORBI5R », « DEPRWY 33 »… venues du dossier de vol.
  async function envoyer(route, choix, bouton) {
    bouton.disabled = true;
    try {
      const corps = [...route.map(p => `${p.lat.toFixed(4)} ${p.lng.toFixed(4)} ${p.nom}`), ...choix].join('\n');
      const r = await Superposition.modifier('envoi', { method: 'POST', body: corps });
      if (r) { envoye = r.numero; montrer(r); } else etatEnvoi('Plan non envoyé : le code de la carte est nécessaire.');
    } catch (e) {
      etatEnvoi(e.message === '413' ? 'Plan trop long pour être envoyé : retirez des points.' : 'Plan non envoyé : serveur injoignable.');
    } finally { bouton.disabled = false; }
  }
  async function suivreEnvoi() {
    if (!envoye) return;
    try { const r = await lire('envoi.json'); if (envoye) montrer(r); } catch { /* l'état du serveur est déjà affiché */ }
  }
  function montrer({ numero, simulateurs }) {
    const listes = document.querySelectorAll('.envois');
    if (numero !== envoye) {
      envoye = 0;
      for (const l of listes) l.replaceChildren();
      return etatEnvoi(numero ? "Un autre plan vient d'être envoyé par le groupe." : '');
    }
    const recu = motif => simulateurs.some(s => motif.test(s.bilan)), aide = [];
    if (recu(/VE enregistré/)) aide.push('X-Plane : au MCDU, page INIT, tapez le départ et l’arrivée dans FROM/TO, puis choisissez la route.');
    if (recu(/\.pln enregistré/)) aide.push('MSFS 2024 : sur la tablette de vol (EFB), page Route, choisissez Load from PC, ouvrez le fichier, puis Send to Avionics et Send to ATC.');
    etatEnvoi(aide.join('\n') || (simulateurs.length ? 'Envoi en cours…' : "Plan prêt. Il partira dès qu'un simulateur sera en vol avec Vol ensemble à jour."));
    for (const l of listes) l.replaceChildren(...simulateurs.map(s => {
      const li = document.createElement('li'), nom = document.createElement('b');
      nom.textContent = s.nom;
      li.append(nom, ` ${s.bilan || 'Envoi en cours…'}`);
      return li;
    }));
  }

  function dessiner() {
    dessin.clearLayers();
    if (points.length > 1) {
      L.polyline(points, { color: '#fff', weight: 7, opacity: .85, interactive: false }).addTo(dessin);
      L.polyline(points, { color: '#c800a1', weight: 3.5, interactive: false }).addTo(dessin);
    }
    points.forEach((p, i) => {
      const m = L.marker(p, { draggable: edition, interactive: edition, keyboard: false, icon: L.divIcon({ className: 'etape', iconSize: [18, 18] }), alt: p.nom }).addTo(dessin);
      const nom = document.createElement('span');
      nom.textContent = p.nom;
      m.bindTooltip(nom, { permanent: true, direction: 'top', offset: [0, -8], className: 'etiquette' });
      deplacer(m, position => { points[i] = accrocher(position, i); changer(); });
      if (!edition || i === 0) return;
      // Tirer le milieu d'une branche ajoute un point.
      const a = carte.project(points[i - 1], 12), b = carte.project(p, 12);
      const milieu = L.marker(carte.unproject(a.add(b).divideBy(2), 12), { draggable: true, keyboard: false, title: 'Tirez pour ajouter un point', icon: L.divIcon({ className: 'milieu', iconSize: [16, 16] }) }).addTo(dessin);
      deplacer(milieu, position => inserer(i, accrocher(position)));
    });
  }
  function deplacer(marque, fini) {
    marque.on('dragstart', () => { saisie = true; });
    marque.on('dragend', () => { saisie = false; fini(marque.getLatLng()); afficher(); });
  }
  let preparation = null;
  /// Les données du SIA servent à accrocher les points et à calculer les caps magnétiques.
  function preparer() {
    Meteo.charger().then(afficher, () => {});
    return preparation ??= Aero.charger().then(d => {
      $('noms').replaceChildren(...d.aerodromes.map(a => new Option(a.nom, a.code)), ...d.points.filter(p => p.genre === 'VFR' || p.freq).map(p => new Option(p.texte || p.genre, p.nom)));
      if (!$('codes').children.length) $('codes').append(...d.aerodromes.map(a => new Option(a.nom, a.code)));
      afficher();
    }).catch(() => { preparation = null; });
  }
  function editer(oui) {
    edition = oui;
    $('tracer').setAttribute('aria-pressed', oui);
    $('tracer').textContent = oui ? 'Terminer' : 'Tracer sur la carte';
    carte.getContainer().classList.toggle('trace', oui);
    $('aide-trace').hidden = !oui;
    if (oui) { carte.closePopup(); preparer(); }
    afficher();
  }
  async function chercher(e) {
    e.preventDefault();
    const texte = $('recherche').value.trim().toUpperCase();
    if (!texte) return;
    await preparer();
    const d = Aero.donnees(), p = d && trouver(d, texte, points.at(-1), true);
    if (!p && d && /\s/.test(texte)) return lireRoute(d, texte);
    if (!p) return dire(`« ${$('recherche').value.trim()} » est introuvable.`);
    dire('');
    $('recherche').value = '';
    inserer(points.length, p);
    voir();
  }
  function trouver(d, texte, dernier, parNom) {
    const a = d.aerodromes.find(a => a.code === texte) ?? (parNom ? d.aerodromes.find(a => a.nom.toUpperCase().includes(texte)) : null);
    if (a) return { lat: a.lat, lng: a.lng, nom: a.code };
    // Plusieurs balises portent parfois le même nom : on prend la plus proche du dernier point.
    const pres = L.latLng(dernier ?? carte.getCenter());
    const p = d.points.filter(p => p.nom.toUpperCase() === texte).sort((a, b) => pres.distanceTo(a) - pres.distanceTo(b))[0];
    return p && { lat: p.lat, lng: p.lng, nom: p.nom };
  }
  /// Route collée en entier, par exemple « LFMP KELAM UM731 ETAMO LFMT ».
  function lireRoute(d, texte) {
    const mots = texte.split(/\s+/).map(m => m.split('/')[0]).filter(m => m && m !== 'DCT' && !/^[NKM]\d{3,4}[FASM]\d{3,4}$/.test(m)), ajout = [], absents = [];
    mots.forEach((m, i) => {
      const dernier = ajout.at(-1) ?? points.at(-1);
      if (dernier && Route.estVoie(d, m)) {
        const suite = mots[i + 1] && Route.suivre(d, dernier, m, mots[i + 1]);
        return suite ? ajout.push(...suite) : absents.push(m);
      }
      const p = trouver(d, m, dernier, false);
      if (!p) absents.push(m); else if (!meme(dernier, p) && dernier?.nom !== p.nom) ajout.push(p);
    });
    if (!ajout.length) return dire('Aucun point de cette route n’a été trouvé.');
    if (points.length + ajout.length > POINTS_MAX) return dire(`Le plan est limité à ${POINTS_MAX} points.`);
    $('recherche').value = '';
    points.push(...ajout);
    changer();
    dire(absents.length ? `Non trouvés ou hors de portée : ${absents.join(', ')}.` : '');
    voir();
  }
  function voir() {
    suivi = null;
    afficherChoix();
    if (points.length) carte.fitBounds(L.latLngBounds(points), { ...marges(), maxZoom: 12 });
  }

  return {
    enEdition: () => edition,
    ajouter: position => inserer(points.length, accrocher(position)),
    preparer, remplacer, envoyer, cap,
    points: () => points,
    demarrer(c) {
      carte = c;
      dessin = L.layerGroup().addTo(carte);
      carte.on('click', e => { if (edition && !Superposition.choixEnCours()) Plan.ajouter(e.latlng); });
      $('tracer').onclick = () => editer(!edition);
      $('ajout-point').onsubmit = chercher;
      $('envoyer').onclick = () => envoyer(points, [], $('envoyer'));
      setInterval(() => { if (!document.hidden) suivreEnvoi(); }, 2000);
      $('vitesse').onchange = () => {
        const v = Math.round(+$('vitesse').value);
        if (v >= 20 && v <= 900) { vitesse = v; changer(); } else $('vitesse').value = vitesse;
      };
      $('inverser').onclick = () => { points.reverse(); changer(); };
      $('voir-plan').onclick = voir;
      $('effacer').onclick = () => { if (confirm('Effacer le plan de vol pour tout le groupe ?')) { points = []; changer(); } };
      afficher();
      recevoir();
      setInterval(() => { if (!document.hidden) recevoir(); }, 3000);
    },
  };
})();
