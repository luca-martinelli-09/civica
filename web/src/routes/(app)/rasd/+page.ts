import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Senza scelta, la stagione in corso; `tutti` le comprende tutte. */
export const load: PageLoad = async ({ fetch, url }) => {
	const seasons = await api<Schemas['Season'][]>('/seasons', { fetch });
	const day = new Date().toLocaleDateString('sv');
	const current = seasons.find((s) => s.starts_on <= day && day <= s.ends_on)?.id ?? '';
	const asked = url.searchParams.get('stagione') ?? current;
	const season = asked === 'tutti' ? '' : asked;
	const q = new URLSearchParams();
	if (season) q.set('season_id', season);
	const notified = url.searchParams.get('comunicato');
	if (notified) q.set('notified', String(notified === '1'));
	return {
		seasons,
		current,
		season,
		notified,
		records: await api<Schemas['RasdRecords']>(`/rasd?${q}`, { fetch })
	};
};
