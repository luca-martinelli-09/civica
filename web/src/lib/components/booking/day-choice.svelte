<script lang="ts">
	import { placesLeft } from '#lib/booking.js';
	import { availability, type Availability } from '#lib/booking-pick.js';
	import { parseDate, today, getLocalTimeZone, type DateValue } from '@internationalized/date';
	import { Calendar as CalendarPrimitive } from 'bits-ui';
	import { api, errorText, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Calendar } from '#lib/components/ui/calendar/index.js';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import { cn } from '#lib/utils.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * La scelta del giorno dai giorni che si prenotano davvero (`/spaces/{id}/days`): con una data
	 * sola è un fatto, senza scelta; fino a dieci un elenco di date; oltre un calendario, coi giorni
	 * prenotabili accesi e un pallino per quanto sono liberi. I giorni pieni restano visibili ma si
	 * scelgono solo con la lista d'attesa. `open` legge dalla pagina pubblica, senza accesso.
	 */
	let {
		space,
		open = false,
		waitlist = false,
		day = $bindable(''),
		// eslint-disable-next-line no-useless-assignment -- valore iniziale del bindable, lo riempie l'effetto
		count = $bindable(null)
	}: {
		space: string;
		open?: boolean;
		waitlist?: boolean;
		day: string;
		/** Quanti giorni si prenotano; `null` mentre legge. */
		count?: number | null;
	} = $props();

	const LIST = 10;
	let days = $state<Schemas['SpaceDay'][] | null>(null);
	let failed = $state<string | null>(null);
	$effect(() => {
		count = days?.length ?? null;
	});
	$effect(() => {
		const s = space;
		days = null;
		failed = null;
		if (!s) return;
		// cambiando spazio, la risposta dello spazio di prima non scrive più
		let stale = false;
		api<Schemas['SpaceDay'][]>(`${open ? '/public' : ''}/spaces/${s}/days`)
			.then((r) => {
				if (stale) return;
				days = r;
				// resta il giorno scelto se si prenota ancora, se no il primo con posti
				const ok = (d: Schemas['SpaceDay']) => d.free > 0 || waitlist;
				if (!r.some((d) => d.day === day && ok(d))) day = (r.find(ok) ?? r[0])?.day ?? '';
			})
			.catch((e) => {
				if (stale) return;
				days = [];
				failed = errorText(e);
			});
		return () => (stale = true);
	});

	const usable = (d: Schemas['SpaceDay']) => d.free > 0 || waitlist;
	const at = (iso: string) => new Date(`${iso}T12:00:00`);
	const long = (iso: string) =>
		at(iso).toLocaleDateString(getLocale(), {
			weekday: 'long',
			day: 'numeric',
			month: 'long',
			year: 'numeric'
		});
	const part = (iso: string, o: Intl.DateTimeFormatOptions) =>
		at(iso).toLocaleDateString(getLocale(), o);
	const todayIso = today(getLocalTimeZone()).toString();
	/** Cosa dire del giorno: pieno (o lista d'attesa), oppure tutto il giorno e quanto è libero. */
	const note = (d: Schemas['SpaceDay']) =>
		d.free === 0
			? waitlist
				? m.booking_slot_waitlist()
				: m.booking_full()
			: [
					d.all_day ? m.booking_all_day() : '',
					d.places_left != null
						? placesLeft(d.places_left)
						: availability(d) === 'few'
							? m.booking_day_few()
							: m.booking_day_open()
				]
					.filter(Boolean)
					.join(' · ');
	const byDay = $derived(new Map((days ?? []).map((d) => [d.day, d])));
	const selected = $derived(day ? parseDate(day) : undefined);
	/** Il pallino della disponibilità, mai da solo: accanto ci sono il testo o l'etichetta, e i
	 * giorni pieni sono barrati. Pieno con la lista d'attesa: un cerchio vuoto. */
	const dot = (d: Schemas['SpaceDay'] | undefined) => {
		const l: Availability | null = d ? availability(d) : null;
		return l === 'open'
			? 'bg-emerald-600'
			: l === 'few'
				? 'bg-amber-500'
				: l === 'full' && waitlist
					? 'ring-1 ring-current ring-inset'
					: 'bg-transparent';
	};
</script>

{#snippet tile(d: Schemas['SpaceDay'], active: boolean)}
	<span
		class={cn('text-xs uppercase', active ? 'text-primary-foreground/80' : 'text-muted-foreground')}
	>
		{d.day === todayIso ? m.booking_today() : part(d.day, { weekday: 'short' })}
	</span>
	<span class="text-2xl leading-none font-semibold tabular-nums">
		{part(d.day, { day: 'numeric' })}
	</span>
	<span class="text-xs">{part(d.day, { month: 'short', year: 'numeric' })}</span>
	<span class="mt-1 flex items-center gap-1.5 text-xs font-normal">
		<span
			class={cn('size-2 shrink-0 rounded-full', active ? 'bg-primary-foreground' : dot(d))}
			aria-hidden="true"
		></span>
		<span class={cn(!usable(d) && 'line-through')}>{note(d)}</span>
	</span>
{/snippet}

{#snippet dayCell({ day: date, outsideMonth }: { day: DateValue; outsideMonth: boolean })}
	{@const iso = date.toString()}
	{@const info = byDay.get(iso)}
	<CalendarPrimitive.Day>
		{#snippet child({ props, selected: on, disabled, unavailable })}
			<div
				{...props}
				aria-label={[
					long(iso),
					iso === todayIso ? m.booking_today() : '',
					info ? note(info) : m.booking_day_unavailable()
				]
					.filter(Boolean)
					.join(', ')}
				class={cn(
					'flex size-(--cell-size) flex-col items-center justify-center gap-1 rounded-md text-sm tabular-nums outline-none select-none',
					'focus-visible:ring-[3px] focus-visible:ring-ring/50',
					on
						? 'bg-primary font-semibold text-primary-foreground'
						: disabled
							? 'text-muted-foreground/60'
							: unavailable
								? 'text-muted-foreground line-through'
								: 'cursor-pointer font-medium hover:bg-muted',
					outsideMonth && !on && 'opacity-50',
					iso === todayIso && !on && 'underline underline-offset-4'
				)}
			>
				{date.day}
				<span
					class={cn(
						'size-1.5 rounded-full',
						disabled || unavailable
							? 'bg-transparent'
							: on && info?.free
								? 'bg-primary-foreground'
								: dot(info)
					)}
					aria-hidden="true"
				></span>
			</div>
		{/snippet}
	</CalendarPrimitive.Day>
{/snippet}

{#if days === null}
	<div class="flex flex-col gap-2" aria-busy="true">
		<Skeleton class="h-5 w-40" />
		<Skeleton class="h-64 w-full max-w-96" />
	</div>
{:else if failed}
	<ErrorAlert message={failed} />
{:else if days.length === 0}
	<p class="text-sm text-muted-foreground">{m.booking_no_dates()}</p>
{:else if days.length === 1}
	<div class="flex flex-col gap-2">
		<span class="text-sm font-medium">{m.booking_date()}</span>
		<div
			class="flex w-36 flex-col items-start gap-0.5 rounded-lg border bg-card p-3"
			role="group"
			aria-label="{long(days[0].day)}, {note(days[0])}"
		>
			{@render tile(days[0], false)}
		</div>
	</div>
{:else if days.length <= LIST}
	<fieldset class="flex flex-col gap-2">
		<legend class="mb-2 text-sm font-medium">{m.booking_dates()}</legend>
		<div class="grid grid-cols-[repeat(auto-fill,minmax(7.5rem,1fr))] gap-2">
			{#each days as d (d.day)}
				{@const active = d.day === day}
				<button
					type="button"
					class={cn(
						'flex min-h-11 flex-col items-start gap-0.5 rounded-lg border p-3 text-left outline-none',
						'focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-60',
						active
							? 'border-primary bg-primary text-primary-foreground'
							: 'bg-card enabled:hover:bg-muted'
					)}
					disabled={!usable(d)}
					aria-pressed={active}
					aria-label="{long(d.day)}, {note(d)}"
					onclick={() => (day = d.day)}
				>
					{@render tile(d, active)}
				</button>
			{/each}
		</div>
	</fieldset>
{:else}
	<fieldset class="flex flex-col gap-2">
		<legend class="mb-2 text-sm font-medium">{m.booking_dates_pick()}</legend>
		<!-- celle di almeno 44 px, che crescono col calendario fino a 52 -->
		<Calendar
			type="single"
			value={selected}
			onValueChange={(d: DateValue | undefined) => d && (day = d.toString())}
			locale={getLocale()}
			weekStartsOn={1}
			preventDeselect
			minValue={parseDate(days[0].day)}
			maxValue={parseDate(days[days.length - 1].day)}
			isDateDisabled={(d: DateValue) => !byDay.has(d.toString())}
			isDateUnavailable={(d: DateValue) => {
				const x = byDay.get(d.toString());
				return !!x && !usable(x);
			}}
			class="@container w-full max-w-96 rounded-lg border p-2 [--cell-size:max(2.75rem,min(3.25rem,calc((100cqw_-_1rem)/7)))]"
			day={dayCell}
		/>
		<ul class="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted-foreground" aria-hidden="true">
			<li class="flex items-center gap-1.5">
				<span class="size-2 rounded-full bg-emerald-600"></span>{m.booking_day_open()}
			</li>
			<li class="flex items-center gap-1.5">
				<span class="size-2 rounded-full bg-amber-500"></span>{m.booking_day_few()}
			</li>
			{#if waitlist}
				<li class="flex items-center gap-1.5">
					<span class="size-2 rounded-full ring-1 ring-current ring-inset"></span>
					{m.booking_slot_waitlist()}
				</li>
			{:else}
				<li class="flex items-center gap-1.5">
					<span class="line-through">31</span>{m.booking_full()}
				</li>
			{/if}
		</ul>
		{#if byDay.get(day)}
			<p class="text-sm first-letter:uppercase" aria-live="polite">
				{[long(day), note(byDay.get(day)!)].filter(Boolean).join(' · ')}
			</p>
		{/if}
	</fieldset>
{/if}
