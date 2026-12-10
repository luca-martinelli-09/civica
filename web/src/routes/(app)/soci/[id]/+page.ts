import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

// il socio non ha una pagina sua: si apre la sezione Tesseramento della scheda persona
export const load: PageLoad = async ({ fetch, params }) => {
	const { member } = await api<Schemas['MemberDetail']>(`/memberships/${params.id}`, { fetch });
	redirect(307, `${resolve('/(app)/persone/[id]', { id: member.person_id })}?sezione=tesseramento`);
};
