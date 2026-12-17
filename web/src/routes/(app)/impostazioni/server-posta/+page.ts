import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	mail: await api<Schemas['MailServerSettings']>('/mail-server', { fetch })
});
