import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const q = url.searchParams.get('q') ?? '';
	const [organizations, branding] = await Promise.all([
		api<Schemas['Organization'][]>(`/organizations?${new URLSearchParams({ q })}`, { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch })
	]);
	return {
		q,
		organizations,
		entities: branding.map((e) => ({ id: e.legal_entity_id, name: e.name }))
	};
};
