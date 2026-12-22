import type { Schemas } from '#lib/api.js';
import { money } from '#lib/revenue.js';

/** Il prezzo sulla scheda di un'attività: il testo dell'ente, se c'è, o «da X €»; niente se è nascosto. */
export const offerPrice = (
	o: Pick<Schemas['PortalOffer'], 'base_cents' | 'price_label' | 'price_hidden'>,
	from: (inputs: { amount: string }) => string
): string | undefined =>
	o.price_hidden
		? undefined
		: o.price_label || (o.base_cents ? from({ amount: money(o.base_cents) }) : undefined);
