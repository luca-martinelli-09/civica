import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => ({
	detail: await api<Schemas['OccurrenceDetail']>(`/occurrences/${params.id}`, { fetch })
});
