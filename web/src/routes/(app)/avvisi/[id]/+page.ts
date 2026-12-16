import { api, type Schemas } from '#lib/api.js';
import { audienceOptions } from '../options.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [announcement, options] = await Promise.all([
		api<Schemas['Announcement']>(`/announcements/${params.id}`, { fetch }),
		audienceOptions(fetch)
	]);
	return { announcement, options };
};
