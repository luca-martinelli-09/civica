<script lang="ts">
	import { placesLeft } from '#lib/booking.js';
	import { parseDate, type DateValue } from '@internationalized/date';
	import { api, type Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Calendar } from '#lib/components/ui/calendar/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * La scelta del giorno dai giorni che si prenotano davvero (`/spaces/{id}/days`): con una data
	 * sola è un fatto, senza scelta; fino a dieci un elenco coi posti rimasti; oltre un calendario
	 * coi giorni prenotabili accesi. I giorni pieni restano scelti solo con la lista d'attesa.
	 * `open` legge dalla pagina pubblica, senza accesso.
	 */
	let {
		space,
		open = false,
		waitlist = false,
		day = $bindable('')
	}: { space: string; open?: boolean; waitlist?: boolean; day: string } = $props();

	const LIST = 10;
	let days = $state<Schemas['SpaceDay'][] | null>(null);
	$effect(() => {
		const s = space;
		days = null;
		if (!s) return;
		api<Schemas['SpaceDay'][]>(`${open ? '/public' : ''}/spaces/${s}/days`)
			.then((r) => {
				days = r;
				// resta il giorno scelto se si prenota ancora, se no il primo con posti
				const ok = (d: Schemas['SpaceDay']) => d.free > 0 || waitlist;
				if (!r.some((d) => d.day === day && ok(d))) day = (r.find(ok) ?? r[0])?.day ?? '';
			})
			.catch(() => (days = []));
	});

	const usable = (d: Schemas['SpaceDay']) => d.free > 0 || waitlist;
	const long = (iso: string) =>
		new Date(`${iso}T12:00:00`).toLocaleDateString(getLocale(), {
			weekday: 'long',
			day: 'numeric',
			month: 'long',
			year: 'numeric'
		});
	const note = (d: Schemas['SpaceDay']) =>
		d.free === 0
			? waitlist
				? m.booking_slot_waitlist()
				: m.booking_full()
			: [
					d.all_day ? m.booking_all_day() : '',
					d.places_left != null ? placesLeft(d.places_left) : ''
				]
					.filter(Boolean)
					.join(' · ');
	const byDay = $derived(new Map((days ?? []).map((d) => [d.day, d])));
	const selected = $derived(day ? parseDate(day) : undefined);
</script>

{#if days === null}
	<!-- in lettura -->
{:else if days.length === 0}
	<p class="text-sm text-muted-foreground">{m.booking_no_dates()}</p>
{:else if days.length === 1}
	<div class="flex flex-col gap-0.5">
		<span class="text-sm font-medium">{m.booking_date()}</span>
		<span class="first-letter:uppercase">{long(days[0].day)}</span>
		<span class="text-sm text-muted-foreground">{note(days[0])}</span>
	</div>
{:else if days.length <= LIST}
	<fieldset class="flex flex-col gap-2">
		<legend class="mb-2 text-sm font-medium">{m.booking_dates()}</legend>
		<div class="grid gap-2 sm:grid-cols-2">
			{#each days as d (d.day)}
				<Button
					variant={d.day === day ? 'default' : 'outline'}
					class="h-auto flex-col items-start gap-0 py-2 text-left whitespace-normal"
					disabled={!usable(d)}
					aria-pressed={d.day === day}
					onclick={() => (day = d.day)}
				>
					<span class="first-letter:uppercase">{long(d.day)}</span>
					<span class="text-xs font-normal">{note(d)}</span>
				</Button>
			{/each}
		</div>
	</fieldset>
{:else}
	<fieldset class="flex flex-col gap-2">
		<legend class="mb-2 text-sm font-medium">{m.booking_dates_pick()}</legend>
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
			class="self-start rounded-md border [--cell-size:--spacing(10)]"
		/>
		{#if byDay.get(day)}
			<p class="text-sm first-letter:uppercase" aria-live="polite">
				{long(day)} · {note(byDay.get(day)!)}
			</p>
		{/if}
	</fieldset>
{/if}
