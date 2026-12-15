import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/**
 * Le prenotazioni della famiglia, annullate comprese (dall'anno scorso a due anni avanti), e gli
 * spazi che si prenotano dal portale.
 */
export const load: PageLoad = async ({ fetch, parent }) => {
	const { family } = await parent();
	const day = 86_400_000;
	const range = {
		from: new Date(Date.now() - 365 * day).toISOString(),
		to: new Date(Date.now() + 730 * day).toISOString(),
		closed: 'true'
	};
	const [spaces, lists] = await Promise.all([
		api<Schemas['BookableSpace'][]>('/bookable-spaces', { fetch }),
		Promise.all(
			family.map((p) =>
				api<Schemas['Booking'][]>(
					`/bookings?${new URLSearchParams({ ...range, person_id: p.id })}`,
					{ fetch }
				)
			)
		)
	]);
	return { spaces, bookings: lists.flat(), wide: true };
};
