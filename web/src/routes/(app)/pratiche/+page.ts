import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [practices, types, organizations, entities] = await Promise.all([
		api<Schemas['Practice'][]>('/practices', { fetch }),
		api<Schemas['PracticeType'][]>('/practice-types', { fetch }),
		api<Schemas['Organization'][]>('/organizations', { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch })
	]);
	return {
		practices,
		types,
		organizations,
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name }))
	};
};
