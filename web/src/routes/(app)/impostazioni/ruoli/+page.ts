import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	roles: await api<Schemas['Roles']>('/roles', { fetch })
});
