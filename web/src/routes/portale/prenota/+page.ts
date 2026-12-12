import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Spazi prenotabili e le prenotazioni dei prossimi 60 giorni della famiglia. */
export const load: PageLoad = async ({ fetch, parent, url }) => {
	const only = url.searchParams.get('spazio');
	const query = only ? `?${new URLSearchParams({ space: only })}` : '';
	const { family } = await parent();
	const from = new Date();
	const to = new Date(from.getTime() + 60 * 86_400_000);
	const range = { from: from.toISOString(), to: to.toISOString() };
	const [spaces, lists] = await Promise.all([
		api<Schemas['BookableSpace'][]>(`/bookable-spaces${query}`, { fetch }),
		Promise.all(
			family.map((p) =>
				api<Schemas['Booking'][]>(
					`/bookings?${new URLSearchParams({ ...range, person_id: p.id })}`,
					{ fetch }
				)
			)
		)
	]);
	return {
		only,
		spaces,
		bookings: lists.flat().sort((a, b) => a.starts_at.localeCompare(b.starts_at))
	};
};
