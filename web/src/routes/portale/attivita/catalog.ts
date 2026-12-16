import CarIcon from '@lucide/svelte/icons/car';
import DoorOpenIcon from '@lucide/svelte/icons/door-open';
import GraduationCapIcon from '@lucide/svelte/icons/graduation-cap';
import LandmarkIcon from '@lucide/svelte/icons/landmark';
import MapIcon from '@lucide/svelte/icons/map';
import ShapesIcon from '@lucide/svelte/icons/shapes';
import TicketIcon from '@lucide/svelte/icons/ticket';
import TrophyIcon from '@lucide/svelte/icons/trophy';
import UtensilsIcon from '@lucide/svelte/icons/utensils';
import type { Component } from 'svelte';
import { resolve } from '$app/paths';
import type { Schemas } from '#lib/api.js';
import { spaceKinds } from '#lib/booking.js';
import { date } from '#lib/format.js';
import { m } from '#lib/paraglide/messages.js';
import { money } from '#lib/revenue.js';

const icons: Record<string, typeof TicketIcon> = {
	corsi: GraduationCapIcon,
	room: DoorOpenIcon,
	court: TrophyIcon,
	museum: LandmarkIcon,
	tour: MapIcon,
	event: TicketIcon,
	parking: CarIcon,
	restaurant: UtensilsIcon,
	other: ShapesIcon
};
const tints: Record<string, string> = {
	corsi: 'var(--chart-3)',
	event: 'var(--chart-2)',
	room: 'var(--chart-4)',
	court: 'var(--chart-4)',
	tour: 'var(--chart-5)',
	museum: 'var(--chart-1)'
};

/** `corsi` per le attività, altrimenti la tipologia dello spazio. */
export const typeLabel = (type: string) =>
	type === 'corsi' ? m.portal_catalog_courses() : (spaceKinds[type]?.() ?? type);
export const typeIcon = (type: string) => icons[type] ?? ShapesIcon;

/** Quello che `catalog-card.svelte` mostra di una voce. */
export type CatalogItem = {
	href: string;
	kind: string;
	tint: string;
	icon: Component<{ class?: string }>;
	name: string;
	description?: string | null;
	when?: string;
	where?: string | null;
	price?: string;
	action: string;
	featured: boolean;
};

/** Le voci del catalogo (attività, poi spazi ed eventi), prima quelle in primo piano. */
export function catalog(
	offers: Schemas['PortalOffer'][],
	spaces: Schemas['BookableSpace'][]
): { id: string; type: string; item: CatalogItem }[] {
	const look = (type: string) => ({
		kind: typeLabel(type),
		tint: tints[type] ?? 'var(--chart-1)',
		icon: typeIcon(type)
	});
	return [
		...offers.map((o) => ({
			id: o.id,
			type: 'corsi',
			item: {
				...look('corsi'),
				href: resolve('/portale/iscrizione/[id]', { id: o.id }),
				name: o.name,
				description: o.description,
				when:
					o.starts_on && o.ends_on
						? m.portal_offer_period({ from: date(o.starts_on), to: date(o.ends_on) })
						: o.starts_on
							? m.portal_offer_from({ date: date(o.starts_on) })
							: undefined,
				price: o.base_cents ? m.portal_offer_price({ amount: money(o.base_cents) }) : undefined,
				action: m.portal_enroll_action(),
				featured: o.featured
			}
		})),
		...spaces.map((s) => ({
			id: s.id,
			type: s.kind,
			item: {
				...look(s.kind),
				href: `${resolve('/portale/prenota')}?${new URLSearchParams({ spazio: s.code })}`,
				name: s.name,
				description: s.description,
				where: s.location,
				action: m.portal_book_action(),
				featured: s.featured
			}
		}))
	].sort((a, b) => Number(b.item.featured) - Number(a.item.featured));
}
