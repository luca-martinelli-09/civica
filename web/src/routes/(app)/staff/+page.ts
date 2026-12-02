import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const year = new Date().getFullYear();
	const [engagements, unpaid, structure, roles, batches, thresholds, claims, policies, coverage] =
		await Promise.all([
			api<Schemas['Engagement'][]>('/engagements', { fetch }),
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
