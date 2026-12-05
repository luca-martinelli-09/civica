import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const archived = url.searchParams.get('archiviati') === '1';
	return {
		archived,
		projects: await api<Schemas['ProjectSummary'][]>(`/projects?archived=${archived}`, { fetch })
	};
};
