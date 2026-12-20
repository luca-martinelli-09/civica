import { getLocale } from '#lib/paraglide/runtime.js';

/**
 * I formati di date, orari e numeri, uguali in tutte le pagine. Una data `YYYY-MM-DD` è un giorno
 * del calendario (niente fuso); un istante ISO si mostra nell'ora locale del browser.
 */
const parse = (iso: string | Date) =>
	iso instanceof Date ? iso : new Date(iso.length === 10 ? `${iso}T00:00` : iso);

// l'inglese di `en` scrive «Dec 11, 2026»: quello britannico tiene il giorno prima del mese come it e de
const dayLocale = () => (getLocale() === 'en' ? 'en-GB' : getLocale());

/**
 * 11 dic 2026 (en 11 Dec 2026, de 11. Dez. 2026): l'unico formato del giorno, ovunque. Gli spazi
 * sono indivisibili, così nelle colonne strette una data non va mai a capo a metà.
 */
export const date = (iso: string | Date) =>
	parse(iso)
		.toLocaleDateString(dayLocale(), { day: 'numeric', month: 'short', year: 'numeric' })
		.replace(/\s/g, '\u00a0');

/** 11 dic 2026, 09:45: il giorno di `date` e l'ora di `time`. */
export const dateTime = (iso: string | Date) => `${date(iso)}, ${time(iso)}`;

/** 09:45. */
export const time = (iso: string | Date) =>
	parse(iso).toLocaleTimeString(getLocale(), { timeStyle: 'short' });

/** 1.234 o 1,5: conteggi e quantità. */
export const number = (n: number, digits = 0) =>
	n.toLocaleString(getLocale(), { maximumFractionDigits: digits, minimumFractionDigits: 0 });

/** lunedì 11 dicembre: giorni di calendario e agende. */
export const weekdayDate = (iso: string | Date) =>
	parse(iso).toLocaleDateString(getLocale(), { weekday: 'long', day: 'numeric', month: 'long' });

/** Oggi (o fra `days` giorni) nel fuso del browser, `YYYY-MM-DD`: mai `toISOString`, che è in UTC. */
export const today = (days = 0) => {
	// si sposta il giorno del calendario, non di 24 ore: la notte del cambio d'ora un giorno ne ha 23 o 25
	const d = new Date();
	d.setDate(d.getDate() + days);
	return d.toLocaleDateString('sv');
};

/** Il giorno `YYYY-MM-DD` di un istante nel fuso del browser, lo stesso che mostra `date`. */
export const dayOf = (iso: string) => new Date(iso).toLocaleDateString('sv');
