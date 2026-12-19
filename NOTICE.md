# Notice d'utilisation

Une personne héberge le serveur, puis chaque pilote installe la partie qui correspond à son simulateur.
Tous les fichiers sont sur la [page de téléchargement](https://github.com/sebus066/vol-ensemble/releases).

- [Héberger le serveur](#héberger-le-serveur)
- [Ouvrir l'accès à un ami](#ouvrir-laccès-à-un-ami)
- [Pilote sur X-Plane 12 (Mac)](#pilote-sur-x-plane-12-mac)
- [Pilote sur Flight Simulator (Windows)](#pilote-sur-flight-simulator-windows)
- [Premier vol ensemble](#premier-vol-ensemble)
- [Carte en direct](#carte-en-direct)
- [En cas de problème](#en-cas-de-problème)

## Héberger le serveur

Il faut une machine Linux 64 bits (Intel ou AMD) qui reste allumée, avec Docker.

1. Décompressez `VolEnsemble-Serveur-Linux.zip` sur cette machine.
2. Dans le dossier `serveur`, démarrez le serveur : `docker compose up -d --build`
3. Vérifiez qu'il est prêt : `docker logs vol-ensemble` doit afficher « Serveur prêt sur le port UDP 24512 ».
4. Affichez la clé du groupe : `docker exec vol-ensemble cat /donnees/cle.txt`

Donnez la clé seulement aux personnes qui volent avec vous : elle permet de se connecter et de voir les positions.

## Ouvrir l'accès à un ami

Cette partie concerne seulement la personne qui héberge le serveur. Les autres pilotes n'ont aucun port à ouvrir chez eux.

### 1. Rediriger le port dans la box

Dans l'interface de la box, ouvrez « Redirection de port » ou « NAT/PAT », puis créez cette règle :

| Champ | Valeur |
|---|---|
| Protocole | **UDP** (pas TCP) |
| Port externe | **24512** |
| Port interne | **24512** |
| Appareil ou IP de destination | L'adresse locale du serveur, par exemple `192.168.1.50` |

Dans la partie DHCP de la box, attribuez une adresse fixe au serveur. Sinon, son adresse peut changer et la règle ne marche plus.

### 2. Autoriser le port sur le serveur

Vérifiez si un pare-feu est actif avec `sudo ufw status`. S'il répond « active », lancez :

```
sudo ufw allow 24512/udp
```

### 3. Utiliser un nom de domaine (facultatif)

Un nom comme `vol.exemple.fr` est plus simple à donner qu'une adresse IP. Chez le fournisseur du domaine, créez cet enregistrement DNS :

| Type | Nom | Valeur |
|---|---|---|
| **A** | `vol` | L'adresse IP publique de la box |

- N'ajoutez pas d'enregistrement AAAA (IPv6) pour ce nom : le serveur ne répond qu'en IPv4.
- Chez Cloudflare, mettez le nuage en gris (« DNS uniquement »). Le nuage orange bloque la connexion.
- La redirection du port dans la box reste nécessaire.
- Pour voler, il n'y a rien à régler dans Nginx Proxy Manager, et aucun certificat SSL à créer : le serveur utilise l'UDP et chiffre déjà les échanges avec la clé du groupe.
- Si l'adresse IP publique change, mettez l'enregistrement à jour.

Pour vérifier, cette commande doit afficher l'adresse IP publique de la box :

```
dig +short vol.exemple.fr
```

### 4. Donner les informations à l'ami

Envoyez-lui en message privé :

- **l'adresse du serveur** : le nom de domaine, sans `https://`, ou l'adresse IP publique affichée dans l'interface de la box ;
- **la clé du groupe**.

Le port 24512 est ajouté automatiquement. Les pilotes qui sont sur le même réseau que le serveur utilisent son adresse locale.

### 5. Vérifier la connexion

Quand l'ami se connecte, son indicatif doit apparaître avec un `+` devant :

```
docker logs --tail 20 vol-ensemble
```

### Si la redirection est impossible

Certains opérateurs partagent une adresse IPv4 entre plusieurs clients, et la box peut alors refuser le port 24512. Deux solutions :

- demander à l'opérateur une adresse IPv4 complète (« full stack ») ;
- installer Tailscale sur le serveur et chez l'ami, lui partager la machine, puis lui donner l'adresse Tailscale du serveur, en `100.x.x.x`. Aucun port n'est à ouvrir.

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

Si le plugin n'apparaît pas dans le menu, macOS l'a peut-être bloqué. Dans le Terminal, placez-vous dans le dossier de X-Plane, lancez cette commande, puis relancez X-Plane :

```
xattr -dr com.apple.quarantine Resources/plugins/VolEnsemble
```

## Pilote sur Flight Simulator (Windows)

1. Décompressez `VolEnsemble-FlightSimulator.zip` où vous voulez.
2. Installez le SDK gratuit de Flight Simulator, qui contient `SimConnect.dll` : dans le simulateur, activez le mode développeur, puis **Help > SDK Installer**. Si le SDK n'est pas à l'emplacement proposé, copiez `SimConnect SDK\lib\SimConnect.dll` à côté de `vol-ensemble.exe`.
3. Lancez `vol-ensemble.exe`. La première fois, il demande l'adresse du serveur, la clé et votre indicatif.
4. Lancez Flight Simulator et commencez un vol. Laissez la fenêtre de Vol ensemble ouverte.

### Si l'autre avion s'affiche mal

Cliquez dans la fenêtre de Vol ensemble, puis tapez :

| Ce que vous voyez | À taper |
|---|---|
| L'avion est invisible, ou ce n'est pas le bon | **Entrée** : le modèle suivant est essayé |
| L'avion s'enfonce dans le sol | `+++++` puis **Entrée** : il monte de 50 cm |
| L'avion flotte au-dessus du sol | `-----` puis **Entrée** : il descend de 50 cm |

Chaque signe vaut 10 cm. Les touches agissent sur le pilote le plus proche, et vos choix sont retenus.

Vous pouvez aussi imposer un avion dans un fichier `modeles.txt`, à côté du programme, avec son titre exact : `C172 = Cessna Skyhawk G1000 Asobo`.

## Premier vol ensemble

1. Choisissez le même aéroport, la météo réelle et l'heure réelle.
2. Garez-vous à des places différentes.
3. Connectez-vous tous les deux et attendez de voir l'indicatif de l'autre dans la liste.
4. Passez en vue extérieure pour repérer l'autre avion.

L'indicatif compte 8 caractères au maximum. Avec un code de compagnie suivi d'un numéro, comme `AFR123`, X-Plane affiche si possible la livrée de la compagnie.

Chacun voit l'autre avec un avion installé chez lui : le modèle peut donc être différent du vrai. Pour parler, utilisez une application vocale comme Discord.

## Carte en direct

Le serveur affiche une carte avec la position, l'altitude, la vitesse et le chemin de chaque avion. Elle marche sur ordinateur, tablette et téléphone.

Sur le même réseau que le serveur, ouvrez `http://adresse-du-serveur:24512`, par exemple `http://192.168.1.50:24512`.

- Touchez un avion ou son nom pour le suivre. « Voir tout le monde » recadre la carte.
- Trois fonds sont disponibles : plan, relief et photo aérienne (détaillée en France).

### Cartes VFR et IFR

Elles couvrent la France et s'ajoutent au fond choisi. Touchez la carte pour lire les altitudes, fréquences et pistes.

| Bouton | Ce qu'il montre |
|---|---|
| **VFR** | Zones de contrôle et TMA (bleu ou violet), zones P, R et D (rouge), SIV (vert), aérodromes, points VFR et balises |
| **IFR** | Routes basses (bleu foncé) et hautes (violet), points, balises, terrains IFR et leurs ILS |

Les données viennent du SIA et leur date est affichée en bas de la carte. **Elles servent à la simulation uniquement, jamais à un vrai vol.**

### Poser une carte d'aéroport

Une carte d'atterrissage à vue (VAC), ou toute autre carte en PDF ou en image, peut être posée sur la carte en direct.

1. Cliquez sur **Ajouter une carte d'aéroport** et vérifiez le code de l'aérodrome.
2. Suivez le lien vers la carte VAC officielle, enregistrez le PDF, puis choisissez-le.
3. Choisissez la page. L'atterrissage à vue est proposé en premier.
4. Touchez les deux bouts de piste demandés : la carte se place, se tourne et se met à l'échelle.
5. Cliquez sur **Poser sur la carte**, puis réglez l'**opacité** dans le panneau.

« Garder une partie » retire les tableaux et les marges. S'il n'y a pas de piste connue, choisissez « Autre endroit » comme repère et touchez le même endroit sur la grande carte.

Les cartes posées restent dans votre navigateur : chacun ajoute les siennes, et rien n'est envoyé au serveur.

### Ouvrir la carte depuis l'extérieur

Pour l'ouvrir depuis l'extérieur, passez par un proxy web comme Nginx Proxy Manager :

1. Créez un Proxy Host pour un nom comme `carte.exemple.fr`, vers l'adresse locale du serveur, en `http`, port `24512`.
2. Activez un certificat SSL et une Access List avec mot de passe : sans elle, toute personne qui a l'adresse voit vos positions.

Ne redirigez pas le port 24512 en TCP dans la box : seul l'UDP est nécessaire pour voler.

## En cas de problème

| Ce que vous voyez | À vérifier |
|---|---|
| « Serveur injoignable » ou « Problème : ... le serveur ne répond pas » | L'adresse, la clé (une mauvaise clé donne le même message), la redirection du port en **UDP**, et que le serveur tourne |
| Le plugin n'apparaît pas dans X-Plane sur Mac | La commande à la fin de la partie X-Plane |
| La carte en direct ne s'ouvre pas | L'adresse commence par `http://`, et `docker logs vol-ensemble` affiche « Carte en direct » |
| « SimConnect.dll est introuvable » | L'étape 2 de la partie Flight Simulator |
| « En attente d'un vol... » | Commencez un vol, le programme n'envoie rien depuis les menus |
| Windows affiche un avertissement au lancement | Le programme n'est pas signé. Ne l'utilisez que s'il vient de la page de téléchargement ci-dessus |
| Dans Flight Simulator, l'autre avion est faux, invisible ou mal posé | La partie « Si l'autre avion s'affiche mal » |
| Dans X-Plane, l'autre pilote est dans la liste mais invisible | Cherchez « VolEnsemble » dans `Log.txt` |

Pour signaler un problème, ouvrez une [issue](https://github.com/sebus066/vol-ensemble/issues) avec le message affiché. N'y mettez jamais la clé ni votre adresse IP.
