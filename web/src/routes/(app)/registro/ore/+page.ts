import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const asked = /^(\d{4})-(\d{2})$/.exec(url.searchParams.get('mese') ?? '');
	const now = new Date();
	const from = asked
		? new Date(Number(asked[1]), Number(asked[2]) - 1, 1)
		: new Date(now.getFullYear(), now.getMonth(), 1);
	const to = new Date(from.getFullYear(), from.getMonth() + 1, 1);
	const query = new URLSearchParams({ from: from.toISOString(), to: to.toISOString() });
	const hours = await api<Schemas['StaffHours'][]>(`/staff-hours?${query}`, { fetch });
	return { hours, from };
};
