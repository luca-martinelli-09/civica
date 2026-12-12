import { tick } from 'svelte';

/**
 * La pagina di un modulo si ridisegna dai dati caricati: dopo il salvataggio, perché i valori, la
 * testata e lo stato «modificato» ripartano da ciò che è salvato; con Annulla, per tornare
 * all'ultima versione salvata. Il layout dell'app avvolge la pagina in `{#key formView.key}`.
 * Lo scorrimento resta dov'era: chi salva in fondo a un modulo lungo non torna in cima.
 */
export const formView = $state({ key: 0 });

export async function redrawForm() {
	const { scrollX, scrollY } = window;
	formView.key++;
	await tick();
	window.scrollTo(scrollX, scrollY);
}
