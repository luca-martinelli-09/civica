import { api, ApiError, type Me, type Schemas, unlessForbidden } from '#lib/api.js';
import { allPages } from '#lib/filters.js';

/** Con che cosa si carica una sezione: la persona, la sessione e il `fetch` del `load` (o nessuno). */
type Ctx = { id: string; me: Me; fetch?: typeof fetch };

const YEAR = 365 * 86_400_000;

/**
 * Prenotazioni e titoli d'ingresso di un altro, per chi non è segreteria né famiglia, sono 404
 * (come per `bookings.index`): la sezione resta, vuota, e il riepilogo non li conta.
 */
const unlessHidden =
	<T>(empty: T) =>
	(e: unknown): T => {
		if (e instanceof ApiError && e.status === 404) return empty;
		return unlessForbidden(empty)(e);
	};

/** I dati di ogni sezione della scheda; le richieste di una sezione partono insieme. */
const loaders = {
	panoramica: async ({ id, fetch }: Ctx) => {
		const get = <T>(path: string) => api<T>(`/persons/${id}${path}`, { fetch });
		const [checks, points, custom, groups, lists] = await Promise.all([
			get<Schemas['Finding'][]>('/checks'),
			get<Schemas['ContactPoint'][]>('/contact-points'),
			get<Schemas['CustomValues']>('/custom'),
			api<Schemas['FieldGroup'][]>('/custom-fields', { fetch }),
			api<Schemas['OptionList'][]>('/option-lists', { fetch })
		]);
		return { checks, points, custom, groups, lists };
	},
	tesseramento: async ({ id, me, fetch }: Ctx) => {
		const [membership, cards] = await Promise.all([
			// senza il permesso dei soci il tesseramento non c'è, restano le tessere
			me.hidden_modules.includes('members')
				? null
				: Promise.all([
						api<Schemas['Member'][]>(`/memberships?include_ended=true&person_id=${id}`, { fetch }),
						api<Schemas['MembershipType'][]>('/membership-types', { fetch })
					])
						.then(([members, types]) => ({ members, types }))
						.catch(unlessForbidden(null)),
			api<Schemas['Card'][]>(`/persons/${id}/cards`, { fetch })
		]);
		return { membership, cards };
	},
	attivita: async ({ id, me, fetch }: Ctx) => {
		const get = <T>(path: string) => api<T>(`/persons/${id}${path}`, { fetch });
		const [standingGroups, passes, enrollments, lessons] = await Promise.all([
			get<Schemas['GroupMember'][]>('/standing-groups'),
			get<Schemas['Pass'][]>('/passes').catch(unlessHidden<Schemas['Pass'][]>([])),
			get<Schemas['PersonEnrollment'][]>('/enrollments').catch(
				unlessForbidden<Schemas['PersonEnrollment'][]>([])
			),
			// le lezioni degli ultimi tre mesi
			me.hidden_modules.includes('register')
				? ([] as Schemas['FamilyLesson'][])
				: get<Schemas['FamilyLesson'][]>(
						`/register?${new URLSearchParams({
							from: new Date(Date.now() - 90 * 86_400_000).toISOString(),
							to: new Date().toISOString()
						})}`
					).catch(unlessForbidden<Schemas['FamilyLesson'][]>([]))
		]);
		return { standingGroups, passes, enrollments, lessons };
	},
	// le prenotazioni di un anno prima e uno dopo; senza il modulo o il permesso nessuna
	prenotazioni: async ({ id, me, fetch }: Ctx) => ({
		bookings: me.hidden_modules.includes('bookings')
			? ([] as Schemas['Booking'][])
			: await api<Schemas['Booking'][]>(
					`/bookings?${new URLSearchParams({
						from: new Date(Date.now() - YEAR).toISOString(),
						to: new Date(Date.now() + YEAR).toISOString(),
						person_id: id,
						closed: 'true'
					})}`,
					{ fetch }
				).catch(unlessHidden<Schemas['Booking'][]>([]))
	}),
	// i prestiti li carica la loro card
	inventario: async () => ({}),
	// dati sanitari: senza il permesso la sezione resta senza righe
	infortuni: async ({ id, fetch }: Ctx) => ({
		injuries: await api<Schemas['InjuryRow'][]>(`/injuries?person_id=${id}`, { fetch }).catch(
			unlessForbidden<Schemas['InjuryRow'][] | null>(null)
		)
	}),
	// incarichi, compensi e rimborsi: senza il modulo o il permesso la sezione non c'è
	collaborazioni: async ({ id, me, fetch }: Ctx) => ({
		staff: me.hidden_modules.includes('staff')
			? null
			: await Promise.all([
					allPages<Schemas['Engagement']>(`/engagements?person_id=${id}`, { fetch }),
					api<Schemas['Compensation'][]>(`/compensations?person_id=${id}`, { fetch }).catch(
						unlessForbidden<Schemas['Compensation'][]>([])
					),
					api<Schemas['ExpenseClaim'][]>(`/expense-claims?person_id=${id}`, { fetch })
				])
					.then(([engagements, compensations, claims]) => ({ engagements, compensations, claims }))
					.catch(unlessForbidden(null))
	}),
	pagamenti: async ({ id, fetch }: Ctx) => {
		const get = <T>(path: string) => api<T>(`/persons/${id}${path}`, { fetch });
		// la famiglia per chi può pagare al posto della persona
		const [charges, payments, credit, family] = await Promise.all([
			get<Schemas['Charge'][]>('/charges'),
			get<Schemas['PersonPayment'][]>('/payments'),
			get<Schemas['Credit'][]>('/credit'),
			get<Schemas['Family']>('/family')
		]);
		return { charges, payments, credit, family };
	},
	documenti: async ({ id, fetch }: Ctx) => {
		const get = <T>(path: string) => api<T>(`/persons/${id}${path}`, { fetch });
		const [documents, issued, consents, kinds] = await Promise.all([
			get<Schemas['PersonDocument'][]>('/documents'),
			get<Schemas['IssuedDocument'][]>('/issued-documents'),
			get<Schemas['PersonConsent'][]>('/consents'),
			api<Schemas['ConsentKind'][]>('/consent-kinds', { fetch })
		]);
		return { documents, issued, consents, kinds };
	},
	famiglia: async ({ id, fetch }: Ctx) => {
		const get = <T>(path: string) => api<T>(`/persons/${id}${path}`, { fetch });
		const [family, relationships, relations, relationshipFields, lists] = await Promise.all([
			get<Schemas['Family']>('/family'),
			get<Schemas['PersonRelationship'][]>('/relationships'),
			get<Schemas['PersonRelation'][]>('/relations'),
			api<Schemas['FieldGroup'][]>('/custom-fields?entity=relationship', { fetch }),
			api<Schemas['OptionList'][]>('/option-lists', { fetch })
		]);
		return { family, relationships, relations, relationshipFields, lists };
	},
	accesso: async ({ id, fetch }: Ctx) => {
		const [access, channels, reviews] = await Promise.all([
			api<Schemas['Access']>(`/persons/${id}/access`, { fetch }),
			api<Schemas['NotificationChannels']>(`/persons/${id}/notification-channels`, { fetch }),
			api<Schemas['DataReviews']>(`/persons/${id}/data-reviews`, { fetch })
		]);
		return { access, channels, reviews };
	},
	storico: async ({ id, me, fetch }: Ctx) => {
		const [tasks, logs, notes] = await Promise.all([
			// le cose da fare: senza il modulo o il permesso la card non c'è
			me.hidden_modules.includes('projects')
				? null
				: api<Schemas['TaskSummary'][]>(`/tasks?person_id=${id}`, { fetch }).catch(
						unlessForbidden(null)
					),
			api<Schemas['ContactLog'][]>(`/contact-logs?person_id=${id}`, { fetch }),
			api<Schemas['NoteItem'][]>(`/parties/${id}/notes`, { fetch })
		]);
		return { tasks, logs, notes };
	},
	// il registro lo carica la sua card
	registro: async () => ({})
};

export type Section = keyof typeof loaders;
export type SectionData = { [S in Section]: Awaited<ReturnType<(typeof loaders)[S]>> };

/** La sezione di `?sezione=`; una sconosciuta è la panoramica. */
export const sectionOf = (url: URL): Section => {
	const asked = url.searchParams.get('sezione');
	return asked && asked in loaders ? (asked as Section) : 'panoramica';
};

/** I dati di una sezione, nella forma in cui la pagina tiene le sezioni caricate. */
export async function loadSection(section: Section, ctx: Ctx): Promise<Partial<SectionData>> {
	return { [section]: await loaders[section](ctx) } as Partial<SectionData>;
}
