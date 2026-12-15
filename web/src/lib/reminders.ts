import { m } from '#lib/paraglide/messages.js';
import { money } from '#lib/revenue.js';

/** La politica dei solleciti di un'entità: giorni prima e dopo la scadenza, segnalazione e mora. */
export type DunningPolicy = {
	reminders?: { days_before: number }[];
	notices?: { days_after: number }[];
	escalate_after_days?: number | null;
	late_fee?: { after_days: number; amount_cents?: number; percent?: number } | null;
};

/** I tipi d'email di promemoria e solleciti, col loro nome. */
export const reminderTemplates: Record<string, () => string> = {
	'installment-due': m.rem_installment_due,
	'installment-overdue': m.rem_installment_overdue,
	'document-expiring': m.rem_document_expiring,
	'document-expired': m.rem_document_expired
};

/** "7, 30" in numeri interi da 0 in su. */
export const parseDays = (s: string) =>
	s
		.split(/[\s,;]+/)
		.filter(Boolean)
		.map(Number)
		.filter((n) => Number.isInteger(n) && n >= 0);

const daysText = (before: number[], after: number[]) =>
	[
		before.length && m.rem_days_before({ days: before.join(', ') }),
		after.length && m.rem_days_after({ days: after.join(', ') })
	]
		.filter(Boolean)
		.join('; ');

/** I giorni degli avvisi di un tipo di documento: negativi quelli dopo la scadenza. */
export const splitDays = (days: number[]) => ({
	before: days.filter((d) => d >= 0),
	after: days.filter((d) => d < 0).map((d) => -d)
});

/** Quando partono gli avvisi del documento; vuoto se sono spenti. */
export const documentDays = (days: number[]) => {
	const { before, after } = splitDays(days);
	return daysText(before, after);
};

/** Quando partono gli avvisi delle rate, con segnalazione e mora; vuoto se non c'è nulla. */
export const policyText = (p: DunningPolicy | null) =>
	[
		daysText(
			p?.reminders?.map((r) => r.days_before) ?? [],
			p?.notices?.map((n) => n.days_after) ?? []
		),
		p?.escalate_after_days && m.due_policy_escalate({ days: p.escalate_after_days }),
		p?.late_fee &&
			m.due_policy_late_fee({
				amount:
					p.late_fee.percent != null
						? `${p.late_fee.percent}%`
						: money(p.late_fee.amount_cents ?? 0),
				days: p.late_fee.after_days
			})
	]
		.filter(Boolean)
		.join('. ');
