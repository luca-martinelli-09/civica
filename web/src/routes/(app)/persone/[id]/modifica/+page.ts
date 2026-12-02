import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => ({
	person: await api<Schemas['Person']>(`/persons/${params.id}`, { fetch })
});
