import { error } from '@sveltejs/kit';
import { api, ApiError, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Una prenotazione della famiglia, con i pagamenti del suo addebito (e le ricevute). */
export const load: PageLoad = async ({ fetch, params, parent }) => {
	let detail: Schemas['PortalBooking'];
	try {
		detail = await api<Schemas['PortalBooking']>(`/portal/bookings/${params.id}`, { fetch });
	} catch (e) {
		if (e instanceof ApiError && e.status === 404) error(404);
		throw e;
	}
	const b = detail.booking;
	const { family } = await parent();
	const person = family.find((p) => p.id === b.person_id);
	const money = b.charge_id
		? await api<Schemas['PortalDetail']>(`/portal/people/${b.person_id}`, { fetch })
		: null;
	const charge = money?.charges.find((c) => c.id === b.charge_id);
	const installments = new Set(charge?.installments.map((i) => i.id) ?? []);
	const payments = (money?.payments ?? []).filter((p) =>
		p.allocations.some((a) => installments.has(a.installment_id))
	);
	// il già incassato sulle rate dell'addebito di chi ha prenotato (le quote degli altri a parte)
	const paid = payments
		.filter((p) => p.status === 'succeeded')
		.flatMap((p) => p.allocations)
		.filter((a) => installments.has(a.installment_id))
		.reduce((s, a) => s + a.amount_cents, 0);
	return { detail, person, payments, paid };
};
