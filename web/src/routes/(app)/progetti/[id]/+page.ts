import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [project, tasks] = await Promise.all([
		api<Schemas['ProjectDetail']>(`/projects/${params.id}`, { fetch }),
		api<Schemas['TaskSummary'][]>(`/tasks?project_id=${params.id}`, { fetch })
	]);
	return { project, tasks };
};
