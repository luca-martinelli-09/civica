import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Un controllo di coerenza, oppure uno nuovo (`nuovo`). */
export const load: PageLoad = async ({ fetch, params }) => {
	if (params.id === 'nuovo') return { check: null };
	const checks = await api<Schemas['Check'][]>('/consistency-checks', { fetch });
	const check = checks.find((c) => c.id === params.id);
	if (!check) error(404);
	return { check };
};
