![Vol ensemble : un A320 et un Robin DR400 volent ensemble au-dessus des nuages](images/banniere.jpg)

# Vol ensemble

Voler entre amis, l'un sur X-Plane 12 et l'autre sur Flight Simulator 2020 ou 2024, sans VATSIM ni IVAO.

> Version d'essai : la liaison marche entre X-Plane 12 et Flight Simulator 2024. L'affichage des avions dans Flight Simulator est encore en cours de réglage, et la version 2020 n'a pas été testée.

## Télécharger

| Pour | Fichier |
|---|---|
| Pilote sur Flight Simulator 2020 ou 2024 (Windows) | [VolEnsemble-FlightSimulator.zip](https://github.com/sebus066/vol-ensemble/releases/download/v0.6.0/VolEnsemble-FlightSimulator.zip) |
| Pilote sur X-Plane 12 (Mac) | [VolEnsemble-XPlane-Mac.zip](https://github.com/sebus066/vol-ensemble/releases/download/v0.6.0/VolEnsemble-XPlane-Mac.zip) |
| Hébergeur du serveur (Linux 64 bits) | [VolEnsemble-Serveur-Linux.zip](https://github.com/sebus066/vol-ensemble/releases/download/v0.6.0/VolEnsemble-Serveur-Linux.zip) |

**[Lire la notice d'utilisation](NOTICE.md)** ou [la télécharger en PDF](https://github.com/sebus066/vol-ensemble/releases/download/v0.6.0/Notice-Vol-Ensemble.pdf) pour installer, se connecter et résoudre les problèmes.

## Comment ça marche

Chaque simulateur envoie sa position 20 fois par seconde à un petit serveur, qui la transmet aux autres.
Le plugin ou le programme affiche alors leurs avions avec un mouvement lissé, le train, les volets et les feux.

- **La carte en direct**, servie par le serveur, montre tous les avions dans un navigateur, avec les cartes VFR et IFR
  de France et d'Espagne, la météo, les NOTAM, un plan de vol commun et un dossier de vol IFR (route, carburant, masses). Voir la [notice](NOTICE.md#carte-en-direct).
- **X-Plane** utilise les packs CSL présents dans `Resources/plugins` (fichiers `xsb_aircraft.txt`), sinon ses propres avions statiques.
- **Flight Simulator** utilise un avion installé du même type ou proche.

## Serveur sans Docker

Dans le dossier du serveur, `sudo sh installer.sh` installe un service systemd et affiche la clé,
conservée dans `/var/lib/vol-ensemble/cle.txt`. Ne pas l'utiliser en même temps que Docker.

## Développement

- `./construire.sh` construit tout dans `dist/`, depuis un Mac avec Rust et `mingw-w64` ; `cargo test` lance les tests.
- `faux-avion <serveur> <fichier de clé> [type] [droite] [devant] [indicatif] [lat,lon]` ajoute un avion de test,
  en patrouille ou en cercle autour d'une position.
- Les cartes VFR et IFR utilisent les données du [SIA](https://www.sia.aviation-civile.gouv.fr) (Licence Ouverte),
  édition du 5 octobre 2023. Pour une édition plus récente : télécharger « Données aéronautiques XML » sur leur site,
  lancer `python3 outils/carte-aero.py XML_SIA_aaaa-mm-jj.xml`, puis recompiler le serveur.
- Les cartes d'aéroport en PDF sont lues par [PDF.js](https://mozilla.github.io/pdf.js/) (licence Apache 2.0, dans
  `serveur/web/pdfjs`). Aucune carte officielle n'est fournie avec le projet.
- Pour l'Espagne, source : [ENAIRE](https://www.enaire.es), données AIS en vigueur au 26 novembre 2026. Elles ont été
  adaptées et combinées, ne sont ni officielles ni approuvées par ENAIRE, et servent à la simulation uniquement.
  Les altitudes des petits terrains sont vérifiées avec le relief d'[Open-Meteo](https://open-meteo.com).
  Pour les mettre à jour : `python3 outils/carte-espagne.py dossier`, puis recompiler le serveur.
- La météo vient de [aviationweather.gov](https://aviationweather.gov) (NOAA, données publiques).
- Les vents en altitude viennent d'[Open-Meteo](https://open-meteo.com) (CC BY 4.0).
- Les NOTAM viennent de [SOFIA-Briefing](https://sofia-briefing.aviation-civile.gouv.fr) (DGAC, Licence Ouverte 2.0),
  pour la simulation uniquement.
- La carte utilise [Leaflet](https://leafletjs.com) (licence BSD, dans `serveur/web/leaflet`).
- `faux-simconnect` remplace Flight Simulator : copier `libfaux_simconnect.dylib` à côté de
  `vol-ensemble-msfs` compilé pour Mac.

## Sécurité et limites

- Les échanges sont chiffrés avec la clé du groupe. Pour exclure quelqu'un, supprimer `cle.txt`,
  redémarrer le serveur et distribuer la nouvelle clé.
- Météo, heure et trafic ne sont pas synchronisés.
- 16 pilotes au maximum.
