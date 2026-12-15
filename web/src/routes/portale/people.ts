/**
 * Il colore di ogni persona della famiglia, sempre lo stesso in tutto il portale (avatar, puntini
 * del calendario, legenda): segue l'ordine di `/portal/family`.
 */
const TINTS = [
	'var(--chart-3)',
	'var(--chart-1)',
	'var(--chart-4)',
	'var(--chart-2)',
	'var(--chart-5)'
];

export const tint = (family: { id: string }[], id: string) => {
	const i = family.findIndex((p) => p.id === id);
	return TINTS[(i < 0 ? 0 : i) % TINTS.length];
};

/** Lo stesso colore, più deciso, per i puntini piccoli (calendario, legenda), leggibile sul chiaro e sullo scuro. */
export const dot = (family: { id: string }[], id: string) =>
	`color-mix(in oklab, ${tint(family, id)} 70%, var(--foreground) 30%)`;
