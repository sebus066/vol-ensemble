FROM alpine:3
COPY --chmod=755 vol-ensemble-serveur /usr/local/bin/vol-ensemble-serveur
EXPOSE 24512/udp 24512/tcp
CMD ["vol-ensemble-serveur", "/donnees/cle.txt", "24512"]
