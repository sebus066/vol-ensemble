# Notice d'utilisation

Une personne héberge le serveur, puis chaque pilote installe la partie qui correspond à son simulateur.
Tous les fichiers sont sur la [page de téléchargement](https://github.com/sebus066/vol-ensemble/releases).

- [Héberger le serveur](#héberger-le-serveur)
- [Pilote sur X-Plane 12 (Mac)](#pilote-sur-x-plane-12-mac)
- [Pilote sur Flight Simulator (Windows)](#pilote-sur-flight-simulator-windows)
- [Premier vol ensemble](#premier-vol-ensemble)
- [En cas de problème](#en-cas-de-problème)

## Héberger le serveur

Il faut une machine Linux 64 bits (Intel ou AMD) qui reste allumée, avec Docker.

1. Décompressez `VolEnsemble-Serveur-Linux.zip` sur cette machine.
2. Dans le dossier `serveur`, démarrez le serveur : `docker compose up -d --build`
3. Vérifiez qu'il est prêt : `docker logs vol-ensemble` doit afficher « Serveur prêt sur le port UDP 24512 ».
4. Affichez la clé du groupe : `docker exec vol-ensemble cat /donnees/cle.txt`

Donnez la clé seulement aux personnes qui volent avec vous : elle permet de se connecter et de voir les positions.

### Donner accès à un ami

| Solution | À faire | Adresse à donner |
|---|---|---|
| Redirection de port | Dans la box, rediriger le port **UDP 24512** vers le serveur | Votre adresse IP publique |
| Tailscale | L'installer sur le serveur et chez l'ami, puis lui partager la machine | L'adresse Tailscale du serveur, en `100.x.x.x` |

Les pilotes qui sont sur le même réseau que le serveur utilisent son adresse locale.

## Pilote sur X-Plane 12 (Mac)

1. Décompressez `VolEnsemble-XPlane-Mac.zip` et placez le dossier `VolEnsemble` dans `Resources/plugins`, dans le dossier de X-Plane.
2. Lancez X-Plane, puis choisissez **Plugins > Vol ensemble > Se connecter**. Le fichier `config.txt` est créé dans le dossier du plugin.
3. Ouvrez `config.txt` et remplissez :
   ```
   serveur = adresse du serveur
   cle = clé du groupe
   indicatif = FGABC
   auto = non
   ```
4. Choisissez de nouveau **Se connecter**. La fenêtre « Vol ensemble » affiche « Connecté ».

Avec `auto = oui`, la connexion se fait au démarrage de X-Plane.

## Pilote sur Flight Simulator (Windows)

1. Décompressez `VolEnsemble-FlightSimulator.zip` où vous voulez.
2. Installez le SDK gratuit de Flight Simulator, qui contient `SimConnect.dll` : dans le simulateur, activez le mode développeur, puis **Help > SDK Installer**. Si le SDK n'est pas à l'emplacement proposé, copiez `SimConnect SDK\lib\SimConnect.dll` à côté de `vol-ensemble.exe`.
3. Lancez `vol-ensemble.exe`. La première fois, il demande l'adresse du serveur, la clé et votre indicatif.
4. Lancez Flight Simulator et commencez un vol. Laissez la fenêtre de Vol ensemble ouverte.

Pour choisir l'avion qui représente un type donné, créez `modeles.txt` à côté du programme, avec le titre exact de l'avion : `C172 = Cessna Skyhawk G1000 Asobo`.

## Premier vol ensemble

1. Choisissez le même aéroport, la météo réelle et l'heure réelle.
2. Garez-vous à des places différentes.
3. Connectez-vous tous les deux et attendez de voir l'indicatif de l'autre dans la liste.
4. Passez en vue extérieure pour repérer l'autre avion.

L'indicatif compte 8 caractères au maximum. Avec un code de compagnie suivi d'un numéro, comme `AFR123`, X-Plane affiche si possible la livrée de la compagnie.

Chacun voit l'autre avec un avion installé chez lui : le modèle peut donc être différent du vrai. Pour parler, utilisez une application vocale comme Discord.

## En cas de problème

| Ce que vous voyez | À vérifier |
|---|---|
| « Serveur injoignable » ou « Problème : ... le serveur ne répond pas » | L'adresse, la clé (une mauvaise clé donne le même message), la redirection du port en **UDP**, et que le serveur tourne |
| Le plugin n'apparaît pas dans X-Plane sur Mac | Dans le dossier de X-Plane, lancez `xattr -dr com.apple.quarantine Resources/plugins/VolEnsemble`, puis relancez X-Plane |
| « SimConnect.dll est introuvable » | L'étape 2 de la partie Flight Simulator |
| « En attente d'un vol... » | Commencez un vol, le programme n'envoie rien depuis les menus |
| Windows affiche un avertissement au lancement | Le programme n'est pas signé. Ne l'utilisez que s'il vient de la page de téléchargement ci-dessus |
| L'autre pilote est dans la liste mais invisible | Dans X-Plane, cherchez « VolEnsemble » dans `Log.txt`. Dans Flight Simulator, lisez la fenêtre du programme |

Pour signaler un problème, ouvrez une [issue](https://github.com/sebus066/vol-ensemble/issues) avec le message affiché. N'y mettez jamais la clé ni votre adresse IP.
