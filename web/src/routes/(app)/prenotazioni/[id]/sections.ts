import { api, type Schemas } from '#lib/api.js';

/** Le sezioni della pagina (`?sezione=`); la prima è quella senza parametro. */
export const SECTIONS = ['riepilogo', 'pagamenti', 'firme', 'note', 'registro'] as const;
export type Section = (typeof SECTIONS)[number];

/**
 * I pagamenti come nella scheda della persona, solo per l'addebito della prenotazione: anche gli
 * incassi che l'annullo ha liberato, da rimborsare. Li vuole la sezione Pagamenti e il cambio di
 * stato che chiude (il rimborso dopo l'annullo).
 */
export async function paymentsOf(booking: Schemas['Booking'], fetchFn: typeof fetch = fetch) {
	const person = <T>(path: string) =>
		api<T>(`/persons/${booking.person_id}${path}`, { fetch: fetchFn });
	const [charges, payments, credit, family] = await Promise.all([
		person<Schemas['Charge'][]>('/charges'),
		api<Schemas['PersonPayment'][]>(`/bookings/${booking.id}/payments`, { fetch: fetchFn }),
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
	return {
		charges: charges.filter((c) => c.id === booking.charge_id),
		payments,
		credit,
		family
	};
}
