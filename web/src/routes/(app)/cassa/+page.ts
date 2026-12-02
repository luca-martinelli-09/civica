import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const entities = await api<Schemas['Branding'][]>('/branding', { fetch });
	const entity = url.searchParams.get('entita') ?? entities[0]?.legal_entity_id ?? '';
	const [open, closings] = entity
		? await Promise.all([
				api<Schemas['OpenCash']>(`/cash/open?legal_entity_id=${entity}`, { fetch }),
				api<Schemas['CashClosing'][]>(`/cash/closings?legal_entity_id=${entity}`, { fetch })
			])
		: [null, []];
	return {
		entity,
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name })),
		open,
		closings
	};
};
