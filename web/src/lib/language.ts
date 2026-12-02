import { api } from '#lib/api.js';
import { getLocale, locales, setLocale, type Locale } from '#lib/paraglide/runtime.js';

/** Ogni lingua scritta nella sua lingua. */
export const languageNames: Record<Locale, string> = {
	it: 'Italiano',
	en: 'English',
	de: 'Deutsch'
};

const isLocale = (l: string): l is Locale => (locales as readonly string[]).includes(l);

/** La lingua scelta vale per l'interfaccia (cookie) e per le email dell'account. */
export async function chooseLanguage(locale: string) {
	if (!isLocale(locale)) return;
	await api('/me/locale', { method: 'PUT', body: { locale } });
	setLocale(locale);
}

/** Nel back-office e nel portale vale la lingua dell'account o, se non ne ha scelta una, dell'ente. */
export function applyAccountLanguage(me: { locale?: string | null; tenant_locale: string }) {
	const want = me.locale ?? me.tenant_locale;
	if (isLocale(want) && want !== getLocale()) setLocale(want);
}
