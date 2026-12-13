import { api, type Schemas, unlessForbidden } from '#lib/api.js';
import { allPages } from '#lib/filters.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params, parent }) => {
	const { me } = await parent();
	const get = <T>(path: string) => api<T>(`/persons/${params.id}${path}`, { fetch });
	// tutte le richieste partono insieme, non una dopo l'altra (ognuna sarebbe un giro di rete)
	const hidden = (module: string) => me.hidden_modules.includes(module);
	const year = 365 * 86_400_000;
	const modules = Promise.all([
		// il tesseramento: senza il permesso dei soci la sezione non c'è
		hidden('members')
			? null
			: Promise.all([
					api<Schemas['Member'][]>(`/memberships?include_ended=true&person_id=${params.id}`, {
						fetch
					}),
					api<Schemas['MembershipType'][]>('/membership-types', { fetch })
				])
					.then(([members, types]) => ({ members, types }))
					.catch(unlessForbidden(null)),
		// le prenotazioni di un anno prima e uno dopo; senza il modulo o il permesso nessuna
		hidden('bookings')
			? ([] as Schemas['Booking'][])
			: api<Schemas['Booking'][]>(
					`/bookings?${new URLSearchParams({
						from: new Date(Date.now() - year).toISOString(),
						to: new Date(Date.now() + year).toISOString(),
						person_id: params.id,
						closed: 'true'
					})}`,
					{ fetch }
				).catch(unlessForbidden<Schemas['Booking'][]>([])),
		get<Schemas['Pass'][]>('/passes'),
		// le cose da fare: senza il modulo o il permesso la scheda non c'è
		hidden('projects')
			? null
			: api<Schemas['TaskSummary'][]>(`/tasks?person_id=${params.id}`, { fetch }).catch(
					unlessForbidden(null)
				),
		// incarichi, compensi e rimborsi: senza il modulo o il permesso la sezione non c'è
		hidden('staff')
			? null
			: Promise.all([
					allPages<Schemas['Engagement']>(`/engagements?person_id=${params.id}`, { fetch }),
					api<Schemas['Compensation'][]>(`/compensations?person_id=${params.id}`, { fetch }),
					api<Schemas['ExpenseClaim'][]>(`/expense-claims?person_id=${params.id}`, { fetch })
				])
					.then(([engagements, compensations, claims]) => ({ engagements, compensations, claims }))
					.catch(unlessForbidden(null)),
		// le iscrizioni e le lezioni degli ultimi tre mesi; senza il permesso nessuna
		get<Schemas['PersonEnrollment'][]>('/enrollments').catch(
			unlessForbidden<Schemas['PersonEnrollment'][]>([])
		),
		hidden('register')
			? ([] as Schemas['FamilyLesson'][])
			: get<Schemas['FamilyLesson'][]>(
					`/register?${new URLSearchParams({
						from: new Date(Date.now() - 90 * 86_400_000).toISOString(),
						to: new Date().toISOString()
					})}`
				).catch(unlessForbidden<Schemas['FamilyLesson'][]>([]))
	]);
	// se fallisce prima l'altro gruppo, l'errore di questo non resta senza gestione
	modules.catch(() => {});
	const [
		person,
		family,
		access,
		timeline,
		merges,
		relationships,
		relations,
		custom,
		groups,
		relationshipFields,
		lists,
		documents,
		issued,
		checks,
		standingGroups,
		cards,
		consents,
		kinds,
		charges,
		payments,
		credit,
		points,
		logs,
		notes
	] = await Promise.all([
		get<Schemas['Person']>(''),
		get<Schemas['Family']>('/family'),
		get<Schemas['Access']>('/access'),
		get<Schemas['TimelineItem'][]>('/timeline'),
		get<Schemas['MergeInfo'][]>('/merges'),
		get<Schemas['PersonRelationship'][]>('/relationships'),
		get<Schemas['PersonRelation'][]>('/relations'),
		get<Schemas['CustomValues']>('/custom'),
		api<Schemas['FieldGroup'][]>('/custom-fields', { fetch }),
		api<Schemas['FieldGroup'][]>('/custom-fields?entity=relationship', { fetch }),
		api<Schemas['OptionList'][]>('/option-lists', { fetch }),
		get<Schemas['PersonDocument'][]>('/documents'),
		get<Schemas['IssuedDocument'][]>('/issued-documents'),
		get<Schemas['Finding'][]>('/checks'),
		get<Schemas['GroupMember'][]>('/standing-groups'),
		get<Schemas['Card'][]>('/cards'),
		get<Schemas['PersonConsent'][]>('/consents'),
		api<Schemas['ConsentKind'][]>('/consent-kinds', { fetch }),
		get<Schemas['Charge'][]>('/charges'),
		get<Schemas['PersonPayment'][]>('/payments'),
		get<Schemas['Credit'][]>('/credit'),
		get<Schemas['ContactPoint'][]>('/contact-points'),
		api<Schemas['ContactLog'][]>(`/contact-logs?person_id=${params.id}`, { fetch }),
		api<Schemas['NoteItem'][]>(`/parties/${params.id}/notes`, { fetch })
	]);
	const [membership, bookings, passes, tasks, staff, enrollments, lessons] = await modules;
	return {
		enrollments,
		lessons,
		staff,
		bookings,
		passes,
		membership,
		tasks,
		logs,
		person,
		family,
		access,
		timeline,
		notes,
		merges,
		relationships,
		relations,
		custom,
		groups,
		relationshipFields,
		lists,
		documents,
		issued,
		checks,
		standingGroups,
		cards,
		consents,
		kinds,
		charges,
		payments,
		credit,
		points
	};
};
