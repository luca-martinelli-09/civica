/**
 * La pagina di un modulo si ridisegna dai dati caricati: dopo il salvataggio, perché i valori, la
 * testata e lo stato «modificato» ripartano da ciò che è salvato; con Annulla, per tornare
 * all'ultima versione salvata. Il layout dell'app avvolge la pagina in `{#key formView.key}`.
 */
export const formView = $state({ key: 0 });

export function redrawForm() {
	formView.key++;
}
