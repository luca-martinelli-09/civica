import { api, type Schemas, unlessForbidden } from '#lib/api.js';
import { familyLessons } from './appointments.js';
import { catalog } from './attivita/catalog.js';
import { details } from './rate.js';
import type { PageLoad } from './$types';

/** La home: per ogni persona iscrizioni e rate, documenti, prossime lezioni e prenotazioni. */
export const load: PageLoad = async ({ fetch, parent }) => {
	const { family } = await parent();
	const now = new Date();
	const days = (n: number) => new Date(now.getTime() + n * 86_400_000);
	const range = new URLSearchParams({ from: now.toISOString(), to: days(60).toISOString() });
	const [
		people,
		documents,
		register,
		bookings,
		conduct,
		engagements,
		announcements,
		offers,
		spaces,
		signup,
		gaps,
		applications,
		cards
	] = await Promise.all([
		details(fetch),
		api<Schemas['FamilyDocuments']>('/portal/documents', { fetch }),
		familyLessons(now, days(14), fetch),
		api<Schemas['Booking'][]>(`/portal/bookings?${range}`, { fetch }),
		// incarichi e codice di condotta sono un di più: se non rispondono, la home resta
		api<Schemas['PortalConduct'][]>('/portal/conduct', { fetch }).catch(unlessForbidden([])),
		api<Schemas['Engagement'][]>('/portal/engagements', { fetch }).catch(unlessForbidden([])),
		// il primo piano è un di più: se non risponde, la home resta, senza
		api<Schemas['PortalAnnouncement'][]>('/portal/announcements', { fetch }).catch(() => []),
		api<Schemas['PortalOffer'][]>('/portal/offers', { fetch }).catch(() => []),
		api<Schemas['BookableSpace'][]>('/bookable-spaces?portal=true', { fetch }).catch(() => []),
		// i dati da aggiungere o da completare sono un di più: se non rispondono, la home resta
		api<Schemas['PendingSignup'] | null>('/portal/family-signup', { fetch }).catch(() => null),
		api<Schemas['ProfileGaps'][]>('/portal/profile-gaps', { fetch }).catch(() => []),
		// l'invito a fare domanda di ammissione è un di più: se non risponde, la home resta
		api<Schemas['PortalMembershipApplications']>('/portal/membership-applications', {
			fetch
		}).catch(() => null),
		// le tessere di tutta la famiglia, ognuna con la sua persona; se non rispondono, la home resta
		Promise.all(
			family.map(async (person) => {
				const path = `/portal/people/${person.id}/cards`;
				const cards = await api<Schemas['PortalCard'][]>(path, { fetch }).catch(() => []);
				return cards.map((card) => ({ card, person }));
			})
		)
	]);
	/** I documenti di un tipo, ognuno con la sua persona. */
	const each = <T>(pick: (d: Schemas['FamilyPersonDocuments']) => T[]) =>
		documents.people.flatMap((d) => {
			const person = family.find((p) => p.id === d.person_id);
			return person ? pick(d).map((doc) => ({ ...doc, person })) : [];
		});
	return {
		people,
		signup,
		gaps,
		// l'invito solo a chi non è socio e non ha domande, di nessuno della famiglia
		inviteMember:
			!!applications?.types.length &&
			applications.people.every((p) => !p.member_of.length && !p.pending.length),
		cards: cards.flat(),
		docs: each((d) => d.documents),
		issued: each((d) => d.issued),
		register,
		bookings,
		conduct,
		engagements,
		announcements: announcements.filter((a) => a.featured),
		featured: catalog(
			offers.filter((o) => o.featured),
			spaces.filter((s) => s.featured)
		)
	};
};
