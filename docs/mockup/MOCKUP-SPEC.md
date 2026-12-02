# Specifica del mockup interattivo (direzione "Pastello")

Lingua di tutta l'interfaccia: **italiano**. Prodotto: gestionale SaaS per associazioni (polisportive, scuole di musica, APS, oratori). Nessun nome di prodotto a schermo: si mostra solo il nome dell'ente. Dati inventati ma realistici, coerenti fra le schermate (sezione "Dati" sotto). Niente lorem ipsum, niente emoji, niente statistiche inventate sul prodotto.

Riferimento visivo e implementazione di esempio: `project/Pastello.dc.html` nella cartella della tela (leggilo prima di iniziare: stile, sintassi e pattern da riusare).

## 1. Formato dei file (.dc.html) — regole obbligatorie

Ogni schermata è UN file `project/<Nome>.dc.html`, pagina autonoma. Scheletro:

```html
<!doctype html>
<html lang="it">
<head>
<meta charset="utf-8">
<title>Titolo breve della schermata</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<link href="https://fonts.googleapis.com/css2?family=Geist:wght@400..700&amp;display=swap" rel="stylesheet">
<style>
body{margin:0;background:#FBF4E6;color:#161616;font-family:'Geist',system-ui,sans-serif;font-feature-settings:"tnum" 1}
::selection{background:#CDB8F5;color:#161616}
a{color:#161616;text-underline-offset:3px}a:hover{color:#3A3A3A}
button:focus-visible,a:focus-visible,input:focus-visible,select:focus-visible,textarea:focus-visible{outline:2px solid #161616;outline-offset:2px}
</style>
</helmet>
... markup ...
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{"$preview":{"width":1280,"height":900}}'>
class Component extends DCLogic {
  constructor(props) { super(props); this.state = { /* ... */ }; }
  renderVals() { return { /* valori, liste, handler */ }; }
}
</script>
</body>
</html>
```

Regole che falliscono in silenzio se violate:
- La riga `<script src="./support.js"></script>` va lasciata ESATTAMENTE così.
- Chiudi ogni elemento non void; metti tra virgolette ogni attributo.
- `{{hole}}` è SOLO un lookup puntato (`{{item.name}}`), MAI un'espressione (`{{a+b}}`, `{{!x}}`, `{{fn()}}` non funzionano): calcola tutto in `renderVals()` e restituiscilo per nome. Un attributo può interpolare: `style="width:{{x.pct}}"`.
- Eventi: attributi camelCase con un handler restituito da `renderVals()`: `onClick="{{save}}"`, `onInput="{{onName}}"`. Per gli elementi di una lista, attacca l'handler a ogni elemento in `renderVals()` (`items.map(x => ({...x, pick: () => this.setState({sel: x.id})}))`) e usa `onClick="{{item.pick}}"`.
- Liste e condizioni: `<sc-for list="{{items}}" as="item" hint-placeholder-count="3">…</sc-for>` (dentro: `{{item.x}}`, `{{$index}}`), `<sc-if value="{{cond}}" hint-placeholder-val="{{true}}">…</sc-if>`. Metti sempre gli attributi `hint-*`. Non c'è else: usa due `sc-if` con flag opposti calcolati in `renderVals()`.
- Tutta l'interfaccia è markup `<x-dc>`; mai `innerHTML`, `appendChild`, `window.X`, import/export, TypeScript. Classe JS classica `class Component extends DCLogic`.
- Stili inline (`style="…"`); in `<helmet><style>` solo le basi qui sopra. Layout con flex o grid + `gap`.
- Rete: solo il `<link>` Google Fonts qui sopra. Niente immagini esterne: avatar = cerchio con iniziali; illustrazioni = forme in markup. Icone: SVG inline a tratto (stile lucide, `stroke-width` 1.8, `fill="none"`, `stroke="currentColor"`, `aria-hidden="true"`), mai emoji o caratteri unicode come icone.
- Niente `<iframe>`, `<object>`, `<embed>`, niente gestori globali di tastiera.
- Accessibilità: `<button>` e `<a href>` veri, `<input>`/`<select>`/`<textarea>` con `<label>`; `aria-label` sui pulsanti con sola icona; testo con contrasto ≥ 4.5:1 (sul pastello usa sempre testo #161616); target ≥ 44px su telefono.
- `data-props` è JSON tra apici singoli; contiene solo `$preview` (nessun altro tweak).
- Link fra schermate: `<a href="AdminPersone.dc.html">…</a>` (il link è l'`<a>` stesso, niente `<button>` dentro un `<a>`). Ogni schermata ha il proprio stato: un flusso a più passi (es. procedura di iscrizione) sta in UNA schermata, con lo stato che decide quale passo mostrare.

**Desktop (segreteria/admin):** pagina fluida. Radice: `<div style="min-height:900px;width:100%;box-sizing:border-box;padding:16px;background:linear-gradient(135deg,#FBF4E6 0%,#F7EEDF 55%,#F3ECE6 100%);display:flex;flex-wrap:wrap;gap:16px">` con barra laterale `flex:1 1 236px` e contenuto `flex:999 1 560px;min-width:0`. Tabelle larghe dentro un box con `overflow-x:auto`. `$preview` 1280×900 (se la pagina è più alta, metti l'altezza reale stimata, es. 1100).

**Telefono (maestri, famiglie):** radice FISSA `width:390px;height:844px;box-sizing:border-box;overflow:hidden` con area centrale scorrevole (`overflow-y:auto`) e barra di navigazione in basso; `$preview` 390×844. Niente finta barra di stato del telefono.

## 2. Token visivi

| Token | Valore |
|---|---|
| Fondo | sfumatura `linear-gradient(135deg,#FBF4E6,#F7EEDF 55%,#F3ECE6)` |
| Superfici | `#FFFFFF`, bordo `1px solid #EFE7DA`, ombra `0 1px 2px rgba(22,22,22,0.03)`; pannelli grandi `0 1px 2px rgba(22,22,22,0.04),0 8px 24px rgba(22,22,22,0.05)` |
| Inchiostro | `#161616`; testo secondario `#57524C`; terziario `#6B6660`; superficie tenue `#F4EEE4`; bordo controlli `#E6DDCF` |
| Pastelli | lilla `#CDB8F5`, pesca `#F8AF8F`, azzurro `#AECBF4`, menta `#BFE3C8`, rosa `#F6C1D9`, giallo `#F8E08E` (sempre con testo #161616) |
| Sezioni | Calcio menta `#BFE3C8` (punto `#5DB076`), Pallavolo azzurro `#AECBF4` (`#5B8FD9`), Nuoto lilla `#CDB8F5` (`#9A79E0`), Scuola di musica pesca `#F8AF8F` (`#E9805A`) |
| Errore / attenzione | testo `#9F1D12` su `#FCE3DE`; avviso testo `#161616` su giallo `#F8E08E` |
| Raggi | pannelli 20px, schede 16–18px, controlli 10–12px, pillole e pulsanti 999px |
| Tipo | Geist; titolo pagina 28px/650/-0.02em; titolo sezione 17–18px/650; testo 14–15px; etichette 12–13px |
| Pulsante primario | pillola nera `#161616`, testo bianco, altezza 40–44px |
| Pulsante secondario | pillola bianca, bordo `#E6DDCF` |
| Segmenti di vista | pillole: attiva nera, inattive bianche con bordo |
| Riepiloghi | schede pastello piene con icona bianca in quadratino nero r10 (come in Pastello.dc.html), usate con parsimonia (max 3–4 per schermata) |
| Etichette di stato | pillole pastello 12px/600 |

## 3. Navigazione

**Barra laterale desktop** (bianca, galleggiante, r20; copia la struttura di Pastello.dc.html): in alto "Riva Verde" / "Polisportiva ASD · 2027/28"; voci (link alle schermate; voce attiva su fondo `#F4EEE4` e testo 650):

| Voce | File |
|---|---|
| Home | `AdminHome.dc.html` |
| Iscrizioni | `AdminIscrizioni.dc.html` |
| Persone | `AdminPersone.dc.html` |
| Incassi | `AdminIncasso.dc.html` |
| Calendario e registro | `AdminCalendario.dc.html` |
| Eventi | `AdminEventi.dc.html` |
| Inventario | `AdminInventario.dc.html` |
| Esportazioni | `AdminEsportazioni.dc.html` |
| Documenti e identità | `AdminDocumenti.dc.html` |
| Impostazioni | `AdminImpostazioni.dc.html` |

Sotto: "Sezioni" con punto colorato e numero di iscritti (Calcio 142, Pallavolo 96, Nuoto 61, Scuola di musica 48); in fondo l'utente collegato "Marta Bellini · Segreteria" con iniziali.

**App maestri/allenatori (telefono):** barra in basso con 3 voci: Oggi `MaestroOggi.dc.html`, Registro `MaestroLezione.dc.html`, Allievi `MaestroAllievi.dc.html`.

**Portale famiglie (telefono):** barra in basso con 4 voci: Home `FamigliaHome.dc.html`, Iscrivi `FamigliaIscrizione.dc.html`, Pagamenti `FamigliaPagamenti.dc.html`, Tessera `FamigliaTessera.dc.html`.

## 4. Dati (usali in modo coerente)

Ente: **Polisportiva Riva Verde ASD**, CF 01234567890, Via dei Tigli 12, Riva Verde (VR). Stagione 2027/28. Oggi: **giovedì 5 settembre 2027**, sportello 18:00–20:30.

Staff: Marta Bellini (segreteria), Giorgio Tessari (tesoriere), Andrea Ricci (maestro di chitarra), Elisa Neri (maestra di teoria), Sara Pellegrini (maestra di pianoforte), Chiara Fontana (allenatrice Under 12 pallavolo), Marco Testa (allenatore Under 14 calcio), Paolo Riva (istruttore nuoto), Luigi Sartori (direttore Banda giovanile).

Famiglie e iscritti:
- **Ferrari**: Paolo Ferrari (tutore, paolo.ferrari@example.org); Giulia Ferrari, 11 anni, Pallavolo Under 12 (lun e gio 17:30), 420 € in 2 rate (1ª pagata 210 € il 2 set, 2ª 210 € entro il 15 dic); Tommaso Ferrari, 9 anni, Scuola di musica, pianoforte 30 minuti con la maestra Sara Pellegrini (mer 16:00), 450 € in 2 rate, prima rata da pagare entro il 30 set. Tessera socio di Paolo: n. 0412, valida fino al 31/08/2028.
- **Rinaldi**: Elena Rinaldi (tutrice); Matteo Rinaldi, 17 anni, chitarra 45 minuti con Andrea Ricci (mar 15:00), 640 €, iscrizione da approvare.
- **Conti/Bassi**: Laura Bassi (tutrice); Sofia Conti, 8 anni, Nuoto bambini (mar 18:00), attiva, 310 €.
- **Moretti**: Davide Moretti (tutore); Luca Moretti, 13 anni, Under 14 calcio, certificato medico mancante, 495 €, rata 1 di 3 pagata (165 € in contanti il 5 set, ricevuta n. 0416).
- **Marchi**: Sara Marchi (tutrice); Elia Marchi, 10 anni, Teoria e solfeggio livello 1 (mar 17:00, Elisa Neri), attivo.
- Altri allievi di chitarra di Andrea Ricci: Giada Russo (16), Samuele Bianchi (12), Irene Costa (14), Nicolò Gatti (19, adulto).
- Altri: Pietro Sala (Under 14 calcio, da approvare), Nora Valli (Nuoto adulti, da pagare).

Numeri ricorrenti: 7 iscrizioni da approvare; 12 certificati in scadenza (3 scaduti); 23 rate scadute per 2.840 € (9 famiglie); 4 moduli firmati da ricevere; incassato in settimana 12.050 € (Calcio 4.120, Scuola di musica 3.310, Pallavolo 2.640, Nuoto 1.980). Prossima ricevuta n. 0417. Eventi: sab 14 set Festa di inizio stagione (campo comunale, 120 prenotati su 200), mar 17 set Consiglio direttivo (sede 21:00), dom 22 set Torneo Under 12 pallavolo (Palestra Don Milani).

## 5. Qualità

- Ogni schermata deve funzionare davvero nelle interazioni dichiarate (stato in `this.state`, aggiornato con `setState`).
- Stati vuoti o di errore dove ha senso (es. campo obbligatorio mancante).
- Nessuna scheda dentro un'altra scheda; niente bordo colorato spesso a sinistra delle schede; niente sfumature sul testo; niente testo in grigio chiaro sotto il contrasto minimo.
- NON aprire il browser, NON fare screenshot, NON pubblicare: scrivi solo i file. Al termine rileggi una volta ogni file per controllare la sintassi (tag chiusi, `{{}}` solo lookup, handler definiti in `renderVals()`).
