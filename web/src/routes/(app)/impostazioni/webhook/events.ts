import { m } from '#lib/paraglide/messages.js';

/** I nomi degli eventi dei webhook, per l'elenco e il modulo. */
export const events: Record<string, () => string> = {
	'booking.time': m.wh_event_booking_time,
	'booking.created': m.wh_event_booking_created,
	'booking.updated': m.wh_event_booking_updated,
	'booking.cancelled': m.wh_event_booking_cancelled,
	'enrollment.created': m.wh_event_enrollment_created,
	'enrollment.status_changed': m.wh_event_enrollment_status,
	'payment.succeeded': m.wh_event_payment,
	'person.created': m.wh_event_person
};
