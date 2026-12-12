import { m } from '#lib/paraglide/messages.js';

/** Gli stati di una prenotazione. */
export const bookingStatus: Record<string, () => string> = {
	held: m.booking_held,
	pending: m.booking_pending,
	confirmed: m.booking_confirmed,
	waitlist: m.booking_waitlist,
	rejected: m.booking_rejected,
	cancelled: m.booking_cancelled,
	no_show: m.booking_no_show
};

/** Come si paga: online (trattenuta finché non si paga) o sul posto. */
export const payMethods: Record<string, () => string> = {
	online: m.booking_pay_online,
	on_site: m.booking_pay_on_site
};

/** Alla cassa: «online» vuol dire trattenuta finché non si registra l'incasso. */
export const deskMethods: Record<string, () => string> = {
	online: m.booking_pay_desk_now,
	on_site: m.booking_pay_desk_later
};

/** La tipologia di uno spazio, solo per mostrarlo. */
export const spaceKinds: Record<string, () => string> = {
	room: m.space_kind_room,
	court: m.space_kind_court,
	museum: m.space_kind_museum,
	tour: m.space_kind_tour,
	event: m.space_kind_event,
	parking: m.space_kind_parking,
	restaurant: m.space_kind_restaurant,
	other: m.space_kind_other
};

/** Lo stato di prenotazione di uno spazio o di un evento. */
export const spaceStatus: Record<string, () => string> = {
	draft: m.space_status_draft,
	published: m.space_status_published,
	hidden: m.space_status_hidden,
	closed: m.space_status_closed,
	cancelled: m.space_status_cancelled
};

/** Lo stato per la tipologia: una sala o un campo in bozza è semplicemente «Non prenotabile». */
export const spaceStatusLabel = (status: string, kind?: string | null) =>
	status === 'draft' && kind !== 'event'
		? m.space_status_not_bookable()
		: (spaceStatus[status]?.() ?? status);

/** Le voci per scegliere lo stato di uno spazio di questa tipologia. */
export const spaceStatusItems = (kind?: string | null) =>
	Object.keys(spaceStatus).map((value) => ({ value, label: spaceStatusLabel(value, kind) }));

/** Quelli che contano di solito: si prenotano, oppure sono eventi in preparazione. */
export const spaceInUse = (s: { booking_status: string; kind?: string | null }) =>
	['published', 'hidden'].includes(s.booking_status) ||
	(s.booking_status === 'draft' && s.kind === 'event');

/** Prenotazione di tutto il giorno (una data senza orario): da mezzanotte a mezzanotte. */
export const allDay = (starts: string, ends: string) => {
	const [a, b] = [new Date(starts), new Date(ends)];
	const midnight = (d: Date) => d.getHours() === 0 && d.getMinutes() === 0;
	return midnight(a) && midnight(b) && b.getTime() - a.getTime() >= 23 * 3_600_000;
};
