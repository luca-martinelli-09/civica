import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [teaching, spaces] = await Promise.all([
		api<Schemas['Teaching']>('/teaching', { fetch }),
		api<Schemas['Space'][]>('/spaces', { fetch }).catch(() => [] as Schemas['Space'][])
	]);
	return { teaching, spaces };
};
