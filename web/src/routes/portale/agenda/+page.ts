import { api, type Schemas } from '#lib/api.js';
import { details } from '../rate.js';
import type { Lesson } from '../appointments.js';
import { monthOf } from './month.js';
import type { PageLoad } from './$types';

/**
 * Le mie attività: iscrizioni e rate di ogni persona, le prenotazioni (annullate comprese,
 * dall'anno scorso a due anni avanti, come l'elenco di prima) e le lezioni del mese mostrato.
 */
export const load: PageLoad = async ({ fetch, parent, url }) => {
	const { family } = await parent();
	const month = monthOf(url.searchParams.get('mese'));
	const day = 86_400_000;
	const range = {
		from: new Date(Date.now() - 365 * day).toISOString(),
		to: new Date(Date.now() + 730 * day).toISOString(),
		closed: 'true'
	};
	const lessons = new URLSearchParams({
		from: month.toISOString(),
		to: new Date(month.getFullYear(), month.getMonth() + 1, 1).toISOString()
	});
	const [people, bookings, register] = await Promise.all([
		details(family, fetch),
		Promise.all(
			family.map((p) =>
				api<Schemas['Booking'][]>(
					`/bookings?${new URLSearchParams({ ...range, person_id: p.id })}`,
					{ fetch }
				)
			)
		).then((l) => l.flat()),
		Promise.all(
			family.map((p) =>
				api<Schemas['FamilyLesson'][]>(`/portal/people/${p.id}/register?${lessons}`, {
					fetch
				}).then((l) => l.map((lesson): Lesson => ({ ...lesson, person_id: p.id })))
			)
		).then((l) => l.flat())
	]);
	return { people, bookings, register, month: month.toISOString(), wide: true };
};
