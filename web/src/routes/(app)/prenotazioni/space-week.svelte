<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import { allDay } from '#lib/booking.js';
	import {
		dayOf,
		dropProblem,
		HOLDING,
		instantAt,
		minuteIn,
		movable,
		runLength,
		slotsOf,
		spaceOf,
		startOf,
		type DropProblem,
		type Hours,
		type Item
	} from '#lib/booking-calendar.js';
	import { iso } from '#lib/calendar.js';
	import { date, time } from '#lib/format.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { pointerDrag } from '#lib/pointer-drag.js';
	import { cn } from '#lib/utils.js';
	import CalendarEntry from './calendar-entry.svelte';
	import type { MoveTarget } from './move-dialog.svelte';

	/**
	 * La settimana per spazio: una riga per spazio, una colonna per giorno, le prenotazioni in
	 * ordine d'orario. I giorni senza fasce d'apertura sono ombreggiati; il + apre la nuova
	 * prenotazione con spazio e giorno. Col mouse una prenotazione aperta e non ancora iniziata si
	 * trascina in un'altra casella, allo stesso orario: un altro spazio o un altro giorno.
	 */
	let {
		days,
		spaces,
		items,
		hours,
		color,
		onday,
		onmove
	}: {
		days: Date[];
		spaces: { id: string; name: string; shared_capacity?: number | null }[];
		items: Item<Schemas['Booking']>[];
		hours: Hours[];
		color: (space: string) => string;
		onday: (day: string) => void;
		/** Una prenotazione trascinata e rilasciata in una casella libera. */
		onmove?: (booking: Schemas['Booking'], target: MoveTarget) => void;
	} = $props();

	const today = iso(new Date());
	const cell = (space: string, day: string) =>
		items.filter((i) => spaceOf(i) === space && dayOf(startOf(i)) === day);
	const open = (space: string, day: string) =>
		hours.some((h) => h.space_id === space && h.day === day);
	const key = (i: Item<Schemas['Booking']>) => i.booking?.id ?? `${spaceOf(i)}|${startOf(i)}`;

	// il trascinamento: la prenotazione e la casella d'arrivo, con cosa non va
	type Landing = MoveTarget & { cell: string; problem: DropProblem | null };
	let drag = $state<{ id: string; target: Landing | null } | null>(null);
	const problems: Record<DropProblem, () => string> = {
		past: m.booking_move_past,
		closed: m.booking_move_closed,
		busy: m.booking_move_busy
	};

	/** Allo stesso orario nella casella: i turni delle fasce, le altre prenotazioni, i posti. */
	function landing(b: Schemas['Booking'], space: string, day: string): Landing {
		const own = dayOf(b.starts_at);
		const [start, end] = [minuteIn(b.starts_at, own), minuteIn(b.ends_at, own)];
		const bands = hours.filter((h) => h.space_id === space && h.day === day);
		const slots = runLength(slotsOf(bands), start, end);
		const others =
			b.status === 'waitlist'
				? []
				: cell(space, day)
						.flatMap((i) => (i.booking ? [i.booking] : i.slot!.bookings))
						.filter((o) => o.id !== b.id && HOLDING.includes(o.status))
						.map((o) => ({
							start: minuteIn(o.starts_at, day),
							end: minuteIn(o.ends_at, day),
							party: o.party_size
						}));
		const cap = spaces.find((s) => s.id === space)?.shared_capacity ?? null;
		const at = instantAt(day, start);
		return {
			cell: `${space}|${day}`,
			space_id: space,
			starts_at: at.toISOString(),
			ends_at: instantAt(day, end).toISOString(),
			slots: slots ?? 0,
			problem: dropProblem(
				{ start, end, slots, past: at <= new Date() },
				others,
				b.party_size,
				cap == null ? null : (bands[0]?.capacity ?? cap)
			)
		};
	}

	function grab(e: PointerEvent, b: Schemas['Booking']) {
		pointerDrag(e, {
			move: (ev) => {
				const over = document
					.elementFromPoint(ev.clientX, ev.clientY)
					?.closest<HTMLElement>('[data-cell]');
				const [space, day] = over?.dataset.cell?.split('|') ?? [];
				drag = { id: b.id, target: space ? landing(b, space, day) : null };
			},
			drop: () => {
				const t = drag?.target;
				drag = null;
				if (!t || t.problem || t.cell === `${b.space_id}|${dayOf(b.starts_at)}`) return;
				onmove?.(b, t);
			},
			cancel: () => (drag = null)
		});
	}
	const draggable = (i: Item<Schemas['Booking']>) =>
		onmove && i.booking && movable(i.booking) && !allDay(i.booking.starts_at, i.booking.ends_at)
			? i.booking
			: null;
</script>

<div class="overflow-x-auto rounded-md border bg-card">
	<table class="w-full min-w-max table-fixed border-collapse text-sm">
		<thead>
			<tr>
				<th class="w-40 border-b px-2 py-1.5 text-left font-medium text-muted-foreground">
					{m.spaces_title()}
				</th>
				{#each days as d (iso(d))}
					<th class="w-36 border-b border-l p-0 text-left font-medium">
						<button
							type="button"
							class={cn(
								'w-full px-2 py-1.5 text-left first-letter:uppercase hover:bg-muted/50',
								iso(d) === today && 'text-primary'
							)}
							onclick={() => onday(iso(d))}
						>
							{d.toLocaleDateString(getLocale(), { weekday: 'short', day: 'numeric' })}
						</button>
					</th>
				{/each}
			</tr>
		</thead>
		<tbody>
			{#each spaces as s (s.id)}
				<tr>
					<th scope="row" class="border-b px-2 py-1.5 text-left align-top font-medium">
						<span class="flex items-center gap-1.5">
							<span
								class="size-2.5 shrink-0 rounded-full"
								style="background: {color(s.id)}"
								aria-hidden="true"
							></span>
							<span class="truncate">{s.name}</span>
						</span>
					</th>
					{#each days as d (iso(d))}
						{@const day = iso(d)}
						{@const t = drag?.target?.cell === `${s.id}|${day}` ? drag.target : null}
						<td
							class={cn(
								'border-b border-l p-1 align-top',
								!open(s.id, day) && 'bg-muted/60',
								t && 'outline-2 -outline-offset-2 outline-dashed',
								t && (t.problem ? 'bg-destructive/10 outline-destructive' : 'outline-primary')
							)}
							data-cell={`${s.id}|${day}`}
						>
							<div class="flex min-h-12 flex-col gap-0.5">
								{#if t}
									<span
										class={cn(
											'text-xs font-medium',
											t.problem ? 'text-destructive' : 'text-primary'
										)}
									>
										{time(t.starts_at)}–{time(t.ends_at)}{t.problem
											? ` · ${problems[t.problem]()}`
											: ''}
									</span>
								{/if}
								{#each cell(s.id, day) as i (key(i))}
									{@const b = draggable(i)}
									<CalendarEntry
										item={i}
										color={color(s.id)}
										dragging={!!b && drag?.id === b.id}
										onpointerdown={b ? (e) => grab(e, b) : undefined}
									/>
								{/each}
								<!-- eslint-disable svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
								<a
									href={`${resolve('/(app)/prenotazioni/nuova')}?spazio=${s.id}&giorno=${day}`}
									class="flex items-center justify-center self-start rounded p-1 text-muted-foreground hover:bg-muted hover:text-foreground"
									aria-label={m.bookings_cal_new_on({ space: s.name, day: date(day) })}
									title={m.bookings_new()}
								>
									<PlusIcon class="size-3.5" />
								</a>
								<!-- eslint-enable svelte/no-navigation-without-resolve -->
							</div>
						</td>
					{/each}
				</tr>
			{/each}
		</tbody>
	</table>
</div>
