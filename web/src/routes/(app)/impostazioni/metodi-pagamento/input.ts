import type { Schemas } from '#lib/api.js';

/** I metodi dell'entità come sono adesso, con questo acceso o spento. */
export const input = (
	e: Schemas['EntityPaymentMethods'],
	code: string,
	on: boolean
): Schemas['PaymentMethodsInput'] => ({
	enabled: e.methods.filter((x) => (x.code === code ? on : x.enabled)).map((x) => x.code),
	iban: e.iban ?? null,
	instructions: e.instructions ?? null
});
