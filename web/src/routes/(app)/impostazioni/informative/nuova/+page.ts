import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** `entita`: di chi è; `da`: l'informativa di cui si fa una nuova versione. */
export const load: PageLoad = async ({ fetch, url }) => {
	const [notices, kinds] = await Promise.all([
		api<Schemas['Notice'][]>('/notices', { fetch }),
		api<Schemas['ConsentKind'][]>('/consent-kinds', { fetch })
	]);
	const from = notices.find((n) => n.id === url.searchParams.get('da')) ?? null;
	const entity = from?.legal_entity_id ?? url.searchParams.get('entita');
	if (!entity) error(404);
	return { from, kinds, entity };
};
