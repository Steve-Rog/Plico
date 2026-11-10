# Plico — Gather. Recall.

Kit di brand identity per macOS e Windows. Il master riprende il concept approvato: tile grafite arrotondato, foglio crema pesca ripiegato, arancio corallo e coda inferiore che sfuma nel fondo. Tutti i file di questa consegna sono confinati a `branding/plico/`.

![Plico brand board](preview/brand-board.png)

## Contenuto

| Percorso | Contenuto |
| --- | --- |
| `svg/plico-master.svg` | Master editabile 1024 × 1024; curve e gradienti, nessun bitmap |
| `svg/` | Dark, light, flat, simbolo trasparente, mono nero/bianco, due wordmark e due lockup |
| `icons/png/{dark,light}/` | 12 PNG RGBA per tema: 16, 20, 24, 32, 40, 48, 64, 96, 128, 256, 512, 1024 px |
| `icons/macos/Plico.iconset/` | 10 rappresentazioni: 16, 32, 128, 256, 512 pt a 1× e 2× |
| `icons/macos/plico.icns` | Container ICNS con 11 rappresentazioni PNG, fino a 1024 px |
| `icons/windows/plico.ico` | 9 frame: 16, 20, 24, 32, 40, 48, 64, 128, 256 px |
| `icons/tray/` | 22 PNG trasparenti, nero/bianco a 16, 18, 20, 22, 24, 32, 36, 40, 44, 48, 64 px; 2 ICO a 7 frame |
| `favicon/` | SVG, ICO 16/32/48, PNG 16/32/48/192/512, apple-touch 180, manifest |
| `tokens/` | Palette sorgente JSON, variabili CSS e costante TypeScript con temi semantici |
| `preview/` | Tavola SVG/PNG 1600 × 1200, template e pagina HTML offline |
| `GUIDELINES.md` | Costruzione, colori, tipografia, spaziature, usi corretti e integrazione |
| `scripts/` | Esportazione, verifica e dipendenze isolate |
| `manifest.json` | Dimensioni e SHA-256 di ogni file consegnato, escluso il manifest stesso |

`plico-master.svg`, i due `plico-wordmark-*.svg`, `tokens/palette.json` e `preview/board-template.svg` sono le sorgenti grafiche. Tutti gli altri asset grafici sono generati. Per vedere il kit, aprire `preview/index.html` oppure `preview/brand-board.png`.

## Rigenerazione

Da una cartella qualsiasi, con Python 3.9 o successivo:

```sh
python3 -m venv /tmp/plico-brand-venv
/tmp/plico-brand-venv/bin/python -m pip install -r branding/plico/scripts/requirements.txt
/tmp/plico-brand-venv/bin/python branding/plico/scripts/export.py
/tmp/plico-brand-venv/bin/python branding/plico/scripts/verify.py
```

Eseguire questi comandi dalla radice della repo; in alternativa usare percorsi assoluti agli script. Su Windows usare `py -m venv .venv-plico` e `.venv-plico\Scripts\python.exe` al posto di `/tmp/plico-brand-venv/bin/python`. Tenere l'ambiente virtuale fuori dalla cartella del kit e non commetterlo.

Le versioni di resvg e Pillow sono fissate per rendere ripetibili le icone. L'esportatore non richiede Node, Tauri, un'API key, accesso alla rete o `iconutil`; serve la rete solo per la prima installazione delle dipendenze. La scrittura è limitata alla cartella del kit. Le scritte della tavola di preview usano Arial di sistema: il loro rendering può variare tra macchine. Master, icone e wordmark non dipendono da font installati.

Controllo nativo ICNS facoltativo su macOS:

```sh
iconutil -c iconset branding/plico/icons/macos/plico.icns -o /tmp/Plico-check.iconset
```

## Uso dei token

Importare `tokens/palette.css` nei materiali che devono adottare il brand. I token primitivi hanno prefisso `--plico-`; gli alias semantici sono attivati da `data-plico-theme="dark"` o `"light"`. Il TypeScript esporta `plico` e il tipo `PlicoColor`. Il kit non importa automaticamente questi token nel prodotto.

## Stato e verifiche

Vedere `VALIDATION.md` per i controlli eseguiti e i limiti. Non è stato eseguito un rebranding dell'app: gli asset EcoPaste attivi, il codice sorgente e le configurazioni di build restano invariati.
