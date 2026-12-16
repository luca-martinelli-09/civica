const KEY = 'portale.persona';
const browser = typeof sessionStorage !== 'undefined';

/**
 * La persona scelta nel selettore della famiglia, per tutto il portale: '' è tutta la famiglia.
 * Resta finché la scheda del browser è aperta.
 */
export const chosen = $state({ id: browser ? (sessionStorage.getItem(KEY) ?? '') : '' });

export function choose(id: string) {
	chosen.id = id;
	if (browser) sessionStorage.setItem(KEY, id);
}

/** Le persone da mostrare: la scelta, se è ancora della famiglia, altrimenti tutte. */
export const shown = <T extends { id: string }>(family: T[]) =>
	family.some((p) => p.id === chosen.id) ? family.filter((p) => p.id === chosen.id) : family;
