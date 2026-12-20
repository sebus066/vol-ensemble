'use strict';
// NOTAM d'un aérodrome ou autour d'un point, relayés par le serveur depuis SOFIA-Briefing.
const Notam = (() => {
  const GENERAL_NM = 50;
  const recus = new Map();
  let ouvert = null;

  /// Tous les NOTAM de la réponse, quel que soit leur rangement, chacun une seule fois.
  function extraire(o, trouves = new Map()) {
    if (o && typeof o === 'object') {
      if (o.series && o.number) trouves.set(`${o.series}${o.number}/${o.year}`, o);
      else for (const v of Object.values(o)) extraire(v, trouves);
    }
    return trouves;
  }
  function demander(cle) {
    const connu = recus.get(cle);
    if (connu && Date.now() - connu.quand < 1_800_000) return connu.promesse;
    const promesse = (async () => {
      const r = await fetch(`notam.json?${cle}`, { cache: 'no-store', signal: AbortSignal.timeout(50_000) });
      if (!r.ok) throw new Error(r.status);
      const reponse = await r.json();
      if (!reponse['status.message']) return null;
      const d = JSON.parse(reponse['status.message']);
      return { emis: d.issued, liste: [...extraire(d.listnotams)] };
    })();
    recus.set(cle, { quand: Date.now(), promesse });
    promesse.catch(() => recus.delete(cle));
    return promesse;
  }

  const jour = t => new Date(t).toLocaleString('fr-FR', { day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit', timeZone: 'UTC' });
  function validite(n) {
    const debut = Date.parse(n.startValidity), fin = Date.parse(n.endValidity);
    const termes = debut > Date.now() ? `À venir, du ${jour(debut)}` : 'En vigueur';
    return termes + (fin ? ` ${debut > Date.now() ? 'au' : "jusqu'au"} ${jour(fin)} UTC` : ', sans date de fin');
  }
  function ligne(texte, balise = 'p') {
    const e = document.createElement(balise);
    e.textContent = texte;
    return e;
  }
  function lien() {
    const a = ligne('SOFIA-Briefing', 'a');
    a.href = 'https://sofia-briefing.aviation-civile.gouv.fr';
    a.target = '_blank';
    a.rel = 'noopener';
    return a;
  }

  /// Bloc dépliant à mettre dans une fiche. `auto` charge tout de suite, sinon à l'ouverture.
  /// `ajuster` remet la fiche à la bonne taille quand le contenu change.
  function bloc(lieu, code, auto, ajuster) {
    const cle = code ? `ad=${code}` : `lat=${lieu.lat.toFixed(3)}&lon=${L.Util.wrapNum(lieu.lng, [-180, 180], true).toFixed(3)}`;
    const nom = code ? `NOTAM ${code}` : 'NOTAM à moins de 10 NM';
    const boite = document.createElement('details'), titre = ligne(nom, 'summary'), corps = document.createElement('div');
    boite.className = 'notam';
    boite.append(titre, corps);
    let lance = false;
    async function charger() {
      if (lance) return;
      lance = true;
      titre.textContent = `${nom} : chargement…`;
      corps.replaceChildren();
      try {
        const d = await demander(cle);
        if (!d) {
          titre.textContent = `${nom} : terrain non suivi`;
          return corps.replaceChildren(ligne('Ce terrain ne figure pas dans la base des NOTAM.'));
        }
        const proches = d.liste.filter(([, n]) => code || n.radius <= GENERAL_NM);
        proches.sort(([, a], [, b]) => (Date.parse(a.startValidity) > Date.now()) - (Date.parse(b.startValidity) > Date.now()));
        titre.textContent = `${nom} : ${proches.length || 'aucun'}`;
        corps.replaceChildren(...proches.flatMap(([numero, n]) => [
          ligne(code || !n.itemA ? numero : `${numero}, ${n.itemA}`, 'b'), ligne(validite(n)),
          ...[n.itemD && `Horaires : ${n.itemD}`, (n.itemF || n.itemG) && `De ${n.itemF ?? 'SFC'} à ${n.itemG ?? 'UNL'}`].filter(Boolean).map(t => ligne(t)),
          Object.assign(ligne((n.multiLanguage?.itemE || n.itemE || '').trim()), { className: 'texte' }),
        ]));
        const autres = d.liste.length - proches.length, source = ligne(autres ? `${autres} NOTAM généraux, sur plus de ${GENERAL_NM} NM, ne sont pas montrés. ` : '');
        source.className = 'source';
        source.append('Source : ', lien(), ` (DGAC), le ${jour(d.emis)} UTC, pour les 24 h à venir. Simulation uniquement.`);
        corps.append(source);
      } catch {
        lance = false;
        titre.textContent = `${nom} : indisponibles`;
        const p = ligne('Fermez puis rouvrez pour réessayer, ou consultez ');
        p.append(lien(), '.');
        corps.replaceChildren(p);
      } finally { if (boite.open && boite.isConnected) ajuster(); }
    }
    boite.ontoggle = () => {
      if (boite.open) { ouvert = cle; charger(); } else if (ouvert === cle) ouvert = null;
      if (boite.isConnected) ajuster();
    };
    // La fiche est refaite quand la météo arrive : le bloc reste alors comme il était.
    boite.open = ouvert === cle;
    if (auto) charger();
    return boite;
  }
  return { bloc, fermer() { ouvert = null; } };
})();
