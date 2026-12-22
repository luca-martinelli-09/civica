import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const day = 86_400_000;
	const range = new URLSearchParams({
		from: new Date(Date.now() - 30 * day).toISOString(),
		to: new Date(Date.now() + 14 * day).toISOString()
	});
	const [detail, cards, memberships, docs, issued, lessons, recoveries] = await Promise.all([
		api<Schemas['PortalDetail']>(`/portal/people/${params.id}`, { fetch }),
		api<Schemas['PortalCard'][]>(`/portal/people/${params.id}/cards`, { fetch }),
		api<Schemas['PortalMembership'][]>(`/portal/people/${params.id}/memberships`, { fetch }),
		api<Schemas['PortalDocuments']>(`/portal/people/${params.id}/documents`, { fetch }),
		api<Schemas['IssuedDocument'][]>(`/portal/people/${params.id}/issued-documents`, { fetch }),
		api<Schemas['FamilyLesson'][]>(`/portal/people/${params.id}/register?${range}`, { fetch }),
		api<Schemas['OpenRecovery'][]>(`/portal/people/${params.id}/recoveries`, { fetch })
	]);
	return { detail, cards, memberships, docs, issued, lessons, recoveries };
};
