import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [catalog, checks] = await Promise.all([
		api<Schemas['Catalog']>('/conditions/person', { fetch }),
		api<Schemas['Check'][]>('/consistency-checks', { fetch })
	]);
	return { catalog, checks };
};
