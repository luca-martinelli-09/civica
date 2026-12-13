import { api, type Schemas, unlessForbidden } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [booking, spaces, activity, notes, minors] = await Promise.all([
		api<Schemas['Booking']>(`/bookings/${params.id}`, { fetch }),
		api<Schemas['BookableSpace'][]>('/bookable-spaces', { fetch }),
		// il registro è della segreteria: chi non lo vede ha la pagina senza
		api<Schemas['ActivityEntry'][]>(`/bookings/${params.id}/activity`, { fetch }).catch(
			unlessForbidden([])
		),
		// le note sono degli operatori che vedono le persone: chi no, ha la pagina senza
		api<Schemas['NoteItem'][]>(`/bookings/${params.id}/notes`, { fetch }).catch(
			unlessForbidden(null)
		),
		// firme dei tutori e consensi dei minori, per la segreteria: chi non li vede ha la pagina senza
		api<Schemas['MinorSigning'][]>(`/bookings/${params.id}/signatures`, { fetch }).catch(
			unlessForbidden([])
		)
	]);
	// i pagamenti come nella scheda della persona, solo per l'addebito della prenotazione
	const person = <T>(path: string) => api<T>(`/persons/${booking.person_id}${path}`, { fetch });
	const [charges, payments, credit, family] = await Promise.all([
		person<Schemas['Charge'][]>('/charges'),
		person<Schemas['PersonPayment'][]>('/payments'),
		person<Schemas['Credit'][]>('/credit'),
		person<Schemas['Family']>('/family')
	]).catch(
		() =>
			[[], [], [], null] as [
				Schemas['Charge'][],
				Schemas['PersonPayment'][],
				Schemas['Credit'][],
				Schemas['Family'] | null
			]
	);
	const mine = charges.filter((c) => c.id === booking.charge_id);
	const installments = new Set(mine.flatMap((c) => c.installments.map((i) => i.id)));
	return {
		booking,
		space: spaces.find((s) => s.id === booking.space_id),
		spaces,
		activity,
		notes,
		minors,
		charges: mine,
		payments: payments.filter((p) => p.allocations.some((a) => installments.has(a.installment_id))),
		// tutti: annullando, l'incasso perde le ripartizioni sulla prenotazione ma resta da rimborsare
		allPayments: payments,
		credit,
		family
	};
};
