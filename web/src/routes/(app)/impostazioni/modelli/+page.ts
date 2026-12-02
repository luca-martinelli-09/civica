import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [templates, notices] = await Promise.all([
		api<Schemas['TemplateSummary'][]>('/document-templates', { fetch }),
		api<Schemas['EmailNotice'][]>('/email-notices', { fetch })
	]);
	return { templates, notices };
};
