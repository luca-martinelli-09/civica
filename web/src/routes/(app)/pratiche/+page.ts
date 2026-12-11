import { api, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** I filtri dall'indirizzo nei nomi dell'API. */
const FILTERS: [string, string][] = [
	['stato', 'state'],
	['tipo', 'practice_type_id'],
	['scadenza_dal', 'due_from'],
	['scadenza_al', 'due_to'],
	['cerca', 'q']
];
/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = {
	oggetto: 'title',
	controparte: 'party',
	stato: 'state',
	importo: 'amount',
	incasso: 'received'
};

/** Le pratiche a pagine, con filtri e ordine dall'API. */
export const load: PageLoad = async ({ fetch, url }) => {
	const p = url.searchParams;
	const query = new URLSearchParams();
	for (const [k, name] of FILTERS) if (p.get(k)) query.set(name, p.get(k)!);
	const cents = (v: string) => String(Math.round(Number(v) * 100));
	if (p.get('importo_da')) query.set('amount_min', cents(p.get('importo_da')!));
	if (p.get('importo_a')) query.set('amount_max', cents(p.get('importo_a')!));
	if (p.get('contributo')) query.set('public_grant', String(p.get('contributo') === '1'));
	const sort = p.get('ordine') ?? '';
	const key = SORTS[sort.replace(/^-/, '')];
	if (key) query.set('sort', `${sort.startsWith('-') ? '-' : ''}${key}`);
	return {
		practices: await api<Schemas['PracticePage']>(`/practices?${query}${pageParams(url)}`, {
			fetch
		})
	};
};
