import { api, type Schemas } from '#lib/api.js';

/** Le sezioni della pagina (`?sezione=`); la prima è quella senza parametro. */
export const SECTIONS = ['riepilogo', 'pagamenti', 'firme', 'note', 'registro'] as const;
export type Section = (typeof SECTIONS)[number];

/**
 * I pagamenti come nella scheda della persona, solo per l'addebito della prenotazione; anche
 * tutti gli incassi della persona, perché annullando l'incasso perde le ripartizioni sulla
 * prenotazione ma resta da rimborsare. Li vuole la sezione Pagamenti e il cambio di stato che
 * chiude (il rimborso dopo l'annullo).
 */
export async function paymentsOf(booking: Schemas['Booking'], fetchFn: typeof fetch = fetch) {
	const person = <T>(path: string) =>
		api<T>(`/persons/${booking.person_id}${path}`, { fetch: fetchFn });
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
		charges: mine,
		payments: payments.filter((p) => p.allocations.some((a) => installments.has(a.installment_id))),
		allPayments: payments,
		credit,
		family
	};
}
