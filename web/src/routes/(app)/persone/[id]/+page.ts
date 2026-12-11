import { api, ApiError, type Schemas } from '#lib/api.js';
import { allPages } from '#lib/filters.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params, parent }) => {
	const { me } = await parent();
	const get = <T>(path: string) => api<T>(`/persons/${params.id}${path}`, { fetch });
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
	// il tesseramento: senza il permesso dei soci la sezione non c'è
	const membership = me.hidden_modules.includes('members')
		? null
		: await Promise.all([
				api<Schemas['Member'][]>(`/memberships?include_ended=true&person_id=${params.id}`, {
					fetch
				}),
				api<Schemas['MembershipType'][]>('/membership-types', { fetch })
			])
				.then(([members, types]) => ({ members, types }))
				.catch((e) => {
					if (e instanceof ApiError && e.status === 403) return null;
					throw e;
				});
	// le prenotazioni di un anno prima e uno dopo; senza il modulo o il permesso nessuna
	const year = 365 * 86_400_000;
	const bookings = me.hidden_modules.includes('bookings')
		? []
		: await api<Schemas['Booking'][]>(
				`/bookings?${new URLSearchParams({
					from: new Date(Date.now() - year).toISOString(),
					to: new Date(Date.now() + year).toISOString(),
					person_id: params.id,
					closed: 'true'
				})}`,
				{ fetch }
			).catch((e) => {
				if (e instanceof ApiError && e.status === 403) return [];
				throw e;
			});
	const passes = await get<Schemas['Pass'][]>('/passes');
	// le cose da fare: senza il modulo o il permesso la scheda non c'è
	const tasks = me.hidden_modules.includes('projects')
		? null
		: await api<Schemas['TaskSummary'][]>(`/tasks?person_id=${params.id}`, { fetch }).catch((e) => {
				if (e instanceof ApiError && e.status === 403) return null;
				throw e;
			});
	// incarichi, compensi e rimborsi: senza il modulo o il permesso la sezione non c'è
	const staff = me.hidden_modules.includes('staff')
		? null
		: await Promise.all([
				allPages<Schemas['Engagement']>(`/engagements?person_id=${params.id}`, { fetch }),
				api<Schemas['Compensation'][]>(`/compensations?person_id=${params.id}`, { fetch }),
				api<Schemas['ExpenseClaim'][]>(`/expense-claims?person_id=${params.id}`, { fetch })
			])
				.then(([engagements, compensations, claims]) => ({ engagements, compensations, claims }))
				.catch((e) => {
					if (e instanceof ApiError && e.status === 403) return null;
					throw e;
				});
	// le iscrizioni e le lezioni degli ultimi tre mesi; senza il permesso nessuna
	const forbidden =
		<T>(empty: T) =>
		(e: unknown) => {
			if (e instanceof ApiError && e.status === 403) return empty;
			throw e;
		};
	const enrollments = await get<Schemas['PersonEnrollment'][]>('/enrollments').catch(
		forbidden<Schemas['PersonEnrollment'][]>([])
	);
	const lessons = me.hidden_modules.includes('register')
		? []
		: await get<Schemas['FamilyLesson'][]>(
				`/register?${new URLSearchParams({
					from: new Date(Date.now() - 90 * 86_400_000).toISOString(),
					to: new Date().toISOString()
				})}`
			).catch(forbidden<Schemas['FamilyLesson'][]>([]));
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
