# Verifiche della consegna

Eseguite il 10 novembre 2026, dopo il polish della coda sfumata e delle silhouette monocromatiche.

| Controllo | Esito / evidenza |
| --- | --- |
| SVG | XML valido, ID univoci per documento, riferimenti ai gradienti risolti, nessun raster incorporato, script o risorsa remota |
| PNG | 63 immagini decodificate; dimensioni reali controllate, compresi tutti i nomi multi-size, iconset Retina e apple-touch 180 |
| Windows ICO | Decodificati tutti i frame: app 9, tray 7 per tema, favicon 3 |
| macOS ICNS | Header e lunghezze validi; 11 chunk PNG decodificati e dimensioni controllate per tipo; decodifica nativa con iconutil riuscita |
| Palette | JSON valido, valori CSS/TS coerenti; combinazioni semantiche testo/fondo, muted/fondo, accent/fondo e on-accent/accent >= 4.5:1 |
| Esportazione | Script completo eseguito con dipendenze fissate; riesportazione confrontata tramite SHA-256 senza variazioni sulla stessa macchina |
| Preview | Tavola SVG/PNG e lockup rasterizzati e ispezionati; controllate sagoma, coda, variante chiara, mono e campioni 16–64 px |
| Review | Review indipendenti asset/frontend, formati nativi e sicurezza; corretti ridimensionamento PNG, rimozione della coda nella variante flat e testi/palette della preview |
| Inventario | manifest.json include byte e SHA-256 di ogni file consegnato, escluso se stesso; verify.py ne verifica completezza e contenuto |

Gli asset non sono collegati al prodotto. Non sono stati eseguiti build, test Rust/React, prove clipboard o avvio dell'app su Mac/Windows: non verificano questa consegna isolata e non si dichiara un rebranding funzionale. La decodifica ICO è verificata con Pillow; il rendering nella shell Windows e gli stati tray restano da controllare quando si integrano gli asset.

La preview è un confronto visivo, non una certificazione di identità pixel-per-pixel con il render iniziale: il master è vettoriale e omette la grana fotografica. Le icone e i wordmark sono indipendenti dai font; solo il testo editoriale della tavola può variare in base ai font installati.
