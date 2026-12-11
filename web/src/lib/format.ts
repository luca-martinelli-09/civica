import { getLocale } from '#lib/paraglide/runtime.js';

/**
 * I formati di date, orari e numeri, uguali in tutte le pagine. Una data `YYYY-MM-DD` è un giorno
 * del calendario (niente fuso); un istante ISO si mostra nell'ora locale del browser.
 */
const parse = (iso: string | Date) =>
	iso instanceof Date ? iso : new Date(iso.length === 10 ? `${iso}T00:00` : iso);

/** 11/12/2026: nelle tabelle e negli elenchi. */
export const date = (iso: string | Date) =>
	parse(iso).toLocaleDateString(getLocale(), { dateStyle: 'short' });

/** 11 dic 2026: nei testi e nelle testate. */
export const longDate = (iso: string | Date) =>
	parse(iso).toLocaleDateString(getLocale(), { dateStyle: 'medium' });

/** 11/12/2026, 09:45. */
export const dateTime = (iso: string | Date) =>
	parse(iso).toLocaleString(getLocale(), { dateStyle: 'short', timeStyle: 'short' });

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
export const today = (days = 0) =>
	new Date(Date.now() + days * 86_400_000).toLocaleDateString('sv');
