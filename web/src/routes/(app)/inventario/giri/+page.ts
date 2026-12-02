import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [sessions, assets] = await Promise.all([
		api<Schemas['Session'][]>('/inventory-sessions', { fetch }),
		api<Schemas['AssetRow'][]>('/assets', { fetch })
	]);
	const locations = [...new Set(assets.map((a) => a.location).filter(Boolean))].sort() as string[];
	return { sessions, locations };
};
