import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const entities = await api<Schemas['Branding'][]>('/branding', { fetch });
	const entity = url.searchParams.get('entita') ?? entities[0]?.legal_entity_id ?? '';
	const notices = entity
		? await api<Schemas['Notice'][]>(`/notices?legal_entity_id=${entity}`, { fetch })
		: [];
	const kinds = await api<Schemas['ConsentKind'][]>('/consent-kinds', { fetch });
	const pages = await api<Schemas['NoticePage'][]>('/notice-pages', { fetch });
	return {
		pages: pages.filter((p) => p.legal_entity_id === entity),
		kinds,
		entity,
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name })),
		notices
	};
};
