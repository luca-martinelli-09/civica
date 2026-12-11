import { api, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = {
	persona: 'person',
	voce: 'item',
	scadenza: 'due',
	importo: 'left'
};

export const load: PageLoad = async ({ fetch, url }) => {
	const get = (k: string) => url.searchParams.get(k) ?? '';
	const cents = (v: string) => String(Math.round(Number(v) * 100));
	const ordine = get('ordine');
	const sort = SORTS[ordine.replace(/^-/, '')];
	const query = new URLSearchParams(
		Object.entries({
			within_days: String(Number(get('entro')) || 30),
			state: get('stato'),
			from: get('dal'),
			to: get('al'),
			left_min: get('importo_da') && cents(get('importo_da')),
			left_max: get('importo_a') && cents(get('importo_a')),
			escalated: get('segnalata') && String(get('segnalata') === '1'),
			q: get('cerca'),
			sort: sort ? `${ordine.startsWith('-') ? '-' : ''}${sort}` : ''
		}).filter(([, v]) => v)
	);
	const [due, entities] = await Promise.all([
		api<Schemas['DuePage']>(`/installments/due?${query}${pageParams(url)}`, { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch })
	]);
	const entity = url.searchParams.get('entita') ?? entities[0]?.legal_entity_id ?? '';
	const policy = entity
		? await api<Record<string, unknown> | null>(`/legal-entities/${entity}/dunning-policy`, {
				fetch
			})
		: null;
	return {
		due,
		entity,
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name })),
		policy
	};
};
