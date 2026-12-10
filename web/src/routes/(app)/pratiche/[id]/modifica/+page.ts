import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import { practiceOptions } from '../../practice.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	// shortcut: l'API non ha GET /practices/{id}, si cerca nell'elenco; aggiungerla se le pratiche crescono molto
	const [practices, options] = await Promise.all([
		api<Schemas['Practice'][]>('/practices', { fetch }),
		practiceOptions(fetch)
	]);
	const practice = practices.find((p) => p.id === params.id);
	if (!practice) error(404);
	return { practice, ...options };
};
