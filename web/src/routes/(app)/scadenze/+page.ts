import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const [due, entities] = await Promise.all([
		api<Schemas['DueInstallment'][]>(
			`/installments/due?within_days=${Number(url.searchParams.get('entro')) || 30}`,
			{ fetch }
		),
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
