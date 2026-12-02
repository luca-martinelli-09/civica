import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	domains: await api<Schemas['DomainList']>('/domains', { fetch })
});
