# RayEtch

[English](README.md) · [Italiano](README.it.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [简体中文](README.zh-CN.md)

<p align="center"><img src="assets/rayetch-workspace.png" alt="Area di lavoro di RayEtch" width="100%"></p>

⬇️ **[Scarica l'ultima versione](https://github.com/areax99/RayEtch/releases)** · [Sito web](https://areax99.github.io/RayEtch/)

RayEtch è un'applicazione desktop per il taglio e l'incisione laser, con un flusso di lavoro simile a LightBurn: disegnare, organizzare i livelli, impostare i parametri di lavorazione, visualizzare l'anteprima e inviare il lavoro a un laser compatibile.

Sviluppata in **Rust**.

## Funzionalità

- **Disegno e modifica:** forme vettoriali, testo, ridimensionamento, rotazione, specchiatura, allineamento, distribuzione, raggruppamento e annulla/ripeti.
- **Strumenti per le forme:** combinazione di forme, creazione di contorni offset e misurazione delle distanze.
- **Lavorazione per livelli:** 30 livelli di lavorazione e due livelli strumento esclusi dall'output, con impostazioni di velocità, potenza, passate e intervallo di scansione.
- **Taglio e incisione:** modalità Linea, Riempimento, Riempimento offset e Immagine; elaborazione delle immagini a soglia, con dithering e in scala di grigi.
- **Importazione:** SVG, DXF, formati immagine comuni e ulteriori formati vettoriali, di progetto, 3D e PCB, con livelli di supporto variabili.
- **xTool e LightBurn:** importa le forme vettoriali dai progetti xTool (`.xs`, `.xcs`). Apri i progetti LightBurn (`.lbrn`, `.lbrn2`) con i gruppi e le impostazioni dei livelli.
- **Progetti ed esportazione:** salvataggio e riapertura di progetti `.rayetch`; esportazione SVG e G-code.
- **Anteprima del lavoro:** percorsi animati, spostamenti a vuoto, visualizzazione della potenza e stima dei tempi di lavorazione.
- **Controllo laser:** collegamento seriale a controller GRBL, GRBL-M3 e grblHAL; ricerca delle periferiche, configurazione manuale, spostamenti manuali, inquadratura e avvio, pausa e arresto del lavoro.
- **Strumenti di calibrazione:** griglie di test dei materiali e test dell'intervallo di scansione.
- **Lingue:** inglese, italiano, spagnolo, francese, tedesco e cinese semplificato.

## Compilare dai sorgenti

Vuoi compilare RayEtch in autonomia? Consulta la [guida alla compilazione](RELEASE-GUIDE.md) per installare Rust e trovare le istruzioni per macOS, Windows e Linux.

## Avviso di Windows al download

RayEtch non ha ancora una firma digitale, quindi Windows può segnalare che il file *"non viene scaricato comunemente"*. Significa che il file è nuovo e poco diffuso, non che è stato trovato un virus.

1. **In Edge:** apri l'elenco dei download, passa sul file e scegli **… → Mantieni**, poi **Mostra altro → Mantieni comunque**.
2. **All'avvio,** se compare *"PC protetto da Windows"*, scegli **Ulteriori informazioni → Esegui comunque**.

Fallo solo con i file della [pagina ufficiale delle release](https://github.com/areax99/RayEtch/releases). Se Windows indica il nome di un virus, non aprire il file e [segnalacelo](https://github.com/areax99/RayEtch/issues).

## Primo avvio di RayEtch su macOS

L'app per macOS non è autenticata da Apple, quindi macOS potrebbe bloccarla al primo avvio. Scarica l'app dalla [pagina ufficiale delle release](https://github.com/areax99/RayEtch/releases): la versione Universal supporta sia i Mac Apple Silicon sia quelli Intel.

1. Estrai lo ZIP e sposta **RayEtch.app** nella cartella **Applicazioni**.
2. Apri l'app con un doppio clic. Se macOS la blocca, chiudi l'avviso.
3. Apri **Impostazioni di Sistema → Privacy e Sicurezza**, scorri fino a **Sicurezza** e fai clic su **Apri comunque** accanto al messaggio relativo a RayEtch.
4. Se richiesto, autenticati e conferma con **Apri**.

Il pulsante rimane disponibile per circa un'ora dopo il tentativo bloccato: se è scomparso, prova nuovamente ad aprire l'app. Dopo l'autorizzazione, normalmente potrai aprirla con un doppio clic. Se macOS segnala malware o un'app danneggiata, non ignorare l'avviso: verifica il download e contatta lo sviluppatore. Consulta il [supporto Apple](https://support.apple.com/it-it/102445).

## Flusso di lavoro tipico

1. Crea un disegno con gli strumenti grafici oppure importa un file esistente.
2. Organizza le forme nei livelli e imposta i parametri di taglio o incisione per ciascun livello.
3. Controlla i percorsi e la stima dei tempi nell'anteprima; poi collega un laser compatibile per inquadrare o avviare il lavoro.

## Stato beta e compatibilità

RayEtch è in fase beta. Le funzionalità possono cambiare, possono verificarsi errori e l'importazione potrebbe non conservare tutti gli elementi o le impostazioni. Non è garantita la piena compatibilità con i progetti, le funzionalità o l'hardware supportati da LightBurn. I tempi di lavorazione sono indicativi.

## Sicurezza

Controllare sempre anteprima, area di lavoro, velocità e potenza prima di avviare un lavoro. Utilizzare protezioni oculari e ventilazione adeguate, seguire le istruzioni di sicurezza della macchina e non lasciare mai il laser in funzione incustodito.

LightBurn è un marchio del rispettivo titolare. RayEtch non è affiliato a LightBurn né approvato da quest'ultimo.

## Licenza

Copyright 2026 servimmagine. RayEtch è distribuito con la [licenza Apache 2.0](LICENSE); vedere anche [NOTICE](NOTICE). I componenti di terze parti restano soggetti alle rispettive licenze.
