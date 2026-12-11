import { api, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = {
	nome: 'name',
	numero: 'number',
	tipo: 'type',
	scadenza: 'valid_to'
};

/** I filtri dell'indirizzo nei nomi dell'API. */
function cardQuery(url: URL, body: string): URLSearchParams {
	const get = (k: string) => url.searchParams.get(k) ?? '';
	const q = new URLSearchParams({ affiliation_body_id: body });
	const validity = { valide: 'valid', scadute: 'expired', future: 'future' }[get('validita')];
	if (validity) q.set('validity', validity);
	if (get('senza_numero')) q.set('without_number', String(get('senza_numero') === '1'));
	for (const [k, api] of [
		['cerca', 'q'],
		['tipo', 'card_type'],
		['scadenza_dal', 'valid_to_from'],
		['scadenza_al', 'valid_to_to']
	])
		if (get(k)) q.set(api, get(k));
	const ordine = get('ordine');
	const sort = SORTS[ordine.replace(/^-/, '')];
	if (sort) q.set('sort', `${ordine.startsWith('-') ? '-' : ''}${sort}`);
	return q;
}

export const load: PageLoad = async ({ fetch, url }) => {
	const bodies = await api<Schemas['AffiliationBody'][]>('/affiliation-bodies', { fetch });
	const body = url.searchParams.get('ente') ?? bodies[0]?.id ?? '';
	const [cards, types] = body
		? await Promise.all([
				api<Schemas['Page_Card']>(`/cards?${cardQuery(url, body)}${pageParams(url)}`, { fetch }),
				api<string[]>(`/cards/types?affiliation_body_id=${body}`, { fetch })
			])
		: [null, []];
	return { bodies, body, cards, types };
};
