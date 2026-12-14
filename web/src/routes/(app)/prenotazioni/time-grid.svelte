<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import { allDay } from '#lib/booking.js';
	import {
		dayOf,
		dropProblem,
		endOf,
		hhmm,
		HOLDING,
		hourWindow,
		instantAt,
		lanes,
		minuteIn,
		minutes,
		dragOf,
		moveTo,
		resizeTo,
		slotsOf,
		slotStarts,
		spaceOf,
		startOf,
		type DropProblem,
		type Hours,
		type Item,
		type Span
	} from '#lib/booking-calendar.js';
	import { m } from '#lib/paraglide/messages.js';
	import { pointerDrag } from '#lib/pointer-drag.js';
	import { cn } from '#lib/utils.js';
	import CalendarEntry from './calendar-entry.svelte';
	import type { MoveTarget } from './move-dialog.svelte';

	type Column = {
		key: string;
		/** L'intestazione: lo spazio o il giorno. */
		label: string;
		day: string;
		/** Lo spazio della colonna: solo allora i turni liberi aprono la nuova prenotazione. */
		space: { id: string; name: string; shared_capacity?: number | null } | null;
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
	 * ora; le prenotazioni di tutto il giorno stanno in cima. Col mouse una prenotazione aperta e
	 * non ancora iniziata si trascina in un altro orario o colonna (un altro spazio nel giorno, un
	 * altro giorno nella settimana) e si allunga dal bordo in basso: l'arrivo si vede, segnato se
	 * è chiuso o occupato, e rilasciando `onmove` chiede conferma.
	 */
	let {
		columns,
		color,
		mixed = false,
		onmove
	}: {
		columns: Column[];
		color: (space: string) => string;
		/** Le colonne mescolano gli spazi: ogni voce dice il suo. */
		mixed?: boolean;
		/** Una prenotazione trascinata e rilasciata in un posto libero. */
		onmove?: (booking: Schemas['Booking'], target: MoveTarget) => void;
	} = $props();

	const HOUR = 48;
	let grid = $state<HTMLElement>();
	// la larghezza del riquadro, e se le colonne ci stanno (se no scorre di lato)
	let frame = $state(0);
	const wide = $derived(!!grid && frame > 0 && grid.scrollWidth > frame + 1);
	const head = $derived(wide ? 'sticky' : 'sticky top-(--page-header,0px)');

	// all'apertura (e cambiando giorni o spazi) la pagina scende all'ora attuale o alla prima
	// prenotazione, se sono fuori vista
	let shownFor = '';
	$effect(() => {
		const k = columns.map((c) => c.key).join('|');
		if (!grid || k === shownFor) return;
		shownFor = k;
		const g = grid;
		requestAnimationFrame(() => {
			const marks = [
				...g.querySelectorAll<HTMLElement>('[data-now], section[data-col] > a[title]')
			];
			const tops = marks.map((e) => e.getBoundingClientRect().top);
			if (!tops.length) return;
			const top = g.querySelector('[data-now]') ? tops[0] : Math.min(...tops);
			if (top > 0 && top < innerHeight - 80) return;
			scrollBy({ top: top - innerHeight / 3 });
		});
	});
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
			const across = `left: calc(${width * l.lane}% + 2px); width: calc(${width}% - 4px)`;
			const tall = Math.max(bottom - top, 18) - 2;
			return {
				item: timed[n],
				style: `top: ${top}px; height: ${tall}px; ${across}`,
				// la maniglia per allungarla, sul bordo in basso
				handle: `top: ${top + tall - 6}px; height: 8px; ${across}`
			};
		});
	}

	// il trascinamento: la prenotazione, e dove arriverebbe (colonna, minuti, turni, cosa non va)
	type Landing = Span & { col: number; slots: number | null; problem: DropProblem | null };
	let drag = $state<{ id: string; target: Landing | null } | null>(null);
	const problems: Record<DropProblem, () => string> = {
		past: m.booking_move_past,
		closed: m.booking_move_closed,
		busy: m.booking_move_busy
	};
	const minuteAt = (col: number, clientY: number) => {
		const top = grid?.querySelector(`[data-col="${col}"]`)?.getBoundingClientRect().top ?? 0;
		return view.from * 60 + ((clientY - top) * 60) / HOUR;
	};
	const spaceIn = (c: Column, b: Schemas['Booking']) => c.space?.id ?? b.space_id;

	/** L'arrivo nella colonna: i turni e le altre prenotazioni del suo spazio, i posti se ne ha. */
	function landing(
		col: number,
		b: Schemas['Booking'],
		pick: (slots: Span[]) => Span & { slots: number | null }
	): Landing {
		const c = columns[col];
		const space = spaceIn(c, b);
		const bands = c.bands.filter((h) => h.space_id === space);
		const t = pick(slotsOf(bands));
		// la lista d'attesa non occupa niente: conta solo l'orario
		const others =
			b.status === 'waitlist'
				? []
				: c.items
						.flatMap((i) => (i.booking ? [i.booking] : i.slot!.bookings))
						.filter((o) => o.id !== b.id && o.space_id === space && HOLDING.includes(o.status))
						.map((o) => ({
							start: minuteIn(o.starts_at, c.day),
							end: minuteIn(o.ends_at, c.day),
							party: o.party_size
						}));
		const band = bands.find((h) => minutes(h.from) <= t.start && t.start < minutes(h.to));
		const capacity =
			c.space?.id === space && c.space.shared_capacity != null
				? (band?.capacity ?? c.space.shared_capacity)
				: null;
		const past = instantAt(c.day, t.start) <= new Date();
		return {
			...t,
			col,
			problem: dropProblem({ ...t, past }, others, b.party_size, capacity)
		};
	}

	function grab(e: PointerEvent, col: number, b: Schemas['Booking'], mode: 'move' | 'resize') {
		const day = columns[col].day;
		const [start, end] = [minuteIn(b.starts_at, day), minuteIn(b.ends_at, day)];
		const offset = minuteAt(col, e.clientY) - start;
		pointerDrag(e, {
			move: (ev) => {
				const over = document
					.elementFromPoint(ev.clientX, ev.clientY)
					?.closest<HTMLElement>('[data-col]');
				const to = mode === 'resize' ? col : over ? Number(over.dataset.col) : null;
				const at = to == null ? 0 : minuteAt(to, ev.clientY);
				drag = {
					id: b.id,
					target:
						to == null
							? null
							: landing(to, b, (slots) =>
									mode === 'resize'
										? resizeTo(slots, start, at, end)
										: moveTo(slots, at - offset, end - start)
								)
				};
			},
			drop: () => {
				const t = drag?.target;
				drag = null;
				if (!t || t.problem || t.slots == null) return;
				const c = columns[t.col];
				const space = spaceIn(c, b);
				if (space === b.space_id && c.day === day && t.start === start && t.end === end) return;
				onmove?.(b, {
					space_id: space,
					starts_at: instantAt(c.day, t.start).toISOString(),
					ends_at: instantAt(c.day, t.end).toISOString(),
					slots: t.slots
				});
			},
			cancel: () => (drag = null)
		});
	}
	const draggable = (i: Item<Schemas['Booking']>) =>
		onmove ? dragOf(i, allDay) : { booking: undefined, reason: undefined };
	const newHref = (space: string, day: string, at: number) =>
		`${resolve('/(app)/prenotazioni/nuova')}?spazio=${space}&giorno=${day}&ora=${hhmm(at)}`;
	const key = (i: Item<Schemas['Booking']>) => i.booking?.id ?? `${spaceOf(i)}|${startOf(i)}`;
</script>

<!-- scorre di lato solo se le colonne non ci stanno: se no scorre la pagina, e le intestazioni
     restano in vista sotto la sua testata -->
<div
	class={cn(
		'isolate rounded-md border bg-card',
		wide ? 'overflow-x-auto overflow-y-hidden' : 'overflow-clip'
	)}
	bind:clientWidth={frame}
>
	<div
		class="grid w-full"
		bind:this={grid}
		style="grid-template-columns: 3.5rem repeat({columns.length}, minmax(0, 1fr)); min-width: calc(3.5rem + {columns.length} * 9rem)"
	>
		<!-- intestazioni -->
		<div class={cn('left-0 z-30 border-b bg-card', head)}></div>
		{#each columns as c (c.key)}
			<div class={cn('z-30 flex min-w-0 flex-col border-b border-l bg-card', head)}>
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
				<!-- la prima ora sotto il bordo, le altre a cavallo della loro riga -->
				<span
					class={cn(
						'absolute right-1 text-[0.6875rem] text-muted-foreground tabular-nums',
						n === 0 ? 'mt-0.5' : '-translate-y-1/2'
					)}
					style="top: {n * HOUR}px">{hhmm(h * 60)}</span
				>
			{/each}
		</div>
		{#each columns as c, ci (c.key)}
			<section
				class="relative border-l bg-muted/60"
				data-col={ci}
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
					{@const d = draggable(p.item)}
					{@const b = d.booking}
					<CalendarEntry
						item={p.item}
						color={color(spaceOf(p.item))}
						mode="block"
						space={mixed}
						style="{p.style}; z-index: 10"
						dragging={!!b && drag?.id === b.id}
						stuck={d.reason}
						onpointerdown={b ? (e) => grab(e, ci, b, 'move') : undefined}
					/>
					{#if b && drag?.id !== b.id}
						<div
							class="absolute z-20 cursor-ns-resize"
							style={p.handle}
							aria-hidden="true"
							onpointerdown={(e) => grab(e, ci, b, 'resize')}
						></div>
					{/if}
				{/each}
				{#if drag?.target?.col === ci}
					{@const t = drag.target}
					<div
						class={cn(
							'pointer-events-none absolute inset-x-0.5 z-30 truncate rounded border-2 border-dashed px-1.5 py-0.5 text-xs font-medium',
							t.problem
								? 'border-destructive bg-destructive/10 text-destructive'
								: 'border-primary bg-primary/10'
						)}
						style="top: {y(t.start)}px; height: {Math.max(y(t.end) - y(t.start), 18)}px"
					>
						<!-- su fondo pieno, per leggerla sopra la prenotazione che copre -->
						<span class="rounded bg-card px-1 shadow-sm"
							>{hhmm(t.start)}–{hhmm(t.end)}{t.problem ? ` · ${problems[t.problem]()}` : ''}</span
						>
					</div>
				{/if}
				{#if c.day === today}
					{@const min = now.getHours() * 60 + now.getMinutes()}
					{#if min >= view.from * 60 && min < view.to * 60}
						<div
							class="pointer-events-none absolute inset-x-0 z-[25] h-0.5 bg-destructive"
							style="top: {y(min)}px"
							role="img"
							data-now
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
