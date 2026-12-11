import { api, ApiError, type Schemas } from '#lib/api.js';
import { allPages } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** Un elenco facoltativo: chi non ha il permesso (o il modulo) non lo vede, ma la scheda si apre. */
const optional = <T>(promise: Promise<T[]>) =>
	promise.catch((e) => {
		if (e instanceof ApiError && (e.status === 403 || e.status === 404)) return [] as T[];
		throw e;
	});

export const load: PageLoad = async ({ fetch, params, parent }) => {
	const { me } = await parent();
	const get = <T>(path: string) => api<T>(`/organizations/${params.id}${path}`, { fetch });
	const [
		organization,
		points,
		relations,
		logs,
		notes,
		practices,
		tasks,
		fieldGroups,
		lists,
		members,
		types,
		charges,
		payments
	] = await Promise.all([
		get<Schemas['Organization']>(''),
		get<Schemas['ContactPoint'][]>('/contact-points'),
		get<Schemas['OrganizationLink'][]>('/relations'),
		api<Schemas['ContactLog'][]>(`/contact-logs?organization_id=${params.id}`, { fetch }),
		api<Schemas['NoteItem'][]>(`/parties/${params.id}/notes`, { fetch }),
		optional(allPages<Schemas['Practice']>(`/practices?party_id=${params.id}`, { fetch })),
		me.hidden_modules.includes('projects')
			? Promise.resolve([] as Schemas['TaskSummary'][])
			: optional(api<Schemas['TaskSummary'][]>(`/tasks?organization_id=${params.id}`, { fetch })),
		optional(api<Schemas['FieldGroup'][]>('/custom-fields?entity=organization', { fetch })),
		optional(api<Schemas['OptionList'][]>('/option-lists', { fetch })),
		// ente socio: i rapporti associativi, gli addebiti e gli incassi
		optional(
			api<Schemas['Member'][]>(`/memberships?include_ended=true&person_id=${params.id}`, { fetch })
		),
		optional(api<Schemas['MembershipType'][]>('/membership-types', { fetch })),
		optional(get<Schemas['Charge'][]>('/charges')),
		optional(get<Schemas['PersonPayment'][]>('/payments'))
	]);
	return {
		organization,
		points,
		relations,
		logs,
		notes,
		practices,
		tasks,
		fieldGroups,
		lists,
		members,
		types,
		charges,
		payments
	};
};
