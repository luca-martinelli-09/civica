import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	announcements: await api<Schemas['PortalAnnouncement'][]>('/portal/announcements', { fetch })
});
