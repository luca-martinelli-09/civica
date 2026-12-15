import { api, type Schemas, unlessForbidden } from '#lib/api.js';
import type { PageLoad } from './$types';
import { paymentsOf, SECTIONS, type Section } from './sections.js';

/**
 * La prenotazione e ciò che serve a testata e schede (spazi, note e firme, per i contatori), più
 * i dati della sola sezione aperta: i pagamenti o il registro. Cambiando sezione si rifà il load.
 */
export const load: PageLoad = async ({ fetch, params, url }) => {
	const asked = url.searchParams.get('sezione');
	const section = (SECTIONS.find((s) => s === asked) ?? 'riepilogo') as Section;
	const [booking, spaces, notes, minors] = await Promise.all([
		api<Schemas['Booking']>(`/bookings/${params.id}`, { fetch }),
		api<Schemas['BookableSpace'][]>('/bookable-spaces', { fetch }),
		// le note sono degli operatori che vedono le persone: chi no, ha la pagina senza
		api<Schemas['NoteItem'][]>(`/bookings/${params.id}/notes`, { fetch }).catch(
			unlessForbidden(null)
		),
		// firme dei tutori e consensi dei minori, per la segreteria: chi non li vede ha la pagina senza
		api<Schemas['MinorSigning'][]>(`/bookings/${params.id}/signatures`, { fetch }).catch(
			unlessForbidden([])
		)
	]);
	const [money, activity, tags] = await Promise.all([
		section === 'pagamenti' ? paymentsOf(booking, fetch) : null,
		// il registro è della segreteria: chi non lo vede ha la sezione vuota
		section === 'registro'
			? api<Schemas['ActivityEntry'][]>(`/bookings/${params.id}/activity`, { fetch }).catch(
					unlessForbidden([])
				)
			: null,
		// i tag già usati, suggeriti nella modifica del riepilogo: senza, il campo funziona lo stesso
		section === 'riepilogo' ? api<string[]>('/booking-tags', { fetch }).catch(() => []) : []
	]);
	return {
		booking,
		space: spaces.find((s) => s.id === booking.space_id),
		spaces,
		notes,
		minors,
		section,
		money,
		activity,
		tags
	};
};
