# Plico · Brand guidelines

Versione 1.0 — 10 novembre 2026

## Idea e costruzione

Plico raccoglie e rende ritrovabile ciò che copi. Il simbolo è un foglio/nastro largo ripiegato a S: faccia superiore crema pesca, piega centrale arancione, ritorno inferiore corallo. La coda torna a sinistra e scompare gradualmente nel fondo grafite. Non aggiungere frecce, clipboard o altri fogli al simbolo.

Il master è una ricostruzione vettoriale del concept Plico a sinistra nel riferimento fornito dall'utente, rifinita durante la revisione. Conserva curve e proporzioni del concept; non incorpora la grana fotografica del render. L'ombra finale usa trasparenza reale, non un triangolo nero opaco. Le sfumature rimangono editabili, senza immagini incorporate o filtri raster.

## Asset e sfondi

| Uso | Asset |
| --- | --- |
| App, Dock, taskbar, marketing principale | `svg/plico-master.svg` / PNG dark |
| Fondi chiari, presentazioni sobrie | `svg/plico-light.svg` / PNG light |
| Simbolo senza tile, su grafite | `svg/plico-mark.svg` |
| Stampa, vinile, un solo inchiostro | `svg/plico-mono-black.svg` o `plico-mono-white.svg` |
| Piccole dimensioni o riproduzioni senza gradienti | `svg/plico-flat.svg` |
| Menu bar / system tray | `icons/tray/` con glyph trasparente |
| Logo completo con nome | `svg/plico-lockup-light.svg` su chiaro; `plico-lockup-dark.svg` su scuro |

I suffissi light/dark dei wordmark e lockup indicano il **fondo di destinazione**. L'icona app principale resta scura anche in un'interfaccia chiara. La variante light è intenzionalmente monocromatica per evitare crema su crema.

La coda sfumata è un dettaglio del master a colori. Le varianti monocromatiche la omettono: devono essere riconoscibili attraverso due forme separate da un piccolo spazio, senza dipendere dalla luce. La tray ha un'inquadratura più stretta dell'icona app per usare meglio i pixel disponibili.

## Proporzioni e spazio

Canvas master 1024 × 1024. Tile da (64, 64) a (960, 960), raggio 232. Il margine esterno è trasparente. Non aggiungere un secondo tile o una seconda maschera arrotondata alle esportazioni già pronte.

Lascia almeno 1/8 della larghezza del tile come spazio libero attorno al logo nei materiali editoriali. Non ridurre il simbolo isolato sotto 16 px; usa il PNG della dimensione esatta. Per la scritta con simbolo, larghezza minima consigliata 152 px. La tagline è facoltativa e va omessa quando non rimane leggibile.

Non deformare, ruotare o specchiare il logo. Non cambiare il rapporto tra crema e corallo. Non applicare contorni, glow o ombre esterne aggiuntive. Non rendere la coda nera opaca: deve svanire nel fondo. Su fotografie usa il tile scuro o una variante monocromatica con contrasto sufficiente.

## Palette e contrasto

| Colore | HEX | Ruolo |
| --- | --- | --- |
| Ink | `#141519` | Fondo profondo, testo su chiaro |
| Graphite | `#202126` | Superfici scure |
| Cream | `#FFE4D2` | Faccia superiore del marchio |
| Peach | `#EFC5AD` | Curvatura crema |
| Coral | `#FF9563` | Piega arancione, accento su scuro |
| Coral shadow | `#EE5E35` | Ritorno del nastro |
| Paper | `#F6F3EF` | Fondo chiaro, testo su scuro |
| Accent light | `#AD3D26` | Link e accenti testuali su chiaro |

`tokens/palette.json` è la sorgente dei token CSS/TS. Il master SVG mantiene anche le tinte intermedie delle sfumature, editabili nei suoi `defs`. Quando si cambia un colore principale, aggiornare sia il master sia la palette e rigenerare.

I colori del marchio non sono automaticamente colori di testo accessibili. Usare i token semantici: testo scuro su Paper, Paper su Ink; Coral con Ink come testo del pulsante; Accent light con testo White. `scripts/verify.py` verifica almeno 4.5:1 per i testi e gli accenti semantici dichiarati. Evitare testo bianco sul corallo chiaro del logo.

## Tipografia e voce

Nome di prodotto: **Plico**; PLICO è ammesso per titoli e riferimenti al brand. Tagline: **Gather. Recall.**

Il wordmark incluso è lettering vettoriale dedicato, senza dipendenze da font. Non è un font distribuibile. Nei materiali e nell'interfaccia usare una sans di sistema: SF Pro su macOS, Segoe UI su Windows; `system-ui, -apple-system, "Segoe UI", sans-serif` sul web. Nessun font Apple o Microsoft è distribuito nel kit.

Gerarchia sobria: titolo semibold, testo regular, numeri allineati. Tanto spazio, un solo accento corallo alla volta. La voce è breve, utile e precisa; evitare promesse su sync, AI o sicurezza non effettivamente implementate.

## Mac, Windows e web

- macOS: ICNS e iconset includono rappresentazioni Retina fino a 1024 px. Per la menu bar usare il glyph nero come template (l'app deve impostare il comportamento template).
- Windows: ICO multi-frame da 16 a 256 px. La system tray usa i file dedicati bianchi/neri a seconda del fondo; verificare lo stato normale e il contrasto elevato nell'app prima del rilascio.
- Web: usare favicon SVG, fallback ICO e PNG, apple-touch-icon e manifest. I percorsi del manifest sono relativi alla cartella favicon. Copiare l'intera cartella o adattarli insieme.

Questa consegna non modifica configurazioni Tauri, nomi bundle, identificatori, updater o asset attivi del prodotto. L'integrazione è una modifica successiva; i file sono pronti per la revisione, non una prova di rendering in un'app installata.
