/** Il mese chiesto (`?mese=AAAA-MM`), quello di oggi se manca o non vale. */
export function monthOf(asked: string | null): Date {
	const [y, mo] = (asked ?? '').split('-').map(Number);
	const now = new Date();
	return y && mo >= 1 && mo <= 12
		? new Date(y, mo - 1, 1)
		: new Date(now.getFullYear(), now.getMonth(), 1);
}
