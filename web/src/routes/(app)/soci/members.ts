import type { Params } from '#lib/filters.js';

/**
 * I filtri del libro soci dall'indirizzo (`?rapporto=`, `?stato=`…) nei nomi dell'API: gli stessi
 * per l'elenco a pagine (`/members`), per «Seleziona tutti» e per il libro da stampare.
 */
export function memberQuery(url: { searchParams: Params }): URLSearchParams {
	const get = (k: string) => url.searchParams.get(k) ?? '';
	const q = new URLSearchParams();
	const relation = { attivi: 'active', cessati: 'ended', tutti: 'all' }[get('rapporto')];
	if (relation) q.set('relation', relation);
	if (get('quota')) q.set('fee_paid', String(get('quota') === '1'));
	for (const [k, api] of [
		['cerca', 'q'],
		['stato', 'status'],
		['categoria', 'category'],
		['entita', 'legal_entity_id'],
		['ammessi_dal', 'admitted_from'],
		['ammessi_al', 'admitted_to'],
		['coperti_dal', 'covered_from'],
		['coperti_al', 'covered_to']
	])
		if (get(k)) q.set(api, get(k));
	return q;
}

/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = {
	numero: 'number',
	nome: 'name',
	categoria: 'category',
	stato: 'status',
	ammissione: 'admitted',
	scadenza: 'covered'
};

export function memberSort(url: URL): string {
	const raw = url.searchParams.get('ordine') ?? '';
	const sort = SORTS[raw.replace(/^-/, '')];
	return sort ? `&sort=${raw.startsWith('-') ? '-' : ''}${sort}` : '';
}
