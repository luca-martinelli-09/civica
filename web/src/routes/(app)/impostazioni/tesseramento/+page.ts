import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const [types, entities] = await Promise.all([
		api<Schemas['MembershipType'][]>('/membership-types', { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch })
	]);
	const entity = url.searchParams.get('entita') ?? entities[0]?.legal_entity_id ?? '';
	const rules = entity
		? await api<Schemas['StatusRule'][]>(`/membership-status-rules?legal_entity_id=${entity}`, {
				fetch
			})
		: [];
	const wallet = entity
		? await api<Schemas['WalletPass']>(`/legal-entities/${entity}/wallet-pass`, { fetch })
		: null;
	return {
		entity,
		wallet,
		branding: entities.find((e) => e.legal_entity_id === entity),
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name })),
		types: types.filter((t) => t.legal_entity_id === entity),
		rules
	};
};
