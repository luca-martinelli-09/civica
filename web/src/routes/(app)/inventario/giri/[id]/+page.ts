import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [detail, options] = await Promise.all([
		api<Schemas['StocktakeDetail']>(`/inventory-sessions/${params.id}`, { fetch }),
		api<Schemas['AssetOptions']>('/asset-options', { fetch })
	]);
	return { detail, options };
};
