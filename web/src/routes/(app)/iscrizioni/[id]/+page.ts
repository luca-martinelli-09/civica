import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const detail = await api<Schemas['EnrollmentDetail']>(`/enrollments/${params.id}`, { fetch });
	const { offer_id, person_id } = detail.enrollment;
	const person = <T>(path: string) => api<T>(`/persons/${person_id}${path}`, { fetch });
	const [
		offer,
		addons,
		offers,
		spaces,
		assignments,
		activity,
		attendance,
		charges,
		payments,
		credit,
		family
	] = await Promise.all([
		api<Schemas['OfferDetail']>(`/offers/${offer_id}`, { fetch }),
		api<Schemas['Addon'][]>(`/offers/${offer_id}/addons`, { fetch }),
		api<Schemas['Offer'][]>('/offers', { fetch }),
		api<Schemas['Space'][]>('/spaces', { fetch }),
		api<Schemas['StaffAssignment'][]>(`/enrollments/${params.id}/assignments`, { fetch }),
		api<Schemas['ActivityEntry'][]>(`/enrollments/${params.id}/activity`, { fetch }),
		api<Schemas['EnrollmentLessons']>(`/enrollments/${params.id}/attendance`, { fetch }),
		person<Schemas['Charge'][]>('/charges'),
		person<Schemas['PersonPayment'][]>('/payments'),
		person<Schemas['Credit'][]>('/credit'),
		person<Schemas['Family']>('/family')
	]);
	// i pagamenti della persona che toccano gli addebiti di questa iscrizione
	const mine = charges.filter((c) => detail.charge_ids.includes(c.id));
	const installments = new Set(mine.flatMap((c) => c.installments.map((i) => i.id)));
	return {
		detail,
		offer,
		addons,
		offers,
		spaces,
		assignments,
		activity,
		attendance,
		charges: mine,
		payments: payments.filter((p) => p.allocations.some((a) => installments.has(a.installment_id))),
		credit,
		family
	};
};
