import { m } from '#lib/paraglide/messages.js';
import { getLocale } from '#lib/paraglide/runtime.js';

/** Trattamento fiscale della natura dell'entrata. */
export const treatmentLabel: Record<string, () => string> = {
	institutional: m.treatment_institutional,
	commercial: m.treatment_commercial,
	exempt: m.treatment_exempt,
	excluded: m.treatment_excluded
};

/** Importo in euro; `|| 0` perché `-0` (un opposto di zero) si scriverebbe «-0,00 €». */
export const money = (cents: number) =>
	((cents || 0) / 100).toLocaleString(getLocale(), { style: 'currency', currency: 'EUR' });

/**
 * Euro scritti in un campo (numero, testo con la virgola, vuoto) in centesimi interi: l'unica
 * conversione dell'app. Vuoto o non numerico vale 0; chi deve distinguere «nessun importo» lo
 * controlla prima (`x == null ? null : toCents(x)`).
 */
export function toCents(euros: number | string | null | undefined): number {
	if (euros == null || euros === '') return 0;
	const n = typeof euros === 'number' ? euros : Number(euros.trim().replace(',', '.'));
	return Number.isFinite(n) ? Math.round(n * 100) : 0;
}
