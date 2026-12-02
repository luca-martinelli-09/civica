import { m } from '#lib/paraglide/messages.js';

/** Trattamento fiscale della natura dell'entrata. */
export const treatmentLabel: Record<string, () => string> = {
	institutional: m.treatment_institutional,
	commercial: m.treatment_commercial,
	exempt: m.treatment_exempt,
	excluded: m.treatment_excluded
};

export const money = (cents: number) =>
	(cents / 100).toLocaleString('it-IT', { style: 'currency', currency: 'EUR' });
