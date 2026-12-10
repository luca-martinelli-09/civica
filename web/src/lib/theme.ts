/** Tema dell'interfaccia: chiaro, scuro o quello del sistema; la scelta resta nel browser. */
export type Theme = 'chiaro' | 'scuro' | 'sistema';

const KEY = 'tema';
const system = () => matchMedia('(prefers-color-scheme: dark)');

export function currentTheme(): Theme {
	const t = localStorage.getItem(KEY);
	return t === 'chiaro' || t === 'scuro' ? t : 'sistema';
}

function apply(theme: Theme) {
	const dark = theme === 'scuro' || (theme === 'sistema' && system().matches);
	document.documentElement.classList.toggle('dark', dark);
}

export function setTheme(theme: Theme) {
	if (theme === 'sistema') localStorage.removeItem(KEY);
	else localStorage.setItem(KEY, theme);
	apply(theme);
}

/** Segue il sistema quando la scelta è «sistema»; restituisce la funzione che smette. */
export function followSystem(): () => void {
	const media = system();
	const change = () => apply(currentTheme());
	media.addEventListener('change', change);
	return () => media.removeEventListener('change', change);
}
