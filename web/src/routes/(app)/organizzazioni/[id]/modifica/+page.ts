import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => ({
	organization: await api<Schemas['Organization']>(`/organizations/${params.id}`, { fetch })
});
