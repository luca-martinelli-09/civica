import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

// il socio non ha una pagina sua: si apre la sezione Tesseramento della scheda persona o ente
export const load: PageLoad = async ({ fetch, params }) => {
	const { member } = await api<Schemas['MemberDetail']>(`/memberships/${params.id}`, { fetch });
	const page = member.organization_id
		? resolve('/(app)/organizzazioni/[id]', { id: member.organization_id })
		: resolve('/(app)/persone/[id]', { id: member.party_id });
	redirect(307, `${page}?sezione=tesseramento`);
};
