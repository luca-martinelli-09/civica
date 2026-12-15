import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const q = new URLSearchParams();
	for (const [param, name] of [
		['cerca', 'q'],
		['denuncia', 'claim_status'],
		['dal', 'from'],
		['al', 'to']
	]) {
		const value = url.searchParams.get(param);
		if (value) q.set(name, value);
	}
	return { injuries: await api<Schemas['InjuryRow'][]>(`/injuries?${q}`, { fetch }) };
};
