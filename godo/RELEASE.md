**Versione modificata e non ufficiale** di [Spotifast](https://github.com/crmne/spotifast) 0.18.0, di Carmine Paolino (licenza MIT). Non è collegata né a Spotify né al progetto originale: per i problemi di questa versione non scrivere a loro.

## Novità
- **Sfondi** con immagini, GIF e video, uno per tutti i temi o uno diverso per ciascuno
- **Effetti:** sfocatura, luminosità, contrasto, saturazione, tonalità, tinta del tema, vignettatura, grana e pixel
- **Animazioni:** neve, pioggia, petali, vecchia TV, movimento lento, sfondo che pulsa con i bassi
- **Dieci temi Godo:** rosa, verde, blu e azzurro (chiari e scuri), nero e rosso
- **Visualizzatore** sfumato, del colore del tema o di un colore a scelta

Si trova tutto in **Impostazioni → Sfondo ed effetti**.

## Installazione
**Windows 10 e 11 (64 bit):** scarica ed esegui `Spotifast-Godo-Setup.exe`. Non servono permessi di amministratore. Il programma non è firmato, quindi Windows può mostrare un avviso: **Ulteriori informazioni → Esegui comunque**.

**Linux (64 bit):** scarica il pacchetto della tua distribuzione.
```bash
sudo apt install ./spotifast-godo_0.18.0-1_amd64.deb            # Ubuntu 24.04, Debian 13 e successivi
sudo dnf install ./spotifast-godo-0.18.0-1.x86_64.rpm           # Fedora
sudo pacman -U spotifast-godo-0.18.0-1-x86_64.pkg.tar.zst       # Arch
```
Oppure estrai `Spotifast-Godo-Linux.tar.gz` e avvia `./installa.sh`, che sceglie da solo.

## Da sapere
- Serve un account Spotify e un **Client ID** personale, che si crea gratis con un account Premium: al primo avvio l'app spiega come.
- Convive con lo Spotifast ufficiale e non ne usa le cartelle. Al primo avvio ne copia impostazioni e temi, non l'accesso.
- Per gli sfondi **video** serve [FFmpeg](https://ffmpeg.org/download.html).
- Non si aggiorna da sola: le nuove versioni si scaricano da questa pagina.

---

*Unofficial modified build of Spotifast 0.18.0: picture, GIF and video backgrounds with blur and other effects, ten themes and a single-colour visualizer. Windows installer and DEB, RPM and Arch packages. It installs beside the official app and never updates itself. Please do not report its problems to the original project.*
