import { api, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = {
	chiusura: 'closed_at',
	operatore: 'operator',
	atteso: 'expected',
	contato: 'counted'
};

export const load: PageLoad = async ({ fetch, url }) => {
	const entities = await api<Schemas['Branding'][]>('/branding', { fetch });
	const entity = url.searchParams.get('entita') ?? entities[0]?.legal_entity_id ?? '';
	const get = (k: string) => url.searchParams.get(k) ?? '';
	const ordine = get('ordine');
	const sort = SORTS[ordine.replace(/^-/, '')];
	const query = new URLSearchParams(
		Object.entries({
			legal_entity_id: entity,
			from: get('dal'),
			to: get('al'),
			operator: get('operatore'),
			difference: get('differenza') && String(get('differenza') === '1'),
			q: get('cerca'),
			sort: sort ? `${ordine.startsWith('-') ? '-' : ''}${sort}` : ''
		}).filter(([, v]) => v)
	);
	const [open, closings] = entity
		? await Promise.all([
				api<Schemas['OpenCash']>(`/cash/open?legal_entity_id=${entity}`, { fetch }),
				api<Schemas['ClosingPage']>(`/cash/closings?${query}${pageParams(url)}`, { fetch })
			])
		: [null, null];
	return {
		entity,
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name })),
		open,
		closings
	};
};
