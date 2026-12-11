import { api, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** I filtri dall'indirizzo nei nomi e nei valori dell'API. */
const FILTERS: [string, string][] = [
	['ruolo', 'role'],
	['inquadramento', 'classification'],
	['unita', 'section_id'],
	['cerca', 'q']
];
const RELATIONS: Record<string, string> = { 'in-corso': 'current', conclusi: 'ended' };
const LETTERS: Record<string, string> = { letta: 'read', inviata: 'sent', 'da-emettere': 'todo' };
/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = { persona: 'person', ruolo: 'role', dal: 'from' };

/** Gli incarichi dell'ente: con filtri, ordine e pagine dall'API. */
function engagementsQuery(url: URL) {
	const p = url.searchParams;
	const query = new URLSearchParams();
	for (const [k, name] of FILTERS) if (p.get(k)) query.set(name, p.get(k)!);
	if (RELATIONS[p.get('rapporto') ?? '']) query.set('relation', RELATIONS[p.get('rapporto')!]);
	if (LETTERS[p.get('lettera') ?? '']) query.set('letter', LETTERS[p.get('lettera')!]);
	const sort = p.get('ordine') ?? '';
	const key = SORTS[sort.replace(/^-/, '')];
	if (key) query.set('sort', `${sort.startsWith('-') ? '-' : ''}${key}`);
	return `/engagements?${query}${pageParams(url)}`;
}

export const load: PageLoad = async ({ fetch, url }) => {
	const year = new Date().getFullYear();
	const [engagements, unpaid, structure, roles, batches, thresholds, claims, policies, coverage] =
		await Promise.all([
			api<Schemas['EngagementPage']>(engagementsQuery(url), { fetch }),
			api<Schemas['Compensation'][]>('/compensations?unpaid=true', { fetch }),
			api<Schemas['Structure']>('/structure', { fetch }),
			api<Schemas['StaffRole'][]>('/staff-roles', { fetch }),
			// le distinte le vede solo il tesoriere
			api<Schemas['PayoutBatch'][]>('/payout-batches', { fetch }).catch(() => null),
			api<Schemas['ThresholdRow'][]>(`/staff-thresholds?year=${year}`, { fetch }),
			api<Schemas['ExpenseClaim'][]>('/expense-claims', { fetch }),
			api<Schemas['InsurancePolicy'][]>('/insurance-policies', { fetch }),
			api<Schemas['VolunteerCoverage']>('/volunteer-coverage', { fetch })
		]);
	return {
		engagements,
		unpaid,
		structure,
		roles,
		batches,
		year,
		thresholds,
		claims,
		policies,
		coverage
	};
};
