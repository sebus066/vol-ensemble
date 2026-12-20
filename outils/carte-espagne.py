#!/usr/bin/env python3
"""Prépare les cartes VFR et IFR de l'Espagne à partir des données publiques d'ENAIRE.

Usage : python3 outils/carte-espagne.py dossier
Le dossier sert à garder les fichiers téléchargés : videz-le pour prendre la version en vigueur.
ENAIRE autorise la réutilisation en citant la source et la date (https://www.enaire.es/Aviso-legal).
"""
import glob, gzip, html, importlib.util, json, math, os, re, subprocess, sys
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor

AIP = "https://aip.enaire.es/aip/"
POINTS_VFR = ("https://servais.enaire.es/insignias/rest/services/INSIGNIA_AIRAC/Aero_APP_AIRAC_VFR_V_1/MapServer/0/query"
              "?where=1%3D1&outFields=IDENT_TXT,NAME_TXT&outSR=4326&f=json")
GENRES = {"CTR": "CTR", "CTR_P": "CTR", "TMA": "TMA", "TMA_P": "TMA", "CTA": "CTA", "CTA_P": "CTA",
          "OTHER:FIZ": "FIZ", "ATZ": "ATZ", "P": "P", "R": "R", "D": "D", "FIR": "FIR"}
BALISES = {"VOR_DME": "VOR-DME", "VOR": "VOR", "NDB": "NDB", "TACAN": "TACAN", "VORTAC": "VORTAC", "DME": "DME"}
SERVICES = {"APP", "TWR", "APP/TWR", "CTA/APP", "AFIS", "ATIS", "GMC", "GND", "CLR", "A/G"}
ICI = os.path.dirname(os.path.abspath(__file__))
WEB = os.path.join(ICI, "../serveur/web")
N = "{http://www.aixm.aero/schema/5.1}"
G = "{http://www.opengis.net/gml/3.2}"
LIEN = "{http://www.w3.org/1999/xlink}href"

france = importlib.util.spec_from_file_location("france", os.path.join(ICI, "carte-aero.py"))
commun = importlib.util.module_from_spec(france)
france.loader.exec_module(commun)


def telecharger(dossier, adresse, nom):
    chemin = os.path.join(dossier, nom)
    if not os.path.exists(chemin):
        subprocess.run(["curl", "-sfL", "--max-time", "90", "-A", "vol-ensemble", "-o", chemin + ".tmp", adresse], check=True)
        os.replace(chemin + ".tmp", chemin)
    return chemin


def texte(chemin):
    with open(chemin, encoding="utf-8", errors="replace") as f:
        return f.read()


def prendre(dossier):
    """Télécharge les jeux de données, quatre à la fois."""
    page = texte(telecharger(dossier, AIP + "DatosDigitales-es.html", "datos.html"))
    sommaire = texte(telecharger(dossier, AIP + "AIP-es.html", "aip.html"))
    jeux = {a for a in re.findall(r'href="(contenido_Datasets/[^"]+_FULL_[^"]+\.xml)"', page)
            if "Metadata" not in a and "Obstacles" not in a}
    fiches = set(re.findall(r'href="(contenido_AIP/AD/AD2/\w+/LE_AD_2_[A-Z]{4}(?:_[A-Z]{4})?_es\.html)"', sommaire))
    with ThreadPoolExecutor(4) as equipe:
        fichiers = list(equipe.map(lambda a: telecharger(dossier, AIP + a, os.path.basename(a)), sorted(jeux | fiches)))
    vac = {}
    for a in sorted(set(re.findall(r'contenido_AIP/AD/AD2/\w+/LE_AD_2_[A-Z]{4}_VAC_1_en\.pdf', sommaire))):
        vac[os.path.basename(a)[8:12]] = a
    date = re.search(r"\b(\d\d)-([A-Z]{3})-(\d\d)\s*\(Incorporados", page)
    mois = "ENE FEB MAR ABR MAY JUN JUL AGO SEP OCT NOV DIC".split().index(date[2]) + 1
    return fichiers, vac, f"20{date[3]}-{mois:02}-{date[1]}"


def cle(lien):
    return lien[-36:]


def lire(fichiers):
    """Tous les objets AIXM, rangés par type puis par identifiant."""
    tout = {}
    for f in fichiers:
        if f.endswith(".xml"):
            for membre in ET.parse(f).getroot():
                for e in membre:
                    tranche = e.find(N + "timeSlice")
                    if tranche is not None:
                        tout.setdefault(e.tag.split("}")[1], {})[e.findtext(G + "identifier")] = tranche[0]
    return tout


def reference(e, quoi):
    r = e.find(".//" + N + quoi)
    return cle(r.get(LIEN)) if r is not None and r.get(LIEN) else None


def position(e):
    return [round(float(c), 5) for c in e.findtext(".//" + G + "pos").split()]


def nom_accentue(e):
    for n in e.findall(N + "annotation/" + N + "Note"):
        if n.findtext(N + "propertyName") == "name" and "TRANSLATION" in (n.findtext(N + "purpose") or ""):
            note = n.findtext(".//" + N + "note")
            if note:
                return note.strip()
    return (e.findtext(N + "name") or e.findtext(N + "designator") or "").strip()


def limite(volume, couches, quoi):
    """Limite verticale en texte, dans la forme du SIA, avec sa référence quand elle est publiée."""
    def valeur(e):
        v = e.find(N + quoi)
        return None if v is None or not (v.text or "").strip() else (v.get("uom"), v.text.strip())

    def pieds(c):
        u, v = valeur(c)
        return float(v) * {"FL": 100, "FT": 1, "M": 3.28084}[u]

    v, ref = valeur(volume), None
    utiles = [c for c in couches if valeur(c) and valeur(c)[0] in ("FL", "FT", "M")]
    if v is None:
        # Plusieurs limites selon l'endroit : la plus large, sauf si une partie n'est pas chiffrée.
        if not utiles or len(utiles) < len(couches):
            return "variable"
        c = (min if quoi == "lowerLimit" else max)(utiles, key=pieds)
        v, ref = valeur(c), c.findtext(N + quoi + "Reference")
    else:
        ref = next((c.findtext(N + quoi + "Reference") for c in utiles if valeur(c) == v), None)
    unite, nombre = v
    if not re.fullmatch(r"-?\d+(\.\d+)?", nombre):
        return "SFC" if nombre in ("GND", "SFC") else "UNL" if nombre == "UNL" else "variable"
    n = round(float(nombre))
    if n == 0:
        return "SFC"
    if unite == "FL":
        return "UNL" if n >= 999 else f"FL {n}"
    return f"{n} {unite.lower()}" + {"SFC": " ASFC", "MSL": " AMSL", "OTHER:AGL_AMSL": " AGL/AMSL"}.get(ref, "")


def en_pieds(t):
    if t == "variable":
        return 0
    n = commun.en_pieds(t)
    return round(n * 3.28084) if re.search(r"\d m\b", t) else n


def plat(e):
    c = [float(x) for p in e.iter(G + "posList") for x in p.text.split()]
    points = list(zip(c[::2], c[1::2]))
    return [round(v, 5) for p in commun.alleger(points) for v in p]


def anneau(volume):
    """Contour allégé en deux moitiés : un contour fermé n'a pas de début ni de fin utiles."""
    c = [float(x) for p in volume.iter(G + "posList") for x in p.text.split()]
    points = list(zip(c[::2], c[1::2]))
    m = len(points) // 2
    return [round(v, 5) for p in commun.alleger(points[:m + 1]) + commun.alleger(points[m:])[1:] for v in p]


def lire_espaces(tout):
    contours, espaces = [], []
    for e in tout["Airspace"].values():
        genre = GENRES.get(e.findtext(N + "type"))
        if not genre:
            continue
        nom, code = nom_accentue(e), e.findtext(N + "designator") or ""
        if genre in "PRD":
            nom = f"{code[:2]}-{genre} {code[3:]} {nom}"
        else:
            nom = re.sub(rf"^{genre}\s+", "", nom)
        couches = list(e.iter(N + "AirspaceLayer"))
        classes = "/".join(sorted({c.text for c in e.iter(N + "classification") if c.text}))
        for partie in e.iter(N + "AirspaceGeometryComponent"):
            if partie.findtext(N + "operation") == "SUBTR":
                continue
            v = partie.find(".//" + N + "AirspaceVolume")
            autre = reference(v, "theAirspace")
            contour = anneau(tout["Airspace"][autre] if autre in tout["Airspace"] else v)
            if len(contour) < 6:
                continue
            bas, haut = limite(v, couches, "lowerLimit"), limite(v, couches, "upperLimit")
            espaces.append([genre, nom, classes, bas, haut, en_pieds(bas), len(contours), []])
            contours.append(contour)
    return contours, espaces


def lire_fiche(page):
    """Fréquences civiles et type de trafic, depuis la fiche d'un aéroport."""
    def net(t):
        return " ".join(html.unescape(re.sub("<[^>]+>", " ", t)).split())

    def est(nom, motif):
        return re.match(motif, nom, re.I)

    freqs = []

    def noter(service, indicatif, valeurs, notes):
        trouvees = [f.replace(",", ".") for f in re.findall(r"\b1[123]\d[.,]\d{3}", valeurs)]
        if len(trouvees) == 1 and re.search(r"EMERG|BACK|\bMIL\b|RESERVA", re.sub("CIV/MIL", "", notes), re.I):
            return
        for f in trouvees:
            sol = re.search(r"\b(GMC|CLR|DEL|Clearance)\b", indicatif) or f[:5] in ("121.6", "121.7", "121.8", "121.9") and re.search("GMC", notes)
            quoi = {"Clearance": "CLR", "DEL": "CLR"}.get(sol[0], sol[0]) if sol else (service.split() or [""])[0].strip(".")
            if quoi in SERVICES and sum(x.startswith(quoi + " ") for x in freqs) < 4 and f != "121.500" and f"{quoi} {f}" not in freqs:
                freqs.append(f"{quoi} {f}")

    tables = [t for t in re.findall(r"<table.*?</table>", page, re.S) if re.search("[Dd]istintivo|[Ii]ndicativo", t) and re.search("FRE[QC]", t) and "Servicio" in t]
    lignes = re.findall(r"<tr.*?</tr>", tables[0] if tables else "", re.S)
    grille = [[net(c) for c in re.findall(r"<t[dh][^>]*>(.*?)</t[dh]>", l, re.S)] for l in lignes]
    rangees = {}
    for l in grille:
        for nom in l[:2]:
            for cle_, motif in (("service", "Servicio"), ("indicatif", "Distintivo|Indicativo"), ("freq", "FRE[QC]"), ("notes", "Observaciones")):
                if est(nom, motif):
                    rangees.setdefault(cle_, l)
    if len(rangees) == 4 and rangees["service"] is not rangees["freq"]:
        # Certaines fiches donnent un service par colonne au lieu d'un par ligne.
        for cases in list(zip(*(rangees[n] for n in ("service", "indicatif", "freq", "notes")))):
            noter(*cases)
    else:
        colonnes, reste = [""] * 5, [0] * 5
        for ligne in lignes:
            cases = re.findall(r"<td([^>]*)>(.*?)</td>", ligne, re.S)
            for i in range(5):
                if reste[i]:
                    reste[i] -= 1
                elif cases:
                    options, contenu = cases.pop(0)
                    nouveau = net(contenu)
                    # Une case de service vide continue le service du dessus.
                    colonnes[i] = nouveau if nouveau or i else colonnes[i]
                    reste[i] = int((re.search(r'rowspan="(\d+)"', options) or [0, 1])[1]) - 1
            noter(*colonnes[:3], colonnes[4])
    t = re.search(r"Tr[áa]nsito autorizado:?\s*(\S+)", net(page))
    return freqs, t[1] if t else ""


def corriger_altitudes(dossier, aerodromes, surs):
    """Beaucoup de petits terrains sont en pieds alors que la source annonce des mètres : le relief tranche."""
    for debut in range(0, len(aerodromes), 90):
        lot = aerodromes[debut:debut + 90]
        lieux = "latitude=" + ",".join(str(a[2]) for a in lot) + "&longitude=" + ",".join(str(a[3]) for a in lot)
        relief = telecharger(dossier, "https://api.open-meteo.com/v1/elevation?" + lieux, f"relief-{debut}.json")
        for a, sol in zip(lot, json.loads(texte(relief))["elevation"]):
            metres = a[4] / 3.28084
            if a[0] not in surs and abs(metres / 3.28084 - sol) < abs(metres - sol):
                a[4] = round(metres)


def lire_aerodromes(tout, fichiers, vac):
    fiches = {}
    for f in fichiers:
        if f.endswith("_es.html"):
            for code in re.findall(r"[A-Z]{4}", os.path.basename(f)[8:-8]):
                fiches[code] = lire_fiche(texte(f))
    seuils = {}
    for p in tout["RunwayCentrelinePoint"].values():
        if p.findtext(N + "role") in ("THR", "DISTHR"):
            seuils[reference(p, "onRunway")] = position(p)
    bouts = {}
    for k, d in tout["RunwayDirection"].items():
        bouts.setdefault(reference(d, "usedRunway"), {})[d.findtext(N + "designator")] = seuils.get(k, [None, None])
    pistes = {}
    for k, r in tout["Runway"].items():
        nom = r.findtext(N + "designator")
        if r.findtext(N + "type") != "RWY":
            continue
        a, _, b = nom.partition("/")
        pistes.setdefault(reference(r, "associatedAirportHeliport"), []).append(
            [nom, round(float(r.findtext(N + "nominalLength") or 0)), False,
             *bouts.get(k, {}).get(a, [None, None]), *bouts.get(k, {}).get(b, [None, None])])
    ils = {}
    for n in tout["Navaid"].values():
        if not n.findtext(N + "type").startswith("ILS"):
            continue
        for e in n.iter(N + "theNavaidEquipment"):
            loc = tout["Localizer"].get(cle(e.get(LIEN)))
            if loc is not None:
                ils.setdefault(reference(n, "servedAirport"), []).append(
                    f"ILS {loc.findtext(N + 'designator')} {float(loc.findtext(N + 'frequency')):.2f}")
    aerodromes = []
    for k, a in tout["AirportHeliport"].items():
        code = a.findtext(N + "locationIndicatorICAO") or ""
        if a.findtext(N + "type") not in ("AD", "AH") or a.findtext(N + "abandoned") == "YES" or not re.fullmatch("[A-Z]{4}", code):
            continue
        freqs, trafic = fiches.get(code, ([], ""))
        p = sorted(pistes.get(k, []), key=lambda p: -p[1])
        if p:
            p[0][2] = True
        altitude = a.find(N + "fieldElevation")
        variation, annee = float(a.findtext(N + "magneticVariation") or 0), int(a.findtext(N + "dateMagneticVariation") or 2020)
        # Ramenée à 2020, comme les données françaises.
        variation -= float(a.findtext(N + "magneticVariationChange") or 0) * (annee - 2020)
        aerodromes.append([
            code, nom_accentue(a), *position(a),
            round(float(altitude.text) * (3.28084 if altitude.get("uom") == "M" else 1)) if altitude is not None and altitude.text else 0,
            "PRV" if a.findtext(N + "privateUse") == "YES" else "CAP", "IFR" in trafic or k in ils, p, freqs, sorted(ils.get(k, [])),
            round(variation, 2), AIP + vac[code] if code in vac else "",
        ])
    return sorted(aerodromes, key=lambda a: a[0])


def lire_routes(tout, voisins):
    routes, utiles = [], set()
    fixes = {**tout["DesignatedPoint"], **tout["Navaid"], **tout["VOR"], **tout["NDB"], **tout["DME"], **tout["TACAN"]}
    for s in tout["RouteSegment"].values():
        route = tout["Route"].get(reference(s, "routeFormed"))
        trace = plat(s)
        if route is None or len(trace) < 4:
            continue
        noms = []
        for bout in ("start", "end"):
            lien = next((cle(x.get(LIEN)) for x in s.find(N + bout).iter() if "pointChoice" in x.tag and x.get(LIEN)), None)
            utiles.add(lien)
            la, lo = trace[:2] if bout == "start" else trace[-2:]
            noms.append(fixes[lien].findtext(N + "designator") if lien in fixes else
                        next((p[1] for p in voisins if math.hypot(p[2] - la, p[3] - lo) < .02), "frontière"))
        couches = [s]
        bas, haut = limite(s, couches, "lowerLimit"), limite(s, couches, "upperLimit")
        cap, retour = s.findtext(N + "magneticTrack"), s.findtext(N + "reverseMagneticTrack")
        # Même notation que le SIA : un X interdit le sens, aller à droite et retour à gauche.
        sens = "(0-X)" if not cap and retour else "(X-0)" if cap and not retour else "(0=0)"
        if not cap and retour:
            cap = float(retour) + 180
        routes.append([route.findtext(N + "name"), bas, haut, en_pieds(bas), round(float(s.findtext(N + "length") or 0), 1),
                       str(round(float(cap)) % 360 or 360) if cap else "", sens, *noms, trace])
    return routes, utiles


def lire_points(tout, utiles, vfr):
    points = []
    for k, p in tout["DesignatedPoint"].items():
        points.append(["WPT", p.findtext(N + "designator"), *position(p), int(k in utiles), "", ""])
    for k, b in tout["Navaid"].items():
        genre = BALISES.get(b.findtext(N + "type"))
        if not genre:
            continue
        freq = ""
        for e in b.iter(N + "theNavaidEquipment"):
            for famille in ("VOR", "NDB", "TACAN", "DME"):
                q = tout[famille].get(cle(e.get(LIEN)))
                if q is None:
                    continue
                f = q.find(N + "frequency")
                canal = q.findtext(N + "channel")
                if f is not None and f.text:
                    freq = f"{float(f.text):.2f}" if famille == "VOR" else f"{float(f.text):g}"
                elif canal and not freq:
                    freq = f"CH {canal}"
        points.append([genre, b.findtext(N + "designator"), *position(b), int(k in utiles), freq, nom_accentue(b)])
    for f in vfr["features"]:
        a, g = f["attributes"], f["geometry"]
        if a["IDENT_TXT"]:
            points.append(["VFR", a["IDENT_TXT"], round(g["y"], 5), round(g["x"], 5), 0, "", a["NAME_TXT"] or ""])
    return points


def main(dossier):
    os.makedirs(dossier, exist_ok=True)
    fichiers, vac, date = prendre(dossier)
    vfr = json.loads(texte(telecharger(dossier, POINTS_VFR, "points-vfr.json")))
    tout = lire(fichiers)
    with gzip.open(os.path.join(WEB, "aero.json.gz")) as f:
        voisins = json.load(f)
    contours, espaces = lire_espaces(tout)
    aerodromes = lire_aerodromes(tout, fichiers, vac)
    corriger_altitudes(dossier, aerodromes, {a[0] for a in aerodromes if a[8] or a[6]})
    routes, utiles = lire_routes(tout, voisins["points"])
    points = lire_points(tout, utiles, vfr)

    # Les points de la frontière sont déjà dans les données françaises.
    connus = {}
    for p in voisins["points"]:
        connus.setdefault(p[1], []).append(p)
    points = [p for p in points if not any(math.hypot(p[2] - q[2], p[3] - q[3]) < .02 for q in connus.get(p[1], []))]
    codes = {a[0] for a in voisins["aerodromes"]}
    aerodromes = [a for a in aerodromes if a[0] not in codes]

    donnees = {"date": date, "contours": contours, "espaces": espaces, "aerodromes": aerodromes, "routes": routes, "points": points}
    sortie = os.path.join(WEB, "espagne.json.gz")
    contenu = json.dumps(donnees, ensure_ascii=False, separators=(",", ":")).encode()
    with open(sortie, "wb") as f:
        f.write(gzip.compress(contenu, 9, mtime=0))
    print(f"{date} : {len(espaces)} espaces, {len(aerodromes)} aérodromes, {len(points)} points, {len(routes)} tronçons ; "
          f"{len(contenu) // 1024} ko, {os.path.getsize(sortie) // 1024} ko compressés")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
