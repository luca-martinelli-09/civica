import { page } from '$app/state';

/** Per una fila di schede che scorre di lato: porta al centro quella della pagina aperta. */
export function currentTabInView(node: HTMLElement) {
	void page.url.href;
	const current = node.querySelector<HTMLElement>('[aria-current="page"]');
	if (!current || node.scrollWidth <= node.clientWidth) return;
	node.scrollLeft = current.offsetLeft - (node.clientWidth - current.offsetWidth) / 2;
}
