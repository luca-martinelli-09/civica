# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

- **Segreterie, tesorieri e responsabili di sezione**, quasi sempre volontari, che usano il back-office da portatile la sera, dopo il lavoro: iscrizioni, incassi allo sportello, ricevute, certificati, solleciti, libro soci.
- **Famiglie e soci** dal proprio smartphone: iscrivono i figli, pagano le rate, scaricano le ricevute, caricano i documenti.
- **Maestri, allenatori e animatori** da smartphone, sul campo o in aula: registro delle lezioni e degli allenamenti, presenze, propri allievi.
- **Amministratori dell'ente** che configurano la piattaforma per il proprio caso (sezioni, campi, regole, profili).

## Product Purpose

Piattaforma SaaS multi-ente per associazioni (ASD, SSD, APS, ODV, enti ecclesiastici) che ogni ente configura per il proprio caso: polisportive, scuole di musica e bande, Pro Loco, oratori e grest. Successo: le segreterie volontarie impiegano molto meno tempo per iscrizioni, incassi e adempimenti, e le famiglie fanno da sole ciò che oggi richiede lo sportello.

## Positioning

Non è un gestionale su misura per un tipo di ente: è fatto di blocchi generici (persone, offerte, regole di prezzo, registro, eventi, inventario, governance) e di profili pronti che si combinano, con separazione rigorosa fra enti e regole fiscali configurabili. Il mercato offre strumenti economici ma separati (amministrazione da una parte, prenotazioni ed eventi dall'altra) e quasi nessuno gestisce davvero una polisportiva con più sezioni o un'APS con i suoi libri sociali.

## Operating Context

- Analisi completa in `docs/functional-analysis.md`, modello dati in `docs/data-schema.md`, esempi di configurazione dei quattro profili in `docs/configuration-examples.md`, piano in `docs/development-plan.md`.
- Momenti di picco: apertura delle iscrizioni a settembre e alle date dei grest, giornate di sportello con file di famiglie, assemblee annuali.
- Ogni ente ha un sottodominio e può avere domini propri; il vocabolario cambia per unità (atleta/allievo/ragazzo, allenatore/maestro/animatore).

## Capabilities and Constraints

- Stack del prodotto: backend Rust (axum, sqlx, PostgreSQL), frontend SvelteKit con **shadcn-svelte** come base obbligatoria dei componenti, Paraglide per le lingue.
- Mockup: richiesto come artifact di tipo design, interattivo, basato su shadcn-svelte.
- Interfaccia in italiano, con inglese e tedesco previsti; documenti fiscali sempre in italiano.
- Nome del prodotto: **non ancora deciso**; nel mockup si usa un nome provvisorio, senza logo inventato.

## Brand Commitments

Nessun nome, logo o identità ancora definiti.

## Evidence on Hand

Nessuna testimonianza, cliente, dato d'uso o caso studio reale da mostrare. Gli enti citati nei documenti (polisportiva, Pro Loco, banda con scuola di musica, oratorio) sono esempi: nel mockup si usano enti e persone inventati.

## Product Principles

1. Ogni operazione frequente della segreteria in pochi passaggi, con il linguaggio dell'associazionismo.
2. Configurabile caso per caso senza codice, ma con profili che fanno partire un ente piccolo in pochi minuti.
3. Soldi e documenti fiscali corretti e tracciabili prima di tutto.
4. Dati di minori e sanitari protetti e visibili solo a chi ne ha bisogno.
5. Le famiglie e lo staff sul campo lavorano dal telefono.

## Accessibility & Inclusion

WCAG 2.1 AA su back-office, portale e pagine pubbliche; utenti non tecnici e di tutte le età, anche famiglie straniere.
