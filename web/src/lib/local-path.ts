/**
 * Un indirizzo di ritorno (`?next=`, `?back=`) solo se resta su questo sito: si risolve come lo
 * risolverebbe il browser (che toglie tabulazioni e a capo, per cui `/\t/altro.it` diventerebbe
 * `//altro.it`) e si tiene percorso, query e frammento. Altrimenti `null`.
 */
export function localPath(value: string | null | undefined, origin: string): string | null {
	if (!value || !value.startsWith('/')) return null;
	try {
		const url = new URL(value, origin);
		return url.origin === origin ? `${url.pathname}${url.search}${url.hash}` : null;
	} catch {
		return null;
	}
}
