import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => ({
	project: await api<Schemas['ProjectDetail']>(`/projects/${params.id}`, { fetch })
});
