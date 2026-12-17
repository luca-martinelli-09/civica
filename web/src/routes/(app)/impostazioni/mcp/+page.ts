import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	connections: await api<Schemas['ConnectedApp'][]>('/oauth/connections', { fetch })
});
