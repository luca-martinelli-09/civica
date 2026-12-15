import { api, type Schemas, unlessForbidden } from '#lib/api.js';
import { details } from './rate.js';
import type { PageLoad } from './$types';

/** La home: per ogni persona iscrizioni e rate, documenti, prossime lezioni e prenotazioni. */
export const load: PageLoad = async ({ fetch, parent }) => {
	const { family } = await parent();
	const now = new Date();
	const days = (n: number) => new Date(now.getTime() + n * 86_400_000).toISOString();
	const each = <T>(path: (id: string) => string) =>
		Promise.all(family.map((p) => api<T>(path(p.id), { fetch }))).then((l) => l.flat());
	const lessons = new URLSearchParams({ from: now.toISOString(), to: days(14) });
	const [people, docs, register, bookings, conduct, engagements, issued] = await Promise.all([
		details(family, fetch),
		Promise.all(
			family.map((p) =>
				api<Schemas['PortalDocuments']>(`/portal/people/${p.id}/documents`, { fetch }).then((d) =>
					d.documents.map((doc) => ({ ...doc, person: p }))
				)
			)
		).then((l) => l.flat()),
		Promise.all(
			family.map((p) =>
				api<Schemas['FamilyLesson'][]>(`/portal/people/${p.id}/register?${lessons}`, {
					fetch
				}).then((l) => l.map((lesson) => ({ ...lesson, person_id: p.id })))
			)
		).then((l) => l.flat()),
		each<Schemas['Booking']>(
			(id) =>
				`/bookings?${new URLSearchParams({ from: now.toISOString(), to: days(60), person_id: id })}`
		),
		// incarichi e codice di condotta sono un di più: se non rispondono, la home resta
		api<Schemas['PortalConduct'][]>('/portal/conduct', { fetch }).catch(unlessForbidden([])),
		api<Schemas['Engagement'][]>('/portal/engagements', { fetch }).catch(unlessForbidden([])),
		Promise.all(
			family.map((p) =>
				api<Schemas['IssuedDocument'][]>(`/portal/people/${p.id}/issued-documents`, {
					fetch
				}).then((l) => l.map((doc) => ({ ...doc, person: p })))
			)
		).then((l) => l.flat())
	]);
	return { people, docs, register, bookings, conduct, engagements, issued };
};
