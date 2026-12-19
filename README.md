# Vol ensemble

Voler entre amis, l'un sur X-Plane 12 et l'autre sur Flight Simulator 2020 ou 2024, sans VATSIM ni IVAO.

| Élément | Où | Dossier après construction |
|---|---|---|
| Serveur (relais UDP) | Linux 64 bits, par exemple le N150 | `dist/serveur` |
| Plugin X-Plane 12 | Mac | `dist/VolEnsemble` |
| Programme Flight Simulator | PC Windows | `dist/FlightSimulator` |

## 1. Serveur

Copier `dist/serveur` sur la machine, puis choisir une des deux méthodes, pas les deux.

**Docker**, dans ce dossier :

- démarrer ou mettre à jour : `docker compose up -d --build`
- afficher la clé du groupe : `docker exec vol-ensemble cat /donnees/cle.txt`
- journal : `docker logs -f vol-ensemble`

**Sans Docker** : `sudo sh installer.sh`. Le script installe un service systemd et affiche la clé du groupe, conservée dans
`/var/lib/vol-ensemble/cle.txt`. Journal : `journalctl -u vol-ensemble -f`.

Pour un ami hors du réseau local, deux possibilités :

- rediriger le port **UDP 24512** de la box vers le serveur et lui donner l'adresse publique ;
- utiliser un réseau privé comme Tailscale, sans rien ouvrir sur la box.

## 2. X-Plane

Copier `dist/VolEnsemble` dans `Resources/plugins`, remplir `config.txt` (créé au premier
lancement), puis menu **Plugins > Vol ensemble > Se connecter**. Le fichier est relu à chaque connexion.

Les modèles viennent des packs CSL présents dans `Resources/plugins` (fichiers `xsb_aircraft.txt`),
sinon des avions statiques de X-Plane. Un indicatif comme AFR123 choisit la livrée Air France si elle existe.

## 3. Flight Simulator

Donner `dist/FlightSimulator` à l'ami, avec l'adresse et la clé. Tout est dans `LISEZMOI.txt`.

## Développement

- `./construire.sh` construit tout dans `dist/` ; `cargo test` lance les tests.
- `faux-avion <serveur> <fichier de clé> [type] [droite] [devant] [indicatif]` ajoute un avion de test en patrouille.
- `faux-simconnect` remplace Flight Simulator : copier `libfaux_simconnect.dylib` à côté de
  `vol-ensemble-msfs` compilé pour Mac.

## Sécurité et limites

- Les échanges sont chiffrés avec la clé du groupe. Pour exclure quelqu'un, supprimer `cle.txt`,
  redémarrer le serveur et distribuer la nouvelle clé.
- Météo, heure et trafic ne sont pas synchronisés.
- 16 pilotes au maximum.
