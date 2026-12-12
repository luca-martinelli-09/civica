import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Se chi crea la chiave può dare la scrittura (`role.manage`). */
export const load: PageLoad = async ({ fetch }) => ({
	canWrite: (await api<Schemas['ApiKeys']>('/api-keys', { fetch })).can_write
});
