/** Testi modificabili dei modelli: `<!-- testo: nome -->…<!-- /testo -->` (vedi `template_texts.rs`). */
const SECTION = /<!--\s*testo:\s*([^>]*?)\s*-->([\s\S]*?)<!--\s*\/testo\s*-->/g;

export type Section = { name: string; html: string };

export function sections(template: string): Section[] {
	return [...template.matchAll(SECTION)].map(([, name, html]) => ({ name, html: html.trim() }));
}

/** Il modello con i testi sostituiti, per l'anteprima dal vivo. */
export function applySections(template: string, texts: Record<string, string>): string {
	return template.replace(SECTION, (all, name: string) =>
		name in texts ? `<!-- testo: ${name} -->\n${texts[name]}\n<!-- /testo -->` : all
	);
}

const TAGS = new Set([
	'P',
	'BR',
	'DIV',
	'STRONG',
	'B',
	'EM',
	'I',
	'U',
	'UL',
	'OL',
	'LI',
	'H2',
	'H3'
]);

/** L'HTML dell'editor ridotto a quello che il server accetta: tag di formato senza attributi. */
export function cleanRich(html: string): string {
	const doc = new DOMParser().parseFromString(`<div>${html}</div>`, 'text/html');
	const walk = (node: Node): string =>
		[...node.childNodes]
			.map((child) => {
				if (child.nodeType === Node.TEXT_NODE) {
					return (child.textContent ?? '')
						.replaceAll('&', '&amp;')
						.replaceAll('<', '&lt;')
						.replaceAll('>', '&gt;');
				}
				if (child.nodeType !== Node.ELEMENT_NODE) return '';
				const tag = (child as Element).tagName;
				const inner = walk(child);
				if (!TAGS.has(tag)) return inner;
				const name = tag.toLowerCase();
				return name === 'br' ? '<br>' : `<${name}>${inner}</${name}>`;
			})
			.join('');
	return walk(doc.body.firstChild ?? doc.body).trim();
}

/** I campi che si possono inserire nei testi, per tipo di modello. */
export const fields: Record<string, string[]> = {
	letter: [
		'person.full_name',
		'person.first_name',
		'person.last_name',
		'person.tax_code',
		'person.city',
		'org.name',
		'today | date',
		'president_signature',
		'secretary_signature'
	],
	receipt: ['person.full_name', 'org.name', 'receipt.number', 'receipt.date | date'],
	membership_card: ['person.full_name', 'org.name', 'membership.number'],
	ticket: ['person.full_name', 'org.name', 'event.title'],
	loan: ['person.full_name', 'org.name', 'loan.asset'],
	certificate: [
		'person.full_name',
		'person.birth_date | date',
		'org.name',
		'today | date',
		'president_signature',
		'secretary_signature'
	]
};
