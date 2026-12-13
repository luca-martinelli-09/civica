<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import { allDay } from '#lib/booking.js';
	import {
		dayOf,
		endOf,
		hhmm,
		hourWindow,
		lanes,
		minuteIn,
		minutes,
		slotStarts,
		spaceOf,
		startOf,
		type Hours,
		type Item
	} from '#lib/booking-calendar.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import CalendarEntry from './calendar-entry.svelte';

	type Column = {
		key: string;
		/** L'intestazione: lo spazio o il giorno. */
		label: string;
		day: string;
		/** Lo spazio della colonna: solo allora i turni liberi aprono la nuova prenotazione. */
		space: { id: string; name: string } | null;
		items: Item<Schemas['Booking']>[];
		/** Le fasce d'apertura, ombreggiate. */
		bands: Hours[];
		/** Dove porta l'intestazione (la vista del giorno), se porta da qualche parte. */
		onheader?: () => void;
	};

	/**
	 * La griglia delle ore, una colonna per spazio (giorno) o per giorno (settimana): le ore chiuse
	 * sono ombreggiate, le prenotazioni che si sovrappongono si affiancano, la riga rossa è adesso.
	 * Nelle colonne di uno spazio ogni turno libero apre la nuova prenotazione con spazio, giorno e
	 * ora; le prenotazioni di tutto il giorno stanno in cima.
	 */
	let {
		columns,
		color,
		mixed = false
	}: {
		columns: Column[];
		color: (space: string) => string;
		/** Le colonne mescolano gli spazi: ogni voce dice il suo. */
		mixed?: boolean;
	} = $props();

	const HOUR = 48;
	let now = $state(new Date());
	$effect(() => {
		const timer = setInterval(() => (now = new Date()), 60_000);
		return () => clearInterval(timer);
	});
	const today = $derived(dayOf(now));

	const span = (i: Item<Schemas['Booking']>, day: string) => {
		const start = minuteIn(startOf(i), day);
		return { start, end: Math.max(minuteIn(endOf(i), day), start + 20) };
	};
	const whole = (i: Item<Schemas['Booking']>) => allDay(startOf(i), endOf(i));
	const view = $derived(
		hourWindow(
			columns.flatMap((c) => c.bands),
			columns.flatMap((c) => c.items.filter((i) => !whole(i)).map((i) => span(i, c.day)))
		)
	);
	const height = $derived((view.to - view.from) * HOUR);
	const y = (min: number) => ((min - view.from * 60) * HOUR) / 60;
	const hours = $derived(Array.from({ length: view.to - view.from }, (_, i) => view.from + i));

	function placed(c: Column) {
		const timed = c.items.filter((i) => !whole(i));
		const spans = timed.map((i) => span(i, c.day));
		return lanes(spans).map((l, n) => {
			const top = Math.max(0, y(spans[n].start));
			const bottom = Math.min(height, y(spans[n].end));
			const width = 100 / l.lanes;
			return {
				item: timed[n],
				style: `top: ${top}px; height: ${Math.max(bottom - top, 18) - 2}px; left: calc(${width * l.lane}% + 2px); width: calc(${width}% - 4px)`
			};
		});
	}
	const newHref = (space: string, day: string, at: number) =>
		`${resolve('/(app)/prenotazioni/nuova')}?spazio=${space}&giorno=${day}&ora=${hhmm(at)}`;
	const key = (i: Item<Schemas['Booking']>) => i.booking?.id ?? `${spaceOf(i)}|${startOf(i)}`;
</script>

<div class="overflow-x-auto rounded-md border bg-card">
	<div
		class="grid w-full"
		style="grid-template-columns: 3.5rem repeat({columns.length}, minmax(0, 1fr)); min-width: calc(3.5rem + {columns.length} * 9rem)"
	>
		<!-- intestazioni -->
		<div class="sticky left-0 z-20 border-b bg-card"></div>
		{#each columns as c (c.key)}
			<div class="flex min-w-0 flex-col border-b border-l">
				{#if c.onheader}
					<button
						type="button"
						class={cn(
							'truncate px-2 py-1.5 text-left text-sm font-medium first-letter:uppercase hover:bg-muted/50',
							c.day === today && 'text-primary'
						)}
						onclick={c.onheader}
					>
						{c.label}
					</button>
				{:else}
					<span class="flex items-center gap-1.5 truncate px-2 py-1.5 text-sm font-medium">
						{#if c.space}
							<span
								class="size-2.5 shrink-0 rounded-full"
								style="background: {color(c.space.id)}"
								aria-hidden="true"
							></span>
						{/if}
						{c.label}
					</span>
				{/if}
				{#each c.items.filter(whole) as i (key(i))}
					<div class="px-1 pb-1">
						<CalendarEntry item={i} color={color(spaceOf(i))} space={mixed} />
					</div>
				{/each}
			</div>
		{/each}

		<!-- le ore -->
		<div class="sticky left-0 z-20 bg-card" style="height: {height}px" aria-hidden="true">
			{#each hours as h, n (h)}
				<span
					class="absolute right-1 -translate-y-1/2 text-[0.6875rem] text-muted-foreground tabular-nums"
					style="top: {n * HOUR}px"
					class:hidden={n === 0}>{hhmm(h * 60)}</span
				>
			{/each}
		</div>
		{#each columns as c (c.key)}
			<section
				class="relative border-l bg-muted/60"
				style="height: {height}px"
				aria-label={c.space && c.label !== c.space.name ? `${c.label}, ${c.space.name}` : c.label}
			>
				{#each c.bands as b, n (n)}
					{@const top = b.all_day ? 0 : Math.max(0, y(minutes(b.from)))}
					{@const bottom = b.all_day ? height : Math.min(height, y(minutes(b.to)))}
					<div
						class="absolute inset-x-0 bg-card"
						style="top: {top}px; height: {Math.max(0, bottom - top)}px"
					></div>
				{/each}
				<!-- le righe delle ore, sopra le fasce -->
				<div
					class="pointer-events-none absolute inset-0"
					style="background-image: linear-gradient(to bottom, var(--border) 1px, transparent 1px); background-size: 100% {HOUR}px"
				></div>
				{#if c.space}
					{@const space = c.space}
					{#each c.bands.filter((b) => !b.all_day) as b, n (n)}
						{#each slotStarts(b) as at (at)}
							{#if at >= view.from * 60}
								<!-- eslint-disable svelte/no-navigation-without-resolve -- newHref viene da resolve() -->
								<a
									href={newHref(space.id, c.day, at)}
									class="group absolute inset-x-0 flex items-start justify-end p-1 text-muted-foreground outline-offset-[-2px] hover:bg-primary/5 focus-visible:bg-primary/5 focus-visible:outline-2 focus-visible:outline-ring"
									style="top: {y(at)}px; height: {(b.slot_minutes * HOUR) / 60}px"
									aria-label={m.bookings_cal_new_at({ space: space.name, time: hhmm(at) })}
								>
									<PlusIcon
										class="size-3.5 opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100"
									/>
								</a>
								<!-- eslint-enable svelte/no-navigation-without-resolve -->
							{/if}
						{/each}
					{/each}
				{/if}
				{#each placed(c) as p (key(p.item))}
					<CalendarEntry
						item={p.item}
						color={color(spaceOf(p.item))}
						mode="block"
						space={mixed}
						style="{p.style}; z-index: 10"
					/>
				{/each}
				{#if c.day === today}
					{@const min = now.getHours() * 60 + now.getMinutes()}
					{#if min >= view.from * 60 && min <= view.to * 60}
						<div
							class="pointer-events-none absolute inset-x-0 z-10 h-0.5 bg-destructive"
							style="top: {y(min)}px"
							role="img"
							aria-label={m.bookings_cal_now({ time: hhmm(min) })}
						>
							<span class="absolute -top-1 -left-1 size-2.5 rounded-full bg-destructive"></span>
						</div>
					{/if}
				{/if}
			</section>
		{/each}
	</div>
</div>
