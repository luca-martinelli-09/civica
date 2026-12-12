import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	keys: (await api<Schemas['ApiKeys']>('/api-keys', { fetch })).keys
});
