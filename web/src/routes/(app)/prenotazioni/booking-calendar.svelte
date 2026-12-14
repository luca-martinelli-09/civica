<script lang="ts">
	import type { Snippet } from 'svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import DoorOpenIcon from '@lucide/svelte/icons/door-open';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import ShapesIcon from '@lucide/svelte/icons/shapes';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import type { Schemas } from '#lib/api.js';
	import { allDay, spaceKinds } from '#lib/booking.js';
	import {
		CAL_VIEWS,
		capacityAt,
		colorOf,
		dayOf,
		itemsOf,
		landingAt,
		dragOf,
		spaceOf,
		startOf,
		type CalView,
		type DropProblem,
		type Hours,
		type Item,
		type Landing
	} from '#lib/booking-calendar.js';
	import { days, iso, shift, type View } from '#lib/calendar.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import MonthGrid from '#lib/components/app/month-grid.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import type { FilterField } from '#lib/filters.js';
	import { time, weekdayDate } from '#lib/format.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { pointerDrag } from '#lib/pointer-drag.js';
	import CalendarEntry from './calendar-entry.svelte';
	import MoveDialog, { type MoveTarget } from './move-dialog.svelte';
	import SpaceWeek from './space-week.svelte';
	import TimeGrid from './time-grid.svelte';

	/**
	 * Il calendario delle prenotazioni: giorno (una colonna per spazio), settimana (per giorno o per
	 * spazio) e mese (colori degli spazi, con la legenda). Vista, giorno e filtri stanno
	 * nell'indirizzo; sul telefono giorno e settimana sono un'agenda, col giorno filtrabile per spazio.
	 * Nella griglia e nel mese (non sul telefono) le prenotazioni si trascinano: rilasciando si
	 * conferma. Nel mese su un altro giorno, nello stesso spazio e allo stesso orario.
	 */
	let {
		spaces,
		bookings,
		view,
		anchor,
		span,
		hours,
		switcher
	}: {
		spaces: Schemas['BookableSpace'][];
		bookings: Schemas['BookingPage'];
		view: CalView;
		anchor: Date;
		span: { from: Date; to: Date };
		hours: Hours[];
		/** Tabella o calendario, in testa alla barra. */
		switcher?: Snippet;
	} = $props();

	const q = $derived(page.url.searchParams);
	const bySpace = $derived(q.get('colonne') === 'spazi');

	// gli spazi prenotabili, più quelli delle prenotazioni che non lo sono più: l'ordine dà il colore
	const all = $derived.by(() => {
		const list = spaces.map((s) => ({
			id: s.id,
			name: s.name,
			kind: s.kind as string | null,
			shared_capacity: s.shared_capacity
		}));
		for (const b of bookings.items)
			if (!list.some((s) => s.id === b.space_id))
				list.push({
					id: b.space_id,
					name: b.space_name,
					kind: b.space_kind,
					shared_capacity: null
				});
		return list;
	});
	const color = (id: string) => colorOf(all.findIndex((s) => s.id === id));
	// le colonne: lo spazio scelto, o quelli aperti o prenotati nel periodo (della tipologia scelta)
	// (se nessuno è aperto, tutti: si può comunque prenotare)
	const shown = $derived.by(() => {
		const chosen = q.get('spazio');
		if (chosen) return all.filter((s) => s.id === chosen);
		const kind = all.filter((s) => !q.get('tipo') || s.kind === q.get('tipo'));
		const busy = kind.filter(
			(s) =>
				hours.some((h) => h.space_id === s.id) || bookings.items.some((b) => b.space_id === s.id)
		);
		return busy.length ? busy : kind;
	});
	const items = $derived(
		itemsOf(bookings.items, (b) => {
			const s = all.find((x) => x.id === b.space_id);
			return s ? capacityAt(hours, s, b.starts_at) : null;
		})
	);
	const list = $derived(days(span.from, span.to));
	const onDay = (day: string) => items.filter((i) => dayOf(startOf(i)) === day);

	function open(change: { view?: CalView; day?: string; bySpace?: boolean }) {
		const next = new URLSearchParams(page.url.search); // eslint-disable-line svelte/prefer-svelte-reactivity
		next.set('vista', change.view ?? view);
		next.set('giorno', change.day ?? iso(anchor));
		if (change.bySpace === true) next.set('colonne', 'spazi');
		if (change.bySpace === false) next.delete('colonne');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve()
		goto(`${resolve('/(app)/prenotazioni')}?${next}`, { reset: false });
	}
	const step = (n: number) => open({ day: iso(shift(view as View, anchor, n)) });

	const labels: Record<CalView, () => string> = {
		giorno: m.register_view_day,
		settimana: m.register_view_week,
		mese: m.register_view_month
	};
	const title = $derived.by(() => {
		const locale = getLocale();
		if (view === 'mese')
			return anchor.toLocaleDateString(locale, { month: 'long', year: 'numeric' });
		if (view === 'giorno') return weekdayDate(anchor);
		const last = list[list.length - 1];
		return new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short' }).formatRange(
			span.from,
			last
		);
	});

	const fields = $derived<FilterField[]>([
		{
			key: 'spazio',
			label: m.booking_space(),
			icon: DoorOpenIcon,
			kind: 'select',
			options: spaces.map((s) => ({ value: s.id, label: s.name }))
		},
		{
			key: 'tipo',
			label: m.space_kind(),
			icon: ShapesIcon,
			kind: 'select',
			options: [...new Set([...spaces.map((s) => s.kind), ...bookings.kinds])].map((k) => ({
				value: k,
				label: spaceKinds[k]?.() ?? k
			}))
		},
		// le annullate restano fuori finché non si chiedono, come nella tabella
		{
			key: 'stato',
			label: m.bookings_filter_status(),
			icon: CircleDotIcon,
			kind: 'select',
			fixed: true,
			default: ['active'],
			options: [
				{ value: 'active', label: m.bookings_filter_active() },
				{ value: 'closed', label: m.bookings_filter_closed() },
				{ value: 'tutti', label: m.bookings_filter_all() }
			]
		}
	]);

	// l'agenda del telefono: uno spazio alla volta, o tutti
	let agendaSpace = $state('');
	const agendaDays = $derived(
		list
			.map((d) => ({
				day: iso(d),
				items: onDay(iso(d)).filter((i) => !agendaSpace || spaceOf(i) === agendaSpace)
			}))
			.filter((d) => view === 'giorno' || d.items.length)
	);
	const key = (i: Item<Schemas['Booking']>) => i.booking?.id ?? `${spaceOf(i)}|${startOf(i)}`;
	// lo spostamento trascinato, da confermare
	let moving = $state<{ booking: Schemas['Booking']; target: MoveTarget } | null>(null);
	const onmove = (booking: Schemas['Booking'], target: MoveTarget) =>
		(moving = { booking, target });

	// nel mese: trascinata su un altro giorno, stesso spazio e stesso orario
	let monthDrag = $state<{ id: string; day: string; target: Landing | null } | null>(null);
	const problems: Record<DropProblem, () => string> = {
		past: m.booking_move_past,
		closed: m.booking_move_closed,
		busy: m.booking_move_busy
	};
	function grab(e: PointerEvent, b: Schemas['Booking']) {
		const cap = all.find((s) => s.id === b.space_id)?.shared_capacity ?? null;
		pointerDrag(e, {
			move: (ev) => {
				const day = document
					.elementFromPoint(ev.clientX, ev.clientY)
					?.closest<HTMLElement>('[data-day]')?.dataset.day;
				monthDrag = {
					id: b.id,
					day: day ?? '',
					target: day ? landingAt(b, b.space_id, day, hours, items, cap) : null
				};
			},
			drop: () => {
				const d = monthDrag;
				monthDrag = null;
				if (!d?.target || d.target.problem || d.day === dayOf(b.starts_at)) return;
				onmove(b, d.target);
			},
			cancel: () => (monthDrag = null)
		});
	}
	const draggable = (i: Item<Schemas['Booking']>) => dragOf(i, allDay);
	const newHref = (day: string, space?: string) =>
		`${resolve('/(app)/prenotazioni/nuova')}?giorno=${day}${space ? `&spazio=${space}` : ''}`;
</script>

<!-- una riga sola su schermo largo: vista, giorni, periodo, data, opzioni e «Filtro» -->
<FilterBar {fields} search={false}>
	{#snippet lead()}
		{@render switcher?.()}
		<div role="group" aria-label={m.register_view()} class="flex rounded-md border p-0.5">
			{#each CAL_VIEWS as v (v)}
				<Button
					size="sm"
					variant={v === view ? 'secondary' : 'ghost'}
					aria-pressed={v === view}
					onclick={() => open({ view: v })}
				>
					{labels[v]()}
				</Button>
			{/each}
		</div>
		<div class="flex items-center gap-1">
			<Button
				variant="outline"
				size="icon-sm"
				aria-label={m.register_previous()}
				onclick={() => step(-1)}
			>
				<ChevronLeftIcon />
			</Button>
			<span
				class="min-w-28 text-center text-sm font-medium tabular-nums first-letter:uppercase"
				aria-live="polite">{title}</span
			>
			<Button
				variant="outline"
				size="icon-sm"
				aria-label={m.register_next()}
				onclick={() => step(1)}
			>
				<ChevronRightIcon />
			</Button>
		</div>
		<Button variant="ghost" size="sm" onclick={() => open({ day: iso(new Date()) })}>
			{m.register_today()}
		</Button>
		<DatePicker
			class="w-auto max-sm:hidden"
			value={iso(anchor)}
			required
			aria-label={m.bookings_cal_pick_day()}
			onValueChange={(d) => d && open({ day: d })}
		/>
		{#if view === 'settimana'}
			<Button
				variant={bySpace ? 'secondary' : 'outline'}
				size="sm"
				class="max-md:hidden"
				aria-pressed={bySpace}
				onclick={() => open({ bySpace: !bySpace })}
			>
				{m.bookings_cal_by_space()}
			</Button>
		{/if}
	{/snippet}
</FilterBar>

{#if view !== 'giorno' && !(view === 'settimana' && bySpace) && shown.length > 1}
	<ul class="flex flex-wrap gap-x-4 gap-y-1 text-sm" aria-label={m.spaces_title()}>
		{#each shown as s (s.id)}
			<li class="flex items-center gap-1.5">
				<span class="size-3 rounded-sm" style="background: {color(s.id)}" aria-hidden="true"></span>
				{s.name}
			</li>
		{/each}
	</ul>
{/if}

{#if view === 'mese'}
	<MonthGrid
		from={span.from}
		to={span.to}
		month={anchor.getMonth()}
		{items}
		at={startOf}
		{key}
		onday={(day) => open({ view: 'giorno', day })}
		mark={(day) => {
			const t = monthDrag?.day === day ? monthDrag.target : null;
			return t
				? {
						label: `${time(t.starts_at)}–${time(t.ends_at)}${t.problem ? ` · ${problems[t.problem]()}` : ''}`,
						bad: !!t.problem
					}
				: null;
		}}
	>
		{#snippet entry(i)}
			{@const d = draggable(i)}
			{@const b = d.booking}
			<CalendarEntry
				item={i}
				color={color(spaceOf(i))}
				space
				dragging={!!b && monthDrag?.id === b.id}
				stuck={d.reason}
				onpointerdown={b ? (e) => grab(e, b) : undefined}
			/>
		{/snippet}
	</MonthGrid>
{:else}
	<div class="max-md:hidden">
		{#if view === 'giorno'}
			<TimeGrid
				{color}
				{onmove}
				columns={shown.map((s) => ({
					key: s.id,
					label: s.name,
					day: iso(anchor),
					space: s,
					items: items.filter((i) => spaceOf(i) === s.id),
					bands: hours.filter((h) => h.space_id === s.id)
				}))}
			/>
		{:else if bySpace}
			<SpaceWeek
				days={list}
				spaces={shown}
				{items}
				{hours}
				{color}
				{onmove}
				onday={(day) => open({ view: 'giorno', day })}
			/>
		{:else}
			{@const one = shown.length === 1 ? shown[0] : null}
			<TimeGrid
				{color}
				{onmove}
				mixed={!one}
				columns={list.map((d) => ({
					key: iso(d),
					label: d.toLocaleDateString(getLocale(), { weekday: 'short', day: 'numeric' }),
					day: iso(d),
					space: one,
					items: onDay(iso(d)),
					bands: hours.filter((h) => h.day === iso(d) && shown.some((s) => s.id === h.space_id)),
					onheader: () => open({ view: 'giorno', day: iso(d) })
				}))}
			/>
		{/if}
	</div>

	<!-- sul telefono: l'agenda -->
	<div class="flex flex-col gap-3 md:hidden">
		{#if view === 'giorno' && shown.length > 1}
			<Choice
				aria-label={m.booking_space()}
				items={[
					{ value: '', label: m.bookings_cal_all_spaces() },
					...shown.map((s) => ({ value: s.id, label: s.name }))
				]}
				bind:value={agendaSpace}
			/>
		{/if}
		{#each agendaDays as d (d.day)}
			<section class="flex flex-col gap-2">
				<h2 class="text-sm font-medium text-muted-foreground first-letter:uppercase">
					{weekdayDate(d.day)}
				</h2>
				{#if d.items.length}
					<ul class="flex flex-col gap-1 rounded-md border bg-card p-1">
						{#each d.items as i (key(i))}
							<li>
								<CalendarEntry
									item={i}
									color={color(spaceOf(i))}
									space={!agendaSpace}
									style="padding-block: 0.5rem; font-size: 0.875rem"
								/>
							</li>
						{/each}
					</ul>
				{:else}
					<p class="flex items-center justify-between gap-2 text-sm text-muted-foreground">
						{m.bookings_empty_title()}
						<Button variant="outline" size="sm" href={newHref(d.day, agendaSpace)}>
							<PlusIcon data-icon="inline-start" />
							{m.bookings_new()}
						</Button>
					</p>
				{/if}
			</section>
		{:else}
			<EmptyState compact title={m.bookings_none_period()} />
		{/each}
	</div>
{/if}

<MoveDialog
	booking={moving?.booking ?? null}
	target={moving?.target}
	{spaces}
	onclose={() => (moving = null)}
/>
