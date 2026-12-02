import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Incassi per sezione di un periodo: predefinito l'anno in corso, prima entità. */
export const load: PageLoad = async ({ fetch, url }) => {
	const entities = await api<Schemas['Branding'][]>('/branding', { fetch });
	const year = new Date().getFullYear();
	const entity = url.searchParams.get('entita') ?? entities[0]?.legal_entity_id ?? '';
	const from = url.searchParams.get('dal') ?? `${year}-01-01`;
	const to = url.searchParams.get('al') ?? `${year}-12-31`;
	const query = new URLSearchParams({ legal_entity_id: entity, from, to });
	const overview = entity
		? await api<Schemas['RevenueOverview']>(`/revenue/overview?${query}`, { fetch })
		: null;
	return {
		overview,
		entity,
		from,
		to,
		query: query.toString(),
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name }))
	};
};
