import { api, type Schemas } from '#lib/api.js';
import { details } from '../rate.js';
import { familyLessons } from '../appointments.js';
import { monthOf } from './month.js';
import type { PageLoad } from './$types';

/**
 * Le mie attività: iscrizioni e rate di ogni persona, le prenotazioni (annullate comprese,
 * dall'anno scorso a due anni avanti, come l'elenco di prima) e le lezioni del mese mostrato.
 */
export const load: PageLoad = async ({ fetch, url }) => {
	const month = monthOf(url.searchParams.get('mese'));
	const day = 86_400_000;
	const range = {
		from: new Date(Date.now() - 365 * day).toISOString(),
		to: new Date(Date.now() + 730 * day).toISOString(),
		closed: 'true'
	};
	const [people, bookings, register] = await Promise.all([
		details(fetch),
		api<Schemas['Booking'][]>(`/portal/bookings?${new URLSearchParams(range)}`, { fetch }),
		familyLessons(month, new Date(month.getFullYear(), month.getMonth() + 1, 1), fetch)
	]);
	return { people, bookings, register, month: month.toISOString() };
};
