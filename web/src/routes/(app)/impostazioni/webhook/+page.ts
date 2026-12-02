import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [webhooks, spaces, inbound, lists] = await Promise.all([
		api<Schemas['Webhooks']>('/webhooks', { fetch }),
		api<Schemas['Space'][]>('/spaces', { fetch }),
		api<Schemas['InboundHook'][]>('/inbound-hooks', { fetch }),
		api<Schemas['CheckinList'][]>('/checkin-lists', { fetch })
	]);
	return { webhooks, spaces, inbound, lists };
};
