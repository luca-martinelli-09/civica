import { api, ApiError, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, parent }) => {
	const { me } = await parent();
	// le mie cose da fare: senza il modulo o il permesso il riquadro non c'è
	const tasks = me.hidden_modules.includes('projects')
		? []
		: await api<Schemas['TaskSummary'][]>('/tasks?mine=true', { fetch }).catch((e) => {
				if (e instanceof ApiError && e.status === 403) return [];
				throw e;
			});
	return { home: await api<Schemas['Home']>('/home', { fetch }), tasks };
};
