import { api, type Schemas } from '#lib/api.js';
import { practiceOptions } from '../../practice.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [practice, options] = await Promise.all([
		api<Schemas['Practice']>(`/practices/${params.id}`, { fetch }),
		practiceOptions(fetch)
	]);
	return { practice, ...options };
};
