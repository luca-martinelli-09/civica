import { api, type Schemas } from '#lib/api.js';
import type PayDialog from '#lib/components/app/pay-dialog.svelte';
import { today } from '#lib/format.js';

/** Una rata ancora da pagare, con la persona e quanto manca. */
export type Due = {
	id: string;
	description: string;
	due_date: string;
	left: number;
	person: Schemas['PortalPerson'];
	offer_id: string | null;
	overdue: boolean;
};

/** Le rate aperte delle persone, dalla più vicina. */
export const dues = (details: Schemas['PortalDetail'][]): Due[] =>
	details
		.flatMap((d) =>
			d.charges
				.filter((c) => !c.cancelled)
				.flatMap((c) =>
					c.installments
						.filter((i) => !i.cancelled && i.paid_cents < i.amount_cents)
						.map((i) => ({
							id: i.id,
							description: c.description,
							due_date: i.due_date,
							left: i.amount_cents - i.paid_cents,
							person: d.person,
							offer_id: c.offer_id ?? null,
							overdue: i.due_date < today()
						}))
				)
		)
		.sort((a, b) => a.due_date.localeCompare(b.due_date));

/** Il pagamento online delle rate scelte, con carta o PayPal: porta alla pagina del pagamento, da
 * cui si torna a `back` (di base la pagina di adesso) con l'esito. */
export async function checkout(ids: string[], method: string, back = location.pathname) {
	const c = await api<Schemas['Checkout']>('/portal/pay', {
		method: 'POST',
		body: { installment_ids: ids, method, return_to: back } satisfies Schemas['PortalPay']
	});
	location.assign(c.checkout_url);
}

/** Chiede come pagare le rate scelte, con tutti i metodi attivi per quelle. */
export async function payRates(dialog: PayDialog, ids: string[]) {
	const options = await api<Schemas['PaymentOptions']>(
		`/portal/payment-options?installments=${ids.join(',')}`
	);
	await dialog.ask(options, (method) => checkout(ids, method));
}

/** I dettagli (iscrizioni, rate, incassi) di ogni persona della famiglia. */
export const details = (family: Schemas['PortalPerson'][], fetch: typeof globalThis.fetch) =>
	Promise.all(family.map((p) => api<Schemas['PortalDetail']>(`/portal/people/${p.id}`, { fetch })));
