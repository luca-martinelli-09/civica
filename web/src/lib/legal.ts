import dpa from '../../../docs/legale/dpa.md?raw';
import terms from '../../../docs/legale/termini-di-servizio.md?raw';

/** Testi legali pubblici, dai file di docs/legale: un indirizzo per documento. */
export const legalDocs: Record<string, string> = { dpa, termini: terms };

/** Un pezzo di testo, in grassetto o no. */
export type Span = { text: string; bold: boolean };
export type Block =
	{ kind: 'h1' | 'h2' | 'p' | 'note'; spans: Span[] } | { kind: 'list'; items: Span[][] };

const spans = (text: string): Span[] =>
	text
		.split('**')
		.map((t, i) => ({ text: t, bold: i % 2 === 1 }))
		.filter((s) => s.text);

/** Il Markdown dei testi legali in blocchi: titoli, note, elenchi e paragrafi, con il grassetto. */
export function blocks(markdown: string): Block[] {
	const out: Block[] = [];
	for (const chunk of markdown.split(/\n\s*\n/)) {
		const lines = chunk.split('\n').filter((l) => l.trim());
		if (!lines.length) continue;
		const first = lines[0];
		if (first.startsWith('# ')) out.push({ kind: 'h1', spans: spans(first.slice(2)) });
		else if (first.startsWith('## ')) out.push({ kind: 'h2', spans: spans(first.slice(3)) });
		else if (first.startsWith('> '))
			out.push({ kind: 'note', spans: spans(lines.map((l) => l.replace(/^>\s?/, '')).join(' ')) });
		else if (first.startsWith('- '))
			out.push({ kind: 'list', items: lines.map((l) => spans(l.replace(/^- /, ''))) });
		else out.push({ kind: 'p', spans: spans(lines.join(' ')) });
	}
	return out;
}
