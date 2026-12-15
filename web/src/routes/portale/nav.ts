import CalendarDaysIcon from '@lucide/svelte/icons/calendar-days';
import CompassIcon from '@lucide/svelte/icons/compass';
import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
import FolderOpenIcon from '@lucide/svelte/icons/folder-open';
import HouseIcon from '@lucide/svelte/icons/house';
import MegaphoneIcon from '@lucide/svelte/icons/megaphone';
import MessageSquareTextIcon from '@lucide/svelte/icons/message-square-text';
import UsersRoundIcon from '@lucide/svelte/icons/users-round';
import WalletIcon from '@lucide/svelte/icons/wallet';
import { resolve } from '$app/paths';
import { m } from '#lib/paraglide/messages.js';

/**
 * Le voci del portale (docs/portale-struttura.md): sul computer tutte nel menu a sinistra, sul
 * telefono le quattro principali nella barra in basso più «Altro», che apre le restanti.
 * `also` sono le pagine che accendono la voce (i dettagli e i vecchi indirizzi).
 */
export type NavItem = {
	href: string;
	label: () => string;
	/** L'etichetta corta della barra in basso, se diversa. */
	short?: () => string;
	icon: typeof HouseIcon;
	also: string[];
	/** Sta nella barra in basso del telefono. */
	bar: boolean;
};

export const items: NavItem[] = [
	{
		href: resolve('/portale'),
		label: m.portal_nav_overview,
		short: m.portal_nav_home,
		icon: HouseIcon,
		also: [],
		bar: true
	},
	{
		href: resolve('/portale/famiglia'),
		label: m.portal_nav_family,
		icon: UsersRoundIcon,
		// le schede delle persone (`/portale/persona/[id]`) e i dati
		also: ['/portale/persona', resolve('/portale/dati')],
		bar: false
	},
	{
		href: resolve('/portale/attivita'),
		label: m.portal_nav_catalog,
		short: m.portal_nav_catalog_short,
		icon: CompassIcon,
		also: [resolve('/portale/iscrizione'), resolve('/portale/prenota')],
		bar: true
	},
	{
		href: resolve('/portale/agenda'),
		label: m.portal_nav_mine,
		short: m.portal_nav_calendar,
		icon: CalendarDaysIcon,
		also: [resolve('/portale/iscrizioni'), resolve('/portale/prenotazioni')],
		bar: true
	},
	{
		href: resolve('/portale/pagamenti'),
		label: m.portal_nav_payments,
		icon: WalletIcon,
		also: [resolve('/portale/730')],
		bar: true
	},
	{
		href: resolve('/portale/documenti'),
		label: m.portal_nav_documents,
		icon: FolderOpenIcon,
		also: [],
		bar: false
	},
	{
		href: resolve('/portale/avvisi'),
		label: m.nav_announcements,
		icon: MegaphoneIcon,
		also: [],
		bar: false
	},
	{
		href: resolve('/portale/comunicazioni'),
		label: m.portal_nav_messages,
		icon: MessageSquareTextIcon,
		also: [],
		bar: false
	}
];

/** «Altro» della barra in basso: le voci che lì non stanno, più il profilo. */
export const more: NavItem = {
	href: resolve('/portale/altro'),
	label: m.portal_nav_more,
	icon: EllipsisIcon,
	also: [
		...items.filter((i) => !i.bar).flatMap((i) => [i.href, ...i.also]),
		resolve('/portale/profilo')
	],
	bar: true
};

export const isActive = (i: NavItem, path: string) => {
	if (i.href === resolve('/portale')) return path === i.href || path === `${i.href}/`;
	return [i.href, ...i.also].some((h) => path === h || path.startsWith(`${h}/`));
};
