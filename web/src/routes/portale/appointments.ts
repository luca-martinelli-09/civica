import { resolve } from '$app/paths';
import { api, type Schemas } from '#lib/api.js';
import { bookingOpen } from '#lib/booking.js';

/** Un impegno della famiglia nel calendario: una lezione del registro o una prenotazione. */
export type Appointment = {
	id: string;
	kind: 'lesson' | 'booking';
	title: string;
	person_id: string;
	starts_at: string;
	ends_at: string;
	href: string;
};

export type Lesson = Schemas['FamilyLesson'] & { person_id: string };

/** Le lezioni di tutta la famiglia in un periodo, ognuna con la sua persona. */
export const familyLessons = (from: Date, to: Date, fetch: typeof globalThis.fetch) =>
	api<Schemas['FamilyPersonLessons'][]>(
		`/portal/lessons?${new URLSearchParams({ from: from.toISOString(), to: to.toISOString() })}`,
		{ fetch }
	).then((people) =>
		people.flatMap((p) => p.lessons.map((l): Lesson => ({ ...l, person_id: p.person_id })))
	);

/**
 * Lezioni (non annullate) e prenotazioni (aperte) insieme, in ordine di inizio. La lezione apre
 * l'iscrizione della persona a quel corso, se c'è, altrimenti la sua scheda.
 */
export function appointments(
	lessons: Lesson[],
	bookings: Schemas['Booking'][],
	details: Schemas['PortalDetail'][]
): Appointment[] {
	const enrollment = (l: Lesson) =>
		details
			.find((d) => d.person.id === l.person_id)
			?.enrollments.find((e) => e.offer_name === l.offer_name);
	return [
		...lessons
			.filter((l) => !l.state_label)
			.map((l) => {
				const e = enrollment(l);
				return {
					id: `l-${l.id}-${l.person_id}`,
					kind: 'lesson' as const,
					title: l.offer_name,
					person_id: l.person_id,
					starts_at: l.starts_at,
					ends_at: l.ends_at,
					href: e
						? resolve('/portale/iscrizioni/[id]', { id: e.id })
						: resolve('/portale/persona/[id]', { id: l.person_id })
				};
			}),
		...bookings
			.filter((b) => bookingOpen(b.status))
			.map((b) => ({
				id: `b-${b.id}`,
				kind: 'booking' as const,
				title: b.space_name,
				person_id: b.person_id,
				starts_at: b.starts_at,
				ends_at: b.ends_at,
				href: resolve('/portale/prenotazioni/[id]', { id: b.id })
			}))
	].sort((a, b) => a.starts_at.localeCompare(b.starts_at));
}
