import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => ({
	email: await api<Schemas['SentEmail']>(`/sent-emails/${params.id}`, { fetch })
});
