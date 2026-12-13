import type { Schemas } from '#lib/api.js';

/**
 * La pagina che ospita un widget in un iframe può adattarne l'altezza a quella del contenuto: il
 * widget le manda `{type: 'gestionale-widget', height}` a ogni cambio. Da usare in un `$effect`.
 */
export function fitParent(main: HTMLElement | undefined): (() => void) | undefined {
	if (!main || window.parent === window) return;
	const send = () =>
		window.parent.postMessage({ type: 'gestionale-widget', height: main.scrollHeight + 24 }, '*');
	const observer = new ResizeObserver(send);
	observer.observe(main);
	send();
	return () => observer.disconnect();
}

/** Il codice da incollare nel sito per un widget (`/widget/...`), con l'altezza che si adatta. */
export function embedCode(path: string, title: string): string {
	const origin = location.origin;
	const safeTitle = title
		.replaceAll('&', '&amp;')
		.replaceAll('"', '&quot;')
		.replaceAll('<', '&lt;')
		.replaceAll('>', '&gt;');
	return (
		`<iframe id="gestionale-widget" src="${origin}${path}" title="${safeTitle}" style="width:100%;height:600px;border:0" loading="lazy"></iframe>\n` +
		`<script>addEventListener('message', (e) => { if (e.origin === '${origin}' && e.data?.type === 'gestionale-widget') document.getElementById('gestionale-widget').style.height = e.data.height + 'px'; });<` +
		`/script>`
	);
}

/** Angoli del widget. */
export const widgetRadius: Record<string, string> = {
	none: '0rem',
	small: '0.375rem',
	medium: '0.75rem',
	large: '1.25rem'
};

/** Caratteri del widget: `system` è quello del sistema di chi guarda. */
export const widgetFonts: Record<string, string> = {
	sans: "'Source Sans 3 Variable', sans-serif",
	serif: "Georgia, 'Times New Roman', serif",
	system: 'system-ui, sans-serif'
};

/** Luminanza relativa WCAG di `#rrggbb`. */
function luminance(hex: string): number {
	const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
	const lin = c.map((x) => (x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4));
	return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
}

/** Rapporto di contrasto WCAG fra due colori `#rrggbb`. */
export function contrast(a: string, b: string): number {
	const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
	return (x + 0.05) / (y + 0.05);
}

/** Il testo più leggibile sopra un colore, come fa il server. */
export const textOn = (color: string) =>
	contrast(color, '#ffffff') >= contrast(color, '#1f1d1a') ? '#ffffff' : '#1f1d1a';

/** Il widget dell'anteprima dalle impostazioni (`?w=` in JSON), non salvato. */
export function previewWidget(json: string | null): Schemas['Widget'] {
	// un indirizzo scritto a mano o tagliato non deve rompere la pagina: si mostra il widget base
	let w: Partial<Schemas['WidgetInput']> = {};
	try {
		const parsed: unknown = JSON.parse(json ?? '{}');
		if (parsed && typeof parsed === 'object') w = parsed as Partial<Schemas['WidgetInput']>;
	} catch {
		// resta il widget base
	}
	const hex = (v: unknown, fallback: string) =>
		typeof v === 'string' && /^#[0-9a-fA-F]{6}$/.test(v) ? v : fallback;
	const pick = <K extends string>(v: unknown, allowed: Record<K, unknown>, fallback: K): K =>
		typeof v === 'string' && v in allowed ? (v as K) : fallback;
	const given = (w.style ?? {}) as Partial<Schemas['WidgetStyle']>;
	const style: Schemas['WidgetStyle'] = {
		...given,
		primary: hex(given.primary, '#161616'),
		background: hex(given.background, '#ffffff'),
		radius: pick(given.radius, widgetRadius, 'medium'),
		font: pick(given.font, widgetFonts, 'sans'),
		title: given.title === true
	};
	return {
		id: '',
		code: 'anteprima',
		name: typeof w.name === 'string' ? w.name : '',
		kind: typeof w.kind === 'string' ? w.kind : 'events',
		target: typeof w.target === 'string' ? w.target : null,
		style,
		text_on_primary: textOn(style.primary)
	};
}
