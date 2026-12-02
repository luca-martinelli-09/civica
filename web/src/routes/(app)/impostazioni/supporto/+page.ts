import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	accesses: await api<Schemas['SupportAccess'][]>('/support-accesses', { fetch })
});
