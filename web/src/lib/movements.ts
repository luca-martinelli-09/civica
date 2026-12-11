import type { Schemas } from '#lib/api.js';
import { getLocale } from '#lib/paraglide/runtime.js';
import { m } from '#lib/paraglide/messages.js';

/** Le etichette comuni alle tabelle dei movimenti: scheda, prima nota, dettaglio. */

/** Una data (giorno o istante) nel formato breve della lingua. */
export const day = (iso: string) =>
	new Date(iso.length === 10 ? `${iso}T00:00` : iso).toLocaleDateString(getLocale(), {
		dateStyle: 'short'
	});

const methods: Record<string, () => string> = {
	cash: m.payment_method_cash,
	bank_transfer: m.payment_method_bank_transfer,
	pos: m.payment_method_pos,
	check: m.payment_method_check,
	credit: m.payment_method_credit,
	voucher: m.payment_method_voucher,
	card: m.payment_method_card,
	sepa_debit: m.payment_method_sepa,
	other: m.payment_method_other
};
export const methodLabel = (code: string | null | undefined) =>
	code ? (methods[code]?.() ?? code) : '';

export const sources: Record<string, () => string> = {
	payment: m.ledger_source_payment,
	payment_fee: m.ledger_source_fee,
	refund: m.ledger_source_refund,
	compensation: m.ledger_source_compensation,
	expense_claim: m.ledger_source_claim,
	expense: m.ledger_source_expense,
	cash_entry: m.ledger_source_entry,
	cash_transfer: m.ledger_source_transfer
};

export type State = { label: string; variant: 'default' | 'secondary' | 'outline' | 'destructive' };

/** Lo stato di un incasso, con lo stesso badge ovunque. */
export function paymentState(p: Schemas['PersonPayment']): State {
	if (p.void_reason) return { label: m.pay_status_cancelled(), variant: 'outline' };
	if (p.status === 'pending') return { label: m.payment_status_pending(), variant: 'outline' };
	if (p.status === 'failed') return { label: m.payment_status_failed(), variant: 'destructive' };
	if (p.status === 'cancelled') return { label: m.payment_status_cancelled(), variant: 'outline' };
	if (p.reversed_cents >= p.amount_cents && p.reversed_cents > 0)
		return { label: m.pay_status_reversed(), variant: 'outline' };
	if (p.reversed_cents > 0) return { label: m.pay_status_partly_reversed(), variant: 'outline' };
	return { label: m.pay_status_received(), variant: 'secondary' };
}

/** Dove si corregge un movimento che non nasce in prima nota. */
export const elsewhere: Record<string, () => string> = {
	payment_fee: m.ledger_fix_payment,
	refund: m.ledger_fix_payment,
	compensation: m.ledger_fix_staff,
	expense_claim: m.ledger_fix_staff,
	cash_transfer: m.ledger_fix_transfer
};
