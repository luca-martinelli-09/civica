import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Un tipo di tessera, oppure uno nuovo (`nuovo`) per l'entità di `?entita=`. */
export const load: PageLoad = async ({ fetch, params, url }) => {
	if (params.id === 'nuovo') {
		const entity = url.searchParams.get('entita');
		if (!entity) error(404);
		return { type: null, entity };
	}
	const types = await api<Schemas['MembershipType'][]>('/membership-types', { fetch });
	const type = types.find((t) => t.id === params.id);
	if (!type) error(404);
	return { type, entity: type.legal_entity_id };
};
