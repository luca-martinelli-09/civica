import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params, url }) => {
	const version = url.searchParams.get('version');
	const query = version ? `?version=${encodeURIComponent(version)}` : '';
	const [detail, all, notices] = await Promise.all([
		api<Schemas['TemplateDetail']>(
			`/document-templates/${encodeURIComponent(params.code)}${query}`,
			{ fetch }
		),
		api<Schemas['TemplateSummary'][]>('/document-templates', { fetch }),
		// i segnaposto di ciascuna notifica, per i modelli email
		api<Schemas['EmailNotice'][]>('/email-notices', { fetch })
	]);
	return { detail, all, notices };
};
