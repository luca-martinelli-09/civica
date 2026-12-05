import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	tasks: await api<Schemas['TaskSummary'][]>('/tasks?mine=true', { fetch })
});
