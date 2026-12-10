import { m } from '#lib/paraglide/messages.js';
import { money } from '#lib/revenue.js';

/** Inquadramenti e compensi degli incarichi, per l'elenco, il modulo e la scheda della persona. */
export const classes: [string, () => string][] = [
	['sport_work', m.staff_sport_work],
	['volunteer', m.staff_volunteer],
	['occasional', m.staff_occasional],
	['employee', m.staff_employee],
	['vat', m.staff_vat]
];
export const classLabel = (c: string) => classes.find(([k]) => k === c)?.[1]() ?? c;
export type Rate = { kind?: string; amount_cents?: number } | null;
export const rateLabel = (r: Rate) =>
	!r?.kind
		? '—'
		: `${money(r.amount_cents ?? 0)} ${r.kind === 'hourly' ? m.staff_per_hour() : r.kind === 'per_lesson' ? m.staff_per_lesson() : m.staff_flat()}`;
