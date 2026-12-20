'use strict';
// Routes IFR : le plus court chemin par les voies aériennes, dans le sens autorisé et au niveau choisi.
const Route = (() => {
  const VOISIN_NM = 3, PROCHE_NM = 8, TERRAIN_NM = 70, LOIN_NM = 150, DIRECT_NM = 120, LIEN_NM = 70;
  const rad = d => d * Math.PI / 180;
  const milles = (a, b) => 3440.065 * 2 * Math.asin(Math.min(1, Math.sqrt(Math.sin(rad(b.lat - a.lat) / 2) ** 2 + Math.cos(rad(a.lat)) * Math.cos(rad(b.lat)) * Math.sin(rad(b.lng - a.lng) / 2) ** 2)));
  const vers = (a, b) => (Math.atan2((b.lng - a.lng) * Math.cos(rad((a.lat + b.lat) / 2)), b.lat - a.lat) * 180 / Math.PI + 360) % 360;
  /// « FL 195 » ou « 9500 ft AMSL », en centaines de pieds.
  const niveau = t => { const n = parseFloat(t.replace(/[^\d.]/g, '')); return /UNL/.test(t) ? 999 : !n ? 0 : /FL/.test(t) ? n : n / 100; };

  let reseau = null;
  /// Points des voies aériennes et tronçons qui en partent. La frontière est au même endroit des deux côtés.
  function construire(d) {
    if (reseau) return reseau;
    const noeuds = [], parNom = new Map();
    const noeud = (nom, lat, lng) => {
      const memes = parNom.get(nom) ?? [], deja = memes.find(n => milles(n, { lat, lng }) < VOISIN_NM);
      if (deja) return deja;
      const n = { nom, lat, lng, sorties: [] };
      parNom.set(nom, [...memes, n]);
      noeuds.push(n);
      return n;
    };
    const lng = x => x * 360 - 180, lat = y => Math.atan(Math.sinh(Math.PI * (1 - 2 * y))) * 180 / Math.PI;
    for (const r of d.routes) {
      // Un tronçon coupé à une frontière sans point ne mène nulle part.
      if (![r.de, r.vers].every(n => /^[A-Z0-9]{2,5}$/.test(n))) continue;
      const f = r.p.length;
      const a = noeud(r.de, lat(r.p[1]), lng(r.p[0])), b = noeud(r.vers, lat(r.p[f - 1]), lng(r.p[f - 2]));
      const [, retour, aller] = /^\((.).(.)\)$/.exec(r.sens) ?? [0, '0', '0'];
      const t = { voie: r.nom, bas: niveau(r.bas), haut: niveau(r.haut), nm: milles(a, b) };
      if (a === b) continue;
      if (aller !== 'X') a.sorties.push({ ...t, vers: b, parite: aller });
      if (retour !== 'X') b.sorties.push({ ...t, vers: a, parite: retour });
    }
    return reseau = { noeuds, parNom };
  }

  /// Dijkstra. `fl` limite aux voies ouvertes à ce niveau, `direct` autorise des trajets hors des voies.
  function chercher({ noeuds, liens }, de, a, fl, rayon, direct, sortie, entree) {
    const total = milles(de, a), cout = new Map(), avant = new Map(), fini = new Set();
    // Trop loin de la ligne droite, un point ne sert à rien.
    const utiles = noeuds.filter(n => milles(de, n) + milles(n, a) < total * 1.6 + 60);
    const acces = (t, n, impose) => { const nm = milles(t, n); if (impose) return impose.has(n.nom) && nm < LOIN_NM * 2 ? nm : Infinity; return nm >= PROCHE_NM && nm <= rayon ? nm * 1.05 : Infinity; };
    for (const n of utiles) { const c = acces(de, n, sortie); if (c < Infinity) cout.set(n, c); }
    let mieux = null, arrivee = Infinity;
    for (;;) {
      let n = null, c = Infinity;
      for (const [k, v] of cout) if (!fini.has(k) && v < c) { n = k; c = v; }
      if (!n || c >= arrivee) break;
      fini.add(n);
      const fin = c + acces(a, n, entree);
      if (fin < arrivee) { arrivee = fin; mieux = n; }
      const aller = (v, prix, par) => { if (c + prix < (cout.get(v) ?? Infinity)) { cout.set(v, c + prix); avant.set(v, { n, par }); } };
      for (const s of n.sorties) if (s.bas <= fl && s.haut >= fl) aller(s.vers, s.nm, s);
      for (const v of liens.get(n) ?? []) aller(v, milles(n, v) * 1.15 + 5, null);
      if (direct) for (const v of utiles) { const nm = milles(n, v); if (nm > 5 && nm < DIRECT_NM) aller(v, nm * 1.15 + 5, null); }
    }
    if (!mieux) return null;
    const points = [];
    for (let n = mieux, par; n; n = par?.n) { par = avant.get(n); points.unshift({ n, par: par?.par }); }
    return { points, cout: arrivee };
  }

  /// Le bout d'une SID n'est pas toujours sur une voie : on le relie alors aux points voisins.
  function completer(d, depart, arrivee, sorties, entrees) {
    const { noeuds, parNom } = construire(d), liens = new Map(), ajouts = [];
    const bouts = (noms, terrain) => {
      const connus = new Set();
      for (const nom of noms) {
        const proche = l => l.filter(p => milles(p, terrain) < LOIN_NM * 2)[0];
        if (proche(parNom.get(nom) ?? [])) { connus.add(nom); continue; }
        const p = proche(d.points.filter(p => p.nom === nom && p.genre !== 'VFR'));
        if (!p) continue;
        const n = { nom, lat: p.lat, lng: p.lng, sorties: [] }, voisins = noeuds.filter(v => milles(n, v) < LIEN_NM);
        liens.set(n, voisins);
        for (const v of voisins) liens.set(v, [...liens.get(v) ?? [], n]);
        ajouts.push(n);
        connus.add(nom);
      }
      if (noms.length && !connus.size) throw new Error(`${noms.slice(0, 3).join(', ')} : absent des données de France et d'Espagne.`);
      return connus.size ? connus : null;
    };
    const [sortie, entree] = [bouts(sorties, depart), bouts(entrees, arrivee)];
    return { r: { noeuds: [...noeuds, ...ajouts], liens }, sortie, entree };
  }

  /// Niveau usuel pour la distance, dans la parité demandée : impair (1) ou pair (2).
  function usuel(nm, parite) {
    const n = nm < 80 ? 110 : nm < 150 ? 190 : nm < 250 ? 270 : nm < 400 ? 330 : 350;
    return n + (parite === 2 ? 10 : 0);
  }

  /// Renvoie les points de la route, ou lève une erreur à afficher.
  /// `sorties` et `entrees` sont les premiers et derniers points permis, là où finissent les SID et où commencent les STAR.
  function calculer(d, depart, arrivee, choisi, sorties = [], entrees = []) {
    const nm = milles(depart, arrivee), est = vers(depart, arrivee) < 180 ? 1 : 2;
    const { r, sortie, entree } = completer(d, depart, arrivee, sorties, entrees);
    const chemin = (fl, rayon, direct) => chercher(r, depart, arrivee, fl, rayon, direct, sortie, entree);
    const essai = fl => {
      let t = chemin(fl, TERRAIN_NM, false) ?? chemin(fl, LOIN_NM, false);
      // Les voies ne relient pas tout : on complète par des directs si le détour est trop long.
      // Les bouts de SID et de STAR imposent déjà un détour : on compare alors à la route directe.
      const limite = sortie || entree ? 0 : nm * 1.12 + 15;
      if (!t || t.cout > limite) {
        const u = chemin(fl, TERRAIN_NM, true) ?? chemin(fl, LOIN_NM, true);
        if (u && (!t || (limite ? u.cout < t.cout : u.cout * 1.08 + 15 < t.cout))) t = u;
      }
      return t;
    };
    let fl = choisi || usuel(nm, est), t = essai(fl), parite = 0;
    for (const p of t?.points ?? []) if (p.par) parite += { 1: p.par.nm, 2: -p.par.nm }[p.par.parite] ?? 0;
    const demande = parite > 0 ? 1 : parite < 0 ? 2 : est;
    if (t && !choisi && demande !== est) {
      const autre = usuel(nm, demande), u = essai(autre);
      if (u) { fl = autre; t = u; }
    }
    const point = ({ lat, lng, nom }) => ({ lat, lng, nom });
    return { fl, demande, points: [point(depart), ...(t?.points.map(p => point(p.n)) ?? []), point(arrivee)] };
  }

  /// Nom de la voie aérienne qui relie deux points qui se suivent, sinon rien.
  function voie(d, a, b, prefere) {
    const noeud = p => construire(d).parNom.get(p.nom)?.find(n => milles(n, p) < VOISIN_NM);
    const n = noeud(a), m = n && noeud(b);
    const noms = m ? n.sorties.filter(s => s.vers === m).map(s => s.voie) : [];
    return noms.includes(prefere) ? prefere : noms[0] ?? '';
  }
  /// Voie de chaque branche, en changeant de nom le moins possible.
  function voies(d, points) {
    let v = '';
    return points.slice(1).map((p, i) => v = voie(d, points[i], p, v));
  }
  /// « LFMP KELAM UM731 … LFMT », comme dans un vrai plan de vol.
  function texte(d, points, complet = false) {
    const v = voies(d, points), mots = [points[0].nom];
    v.forEach((nom, i) => {
      if (nom && nom === v[i + 1]) return;
      const bout = !complet && (i === 0 || i === v.length - 1);
      if (nom || !bout) mots.push(nom || 'DCT');
      mots.push(points[i + 1].nom);
    });
    return mots.join(' ');
  }

  /// Points d'une voie entre deux de ses points, le premier exclu.
  function suivre(d, de, nom, fin) {
    const r = construire(d), depart = r.parNom.get(de.nom)?.find(n => milles(n, de) < VOISIN_NM);
    if (!depart) return null;
    const avant = new Map([[depart, null]]), file = [depart];
    for (const n of file) {
      if (n !== depart && n.nom === fin) {
        const liste = [];
        for (let k = n; k !== depart; k = avant.get(k)) liste.unshift({ lat: k.lat, lng: k.lng, nom: k.nom });
        return liste;
      }
      for (const s of n.sorties) if (s.voie === nom && !avant.has(s.vers)) { avant.set(s.vers, n); file.push(s.vers); }
    }
    return null;
  }
  const estVoie = (d, nom) => d.routes.some(r => r.nom === nom);

  return { calculer, voies, texte, suivre, estVoie, milles };
})();
