import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Le prenotazioni della famiglia, annullate comprese: dall'anno scorso a due anni avanti. */
export const load: PageLoad = async ({ fetch, parent }) => {
	const { family } = await parent();
	const day = 86_400_000;
	const range = {
		from: new Date(Date.now() - 365 * day).toISOString(),
		to: new Date(Date.now() + 730 * day).toISOString(),
		closed: 'true'
	};
	const lists = await Promise.all(
		family.map((p) =>
			api<Schemas['Booking'][]>(`/bookings?${new URLSearchParams({ ...range, person_id: p.id })}`, {
				fetch
			})
		)
	);
	return { bookings: lists.flat() };
};
