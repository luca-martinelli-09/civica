<script lang="ts">
	import BanIcon from '@lucide/svelte/icons/ban';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import ClockIcon from '@lucide/svelte/icons/clock';
	import HourglassIcon from '@lucide/svelte/icons/hourglass';
	import UserXIcon from '@lucide/svelte/icons/user-x';
	import UsersIcon from '@lucide/svelte/icons/users';
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import { allDay, bookingStatus } from '#lib/booking.js';
	import { dayOf, type Item, type Undraggable } from '#lib/booking-calendar.js';
	import { time } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';

	/**
	 * Una voce del calendario: una prenotazione, che apre la sua pagina, o un turno di uno spazio
	 * coi posti (presi su quanti, in lista d'attesa), che apre la tabella di quello spazio e giorno.
	 * Lo stato si vede dal colore e dall'icona, e si legge nell'etichetta. `block` riempie il
	 * riquadro della griglia delle ore, `line` è una riga di un elenco.
	 */
	let {
		item,
		color,
		mode = 'line',
		space = false,
		style,
		dragging = false,
		stuck,
		onpointerdown
	}: {
		item: Item<Schemas['Booking']>;
		/** Il colore dello spazio. */
		color: string;
		mode?: 'block' | 'line';
		/** Mostra anche lo spazio (settimana e mese, dove gli spazi si mescolano). */
		space?: boolean;
		style?: string;
		/** Si sta trascinando: resta al suo posto, sbiadita, e non intralcia il puntatore. */
		dragging?: boolean;
		/** Nel calendario non si trascina: il perché, nel suggerimento. */
		stuck?: Undraggable;
		/** Si trascina (nel calendario, col mouse). */
		onpointerdown?: (e: PointerEvent) => void;
	} = $props();

	const icons: Record<string, typeof ClockIcon> = {
		confirmed: CircleCheckIcon,
		held: ClockIcon,
		pending: ClockIcon,
		waitlist: HourglassIcon,
		cancelled: BanIcon,
		rejected: BanIcon,
		no_show: UserXIcon
	};
	const CLOSED = ['cancelled', 'rejected', 'no_show'];

	const b = $derived(item.booking);
	const s = $derived(item.slot);
	const at = $derived((b ?? s)!);
	const whole = $derived(allDay(at.starts_at, at.ends_at));
	const when = $derived(whole ? m.booking_all_day() : `${time(at.starts_at)}–${time(at.ends_at)}`);
	const spaceName = $derived(b ? b.space_name : (s?.bookings[0]?.space_name ?? ''));
	const what = $derived(
		b
			? b.person_name
			: [
					m.bookings_cal_seats({ taken: s!.seats, total: s!.capacity }),
					s!.waitlist ? m.bookings_cal_waitlist({ count: s!.waitlist }) : ''
				]
					.filter(Boolean)
					.join(' · ')
	);
	const status = $derived(b ? (bookingStatus[b.status]?.() ?? b.status) : '');
	const label = $derived([when, what, spaceName, status].filter(Boolean).join(' · '));
	const why: Record<Undraggable, () => string> = {
		started: m.booking_drag_started,
		closed: m.booking_drag_closed,
		all_day: m.booking_drag_all_day,
		shared: m.booking_drag_shared
	};
	const title = $derived(
		onpointerdown
			? `${label} · ${m.booking_move_drag()}`
			: stuck
				? `${label} · ${why[stuck]()}`
				: label
	);
	const Icon = $derived(b ? (icons[b.status] ?? CircleCheckIcon) : UsersIcon);
	const day = $derived(dayOf(at.starts_at));
	// il turno coi posti apre le sue prenotazioni nella tabella
	const href = $derived(
		b
			? resolve('/(app)/prenotazioni/[id]', { id: b.id })
			: `${resolve('/(app)/prenotazioni')}?spazio=${at.space_id}&dal=${day}&al=${day}`
	);
	const closed = $derived(b && CLOSED.includes(b.status));
	const holding = $derived(b && ['held', 'pending'].includes(b.status));
	const queued = $derived(b?.status === 'waitlist');
	const full = $derived(s && s.seats >= s.capacity);
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- href viene da resolve() -->
<a
	{href}
	aria-label={label}
	{title}
	draggable="false"
	{onpointerdown}
	style="--space: {color}; {style ?? ''}"
	class={cn(
		'flex min-w-0 gap-1.5 overflow-hidden rounded border border-l-4 border-transparent text-xs text-neutral-900 outline-offset-2 hover:brightness-95 focus-visible:outline-2 focus-visible:outline-ring',
		queued || closed ? 'bg-card text-foreground' : 'bg-(--space)',
		holding && 'border-dashed border-neutral-600',
		queued && 'border-dotted border-neutral-500',
		closed && 'text-muted-foreground line-through',
		// nel riquadro le righe non si stringono: quelle che non ci stanno restano nascoste sotto
		mode === 'block'
			? 'absolute flex-col gap-0 px-1.5 py-1 leading-4 *:shrink-0'
			: 'items-baseline px-1 py-0.5',
		'border-l-(--space)',
		onpointerdown && 'cursor-grab',
		dragging && 'pointer-events-none opacity-40'
	)}
>
	<span class={cn('flex min-w-0 items-center gap-1', mode === 'line' && 'shrink-0')}>
		<Icon class="size-3 shrink-0" aria-hidden="true" />
		<span class="shrink-0 tabular-nums">{whole ? '' : time(at.starts_at)}</span>
	</span>
	<span
		class={cn('min-w-0 truncate', (b ? !closed : true) && 'font-medium', full && 'font-semibold')}
	>
		{what}
	</span>
	{#if space}<span class="min-w-0 truncate opacity-75">{spaceName}</span>{/if}
	{#if mode === 'block' && status}<span class="truncate opacity-75">{status}</span>{/if}
</a>
<!-- eslint-enable svelte/no-navigation-without-resolve -->
