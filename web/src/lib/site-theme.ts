import type { Schemas } from './api.js';

/**
 * Il tema dell'ente: la tavolozza sposta la tinta delle superfici (`data-palette`, in layout.css), il
 * colore principale prende il posto del blu. Di quel colore si ricavano un tono per il chiaro e uno
 * per lo scuro che si leggono sempre: chi sceglie un giallo non rende illeggibili i pulsanti.
 */
export type SiteTheme = Schemas['SiteTheme'];
export type Palette = SiteTheme['palette'];

export const PALETTES: Palette[] = ['carta', 'neutro', 'mare', 'salvia', 'lavanda', 'rosa'];
export const DEFAULT_THEME: SiteTheme = { palette: 'carta', accent: '#1f45b4', icon: null };

type Rgb = [number, number, number];
const parse = (hex: string): Rgb => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as Rgb;
const format = (c: Rgb) => '#' + c.map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');

/** Contrasto WCAG 2.1 fra due colori `#rrggbb`. */
export function contrast(a: string, b: string): number {
	const luminance = (hex: string) => {
		const [r, g, b] = parse(hex).map((c) => {
			const v = c / 255;
			return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
		});
		return 0.2126 * r + 0.7152 * g + 0.0722 * b;
	};
	const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
	return (hi + 0.05) / (lo + 0.05);
}

/** Il colore avvicinato a `towards` quanto basta per leggersi (4.5:1) su `surface`. */
function readable(color: string, surface: string, towards: string): string {
	const [from, to] = [parse(color), parse(towards)];
	for (let step = 0; step < 20; step++) {
		const mixed = format(from.map((c, i) => c + ((to[i] - c) * step) / 20) as Rgb);
		if (contrast(mixed, surface) >= 4.5) return mixed;
	}
	return towards;
}

// le superfici su cui il colore principale si legge peggio (layout.css): `--selected` nel chiaro,
// `--accent` nello scuro; le altre tavolozze ne cambiano la tinta, non la luminosità
const LIGHT = '#dcd2b9';
const DARK = '#40382f';

/** Il colore principale nei due temi. */
export const tones = (accent: string) => ({
	light: readable(accent, LIGHT, '#000000'),
	dark: readable(accent, DARK, '#ffffff')
});

const CACHE = 'tema-ente';

/** Applica il tema alla pagina e lo ricorda: `app.html` lo rimette prima del primo disegno. */
export function applySiteTheme(theme: SiteTheme) {
	const root = document.documentElement;
	const { light, dark } = tones(theme.accent);
	const custom = theme.accent !== DEFAULT_THEME.accent;
	const look = { palette: theme.palette, light: custom ? light : '', dark: custom ? dark : '' };
	root.dataset.palette = look.palette;
	for (const mode of ['light', 'dark'] as const) {
		if (look[mode]) root.style.setProperty(`--accent-${mode}`, look[mode]);
		else root.style.removeProperty(`--accent-${mode}`);
	}
	localStorage.setItem(CACHE, JSON.stringify(look));
}
