import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [sessions, options] = await Promise.all([
		api<Schemas['Session'][]>('/inventory-sessions', { fetch }),
		api<Schemas['AssetOptions']>('/asset-options', { fetch })
	]);
	return { sessions, locations: options.locations };
};
