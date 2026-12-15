import { dev } from '$app/env';
import { m } from '#lib/paraglide/messages.js';
import { getLocale } from '#lib/paraglide/runtime.js';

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

/** I metodi di pagamento che un'attività o uno spazio può scegliere, nell'ordine in cui si mostrano;
 * la carta di prova solo in sviluppo, dove ci sono i pagamenti finti. */
export const payMethodCodes = [
	'card',
	'paypal',
	...(dev ? ['card_test'] : []),
	'bank_transfer',
	'cash'
];

/** Si paga subito, sulla pagina di un provider: la prenotazione resta trattenuta finché non si paga. */
export const isOnline = (method: string) =>
	['online', 'card', 'paypal', 'card_test'].includes(method);

/** Come si paga; `online` e `on_site` sono quelli salvati sulla prenotazione. */
export const payMethods: Record<string, () => string> = {
	card: m.booking_pay_card,
	paypal: m.booking_pay_paypal,
	card_test: m.booking_pay_card_test,
	bank_transfer: m.booking_pay_bank,
	cash: m.booking_pay_cash,
	online: m.booking_pay_online,
	on_site: m.booking_pay_on_site
};

/** I metodi per chi li configura: col nome del provider, mentre chi paga legge «Carta». */
export const officeMethods: Record<string, () => string> = { ...payMethods, card: () => 'Stripe' };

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

/** Cosa vuol dire lo stato per chi ha prenotato. */
export const bookingStatusHint: Record<string, () => string> = {
	held: m.booking_hint_held,
	pending: m.booking_hint_pending,
	confirmed: m.booking_hint_confirmed,
	waitlist: m.booking_hint_waitlist,
	rejected: m.booking_hint_rejected,
	cancelled: m.booking_hint_cancelled,
	no_show: m.booking_hint_no_show
};

/** Gli stati in cui la prenotazione vale ancora (o aspetta il posto). */
export const bookingOpen = (status: string) =>
	['held', 'pending', 'confirmed', 'waitlist'].includes(status);

/** «lunedì 15 dicembre, 17:00–18:30» o «… · Tutto il giorno»; l'anno solo se non è questo. */
export function bookingWhen(starts: string, ends: string) {
	const a = new Date(starts);
	const day = a.toLocaleDateString(getLocale(), {
		weekday: 'long',
		day: 'numeric',
		month: 'long',
		...(a.getFullYear() !== new Date().getFullYear() ? { year: 'numeric' } : {})
	});
	if (allDay(starts, ends)) return `${day} · ${m.booking_all_day()}`;
	const t = (iso: string) =>
		new Date(iso).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
	return `${day}, ${t(starts)}–${t(ends)}`;
}

/** Il colore dello stato: confermata verde, da pagare in evidenza, chiuse spente. */
export const bookingTone = (status: string) =>
	status === 'confirmed'
		? ('success' as const)
		: status === 'held'
			? ('warning' as const)
			: status === 'rejected'
				? ('danger' as const)
				: ('muted' as const);

/** I posti liberi, al singolare quando ne resta uno. */
export const placesLeft = (count: number) =>
	count === 1 ? m.booking_place_left_one() : m.booking_places_left({ count });

/** I turni presi, al singolare quando è uno. */
export const turns = (count: number) =>
	count === 1 ? m.booking_turns_one() : m.booking_turns({ count });

/** Le parti del giorno in cui si raggruppano gli orari (`booking-pick.ts`). */
export const dayParts: Record<string, () => string> = {
	morning: m.booking_morning,
	afternoon: m.booking_afternoon,
	evening: m.booking_evening
};
