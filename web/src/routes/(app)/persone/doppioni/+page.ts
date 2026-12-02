import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	pairs: await api<Schemas['DuplicatePair'][]>('/persons/duplicates', { fetch })
});
