#!/usr/bin/env python3
"""Prépare les cartes VFR et IFR à partir des données du SIA (Licence Ouverte).

Usage : python3 outils/carte-aero.py XML_SIA_aaaa-mm-jj.xml
Le fichier vient de https://www.sia.aviation-civile.gouv.fr (« Données aéronautiques XML », gratuit).
"""
import gzip, json, math, os, re, sys
import xml.etree.ElementTree as ET
from collections import defaultdict

ESPACES = {"CTR", "TMA", "CTA", "LTA", "RMZ", "TMZ", "RMZ-TMZ", "P", "R", "D", "SIV", "FIR"}
AERODROMES = {"CAP", "RST", "MIL", "PRV"}
BALISES = {"VOR-DME", "VOR", "NDB", "TACAN", "VORTAC", "DME-ATT"}
TOLERANCE_M = 15


def altitude(v, quoi):
    unite, valeur = v.findtext(quoi + "RefUnite"), v.findtext(quoi)
    if unite in ("SFC", "UNL"):
        return unite
    texte = f"FL {valeur}" if unite == "FL" else f"{valeur} {unite}"
    second = v.findtext(quoi + "2")
    return f"{texte} / {second} ft ASFC" if second else texte


def en_pieds(texte):
    if texte == "SFC":
        return 0
    if texte == "UNL":
        return 99999
    n = int(re.search(r"\d+", texte)[0])
    return n * 100 if texte.startswith("FL") else n


def alleger(points):
    """Douglas-Peucker : retire les points qui ne changent pas le dessin."""
    if len(points) < 4:
        return points
    k = math.cos(math.radians(points[0][0]))
    garde, pile = {0, len(points) - 1}, [(0, len(points) - 1)]
    while pile:
        a, b = pile.pop()
        (ya, xa), (yb, xb) = points[a], points[b]
        dx, dy = (xb - xa) * k, yb - ya
        long = math.hypot(dx, dy)
        pire, ou = 0, None
        for i in range(a + 1, b):
            x, y = (points[i][1] - xa) * k, points[i][0] - ya
            d = abs(dx * y - dy * x) / long if long else math.hypot(x, y)
            if d > pire:
                pire, ou = d, i
        if pire * 111320 > TOLERANCE_M:
            garde.add(ou)
            pile += [(a, ou), (ou, b)]
    return [points[i] for i in sorted(garde)]


def geometrie(e):
    points = [tuple(map(float, p.split(","))) for p in (e.findtext("Geometrie") or "").split()]
    return [round(c, 5) for p in alleger(points) for c in p]


def main(source):
    situation = ET.parse(source).getroot().find("Situation")
    tout = {}
    for e in situation.iter():
        if "pk" in e.attrib and len(e):
            tout[e.tag, e.get("pk")] = e
    liste = lambda tag: [e for (t, _), e in tout.items() if t == tag]
    lien = lambda e, tag: tout.get((tag, e.find(tag).get("pk"))) if e.find(tag) is not None else None

    frequences = defaultdict(list)
    for f in liste("Frequence"):
        s = lien(f, "Service")
        if s is None or not f.findtext("Frequence"):
            continue
        for tag in ("Ad", "Espace"):
            if s.find(tag) is not None:
                ligne = f"{s.findtext('Service')} {f.findtext('Frequence')}"
                cible = frequences[tag, s.find(tag).get("pk")]
                if ligne not in cible:
                    cible.append(ligne)

    contours, numeros, espaces = [], {}, []
    for v in liste("Volume"):
        partie = lien(v, "Partie")
        espace = lien(partie, "Espace")
        genre = espace.findtext("TypeEspace")
        if genre not in ESPACES:
            continue
        pk = partie.get("pk")
        if pk not in numeros:
            contour = geometrie(partie)
            if len(contour) < 6:
                continue
            numeros[pk] = len(contours)
            contours.append(contour)
        nom = espace.findtext("Nom")
        if genre in ("P", "R", "D"):
            nom = f"{espace.get('lk')[1:3]}-{genre} {nom}"
        if partie.findtext("NomPartie") not in (None, "."):
            nom += " " + partie.findtext("NomPartie")
        bas, haut = altitude(v, "Plancher"), altitude(v, "Plafond")
        espaces.append([genre, nom, v.findtext("Classe") or "", bas, haut, en_pieds(bas), numeros[pk],
                        frequences["Espace", espace.get("pk")][:4]])

    pistes, ils = defaultdict(list), defaultdict(list)
    for r in liste("Rwy"):
        pistes[r.find("Ad").get("pk")].append(
            [r.findtext("Rwy"), int(float(r.findtext("Longueur") or 0)), r.findtext("Principale") == "oui"]
            + [round(float(r.findtext(c)), 6) if r.findtext(c) else None for c in ("LatThr1", "LongThr1", "LatThr2", "LongThr2")])
    for i in liste("Ils"):
        ils[lien(i, "Rwy").find("Ad").get("pk")].append(f"ILS {i.findtext('Ident')} {i.findtext('Frequence')}")
    aerodromes = []
    for a in liste("Ad"):
        if a.findtext("AdStatut") not in AERODROMES:
            continue
        pk = a.get("pk")
        aerodromes.append([
            a.get("lk")[1:3] + a.findtext("AdCode"), a.findtext("AdNomComplet"),
            round(float(a.findtext("ArpLat")), 5), round(float(a.findtext("ArpLong")), 5),
            int(a.findtext("AdRefAltFt") or 0), a.findtext("AdStatut"), a.findtext("TfcIfr") == "oui",
            sorted(pistes[pk], key=lambda p: -p[1]), frequences["Ad", pk], ils[pk],
            float(a.findtext("AdMagVar") or 0),
        ])

    radio = {r.find("NavFix").get("pk"): r.findtext("Frequence") for r in liste("RadioNav")}
    routes, utiles = [], set()
    for s in liste("Segment"):
        route = lien(s, "Route")
        if route.findtext("RouteType") not in ("AWY", "PDR"):
            continue
        bouts = [s.find(b).get("pk") for b in ("NavFixOrigine", "NavFixExtremite")]
        utiles.update(bouts)
        bas, haut = altitude(s, "Plancher"), altitude(s, "Plafond")
        routes.append([
            route.findtext("Prefixe") + route.findtext("Numero"), bas, haut, en_pieds(bas),
            float(s.findtext("Distance") or 0), s.findtext("RouteMag") or "", s.findtext("Circulation") or "",
            *(tout["NavFix", b].findtext("Ident") for b in bouts), geometrie(s),
        ])

    points = []
    for n in liste("NavFix"):
        genre, sur_route = n.findtext("NavType"), n.get("pk") in utiles
        if genre not in BALISES | {"WPT", "VFR"} and not sur_route:
            continue
        points.append([genre, n.findtext("Ident"), round(float(n.findtext("Latitude")), 5),
                       round(float(n.findtext("Longitude")), 5), int(sur_route),
                       radio.get(n.get("pk")) or "", n.findtext("Description") or ""])

    donnees = {"date": situation.get("effDate"), "contours": contours, "espaces": espaces,
               "aerodromes": aerodromes, "routes": routes, "points": points}
    sortie = os.path.join(os.path.dirname(__file__), "../serveur/web/aero.json.gz")
    texte = json.dumps(donnees, ensure_ascii=False, separators=(",", ":")).encode()
    with open(sortie, "wb") as f:
        f.write(gzip.compress(texte, 9, mtime=0))
    print(f"{donnees['date']} : {len(espaces)} espaces, {len(aerodromes)} aérodromes, {len(points)} points, "
          f"{len(routes)} tronçons ; {len(texte) // 1024} ko, {os.path.getsize(sortie) // 1024} ko compressés")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
