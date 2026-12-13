import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Dal calendario arrivano anche spazio (`?spazio=`) e ora (`?ora=HH:MM`) del turno libero. */
export const load: PageLoad = async ({ fetch, url }) => {
	const p = url.searchParams;
	const spaces = await api<Schemas['BookableSpace'][]>('/bookable-spaces', { fetch });
	const day = /^\d{4}-\d{2}-\d{2}$/.test(p.get('giorno') ?? '') ? p.get('giorno')! : undefined;
	const hour = /^\d{2}:\d{2}$/.test(p.get('ora') ?? '') ? p.get('ora') : null;
	const at = day && hour ? new Date(`${day}T${hour}:00`) : null;
	return {
		spaces,
		day,
		space: spaces.find((s) => s.id === p.get('spazio'))?.id,
		at: at && !Number.isNaN(at.getTime()) ? at.toISOString() : null
	};
};
