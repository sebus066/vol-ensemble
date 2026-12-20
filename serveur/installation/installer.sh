#!/bin/sh
# Installe le serveur comme service sur un Linux 64 bits avec systemd.
# À lancer depuis ce dossier : sudo sh installer.sh
set -e
[ "$(id -u)" = 0 ] || { echo "Lancez : sudo sh installer.sh"; exit 1; }
cd "$(dirname "$0")"
install -m 755 vol-ensemble-serveur /usr/local/bin/vol-ensemble-serveur
install -m 644 vol-ensemble.service /etc/systemd/system/vol-ensemble.service
systemctl daemon-reload
systemctl enable vol-ensemble
systemctl restart vol-ensemble
sleep 2
systemctl is-active vol-ensemble
echo "Clé du groupe, à donner seulement à vos amis :"
cat /var/lib/vol-ensemble/cle.txt
echo "Code de la carte, pour ajouter une carte d'aéroport ou changer le plan de vol :"
cat /var/lib/vol-ensemble/code-carte.txt
