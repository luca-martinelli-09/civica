<script lang="ts">
	import { dayParts, placesLeft, turns } from '#lib/booking.js';
	import { byDayPart, commonPrice, stretch } from '#lib/booking-pick.js';
	import { api, errorText, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import { time } from '#lib/format.js';
	import { cn } from '#lib/utils.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/**
	 * Gli orari di un giorno di uno spazio, liberi o occupati, col prezzo per il numero di persone
	 * calcolato dal server. Con `max` > 1 si prendono più turni di fila: il primo tocco sceglie
	 * l'inizio, il secondo (su un turno successivo, libero e attaccato) allunga fino a lì. Con
	 * `waitlist` un orario pieno si sceglie per mettersi in lista d'attesa (`queued`). `open` legge
	 * gli orari dalla pagina pubblica, senza accesso. Un giorno di un turno solo, di tutto il giorno
	 * (una data senza orario), non si sceglie: è già scelto.
	 */
	let {
		space,
		day,
		party,
		max = 1,
		waitlist = false,
		open = false,
		priced = true,
		endpoint,
		picked = $bindable(null),
		count = $bindable(1),
		queued = $bindable(false),
		// eslint-disable-next-line no-useless-assignment -- valore iniziale del bindable, lo riempie l'effetto
		prices = $bindable([]),
		// eslint-disable-next-line no-useless-assignment -- valore iniziale del bindable, lo riempie l'effetto
		amount = $bindable(null),
		// eslint-disable-next-line no-useless-assignment -- valore iniziale del bindable, lo riempie l'effetto
		allDay = $bindable(false),
		// eslint-disable-next-line no-useless-assignment -- valore iniziale del bindable, lo riempie l'effetto
		endsAt = $bindable(null)
	}: {
		space: string;
		day: string;
		party: number;
		max?: number;
		waitlist?: boolean;
		open?: boolean;
		/** Mostra il prezzo dei turni (col tariffario il totale viene dalle tariffe scelte). */
		priced?: boolean;
		/** Da dove leggere gli orari, al posto di quelli dello spazio (es. il link firmato). */
		endpoint?: string;
		picked: string | null;
		count?: number;
		queued?: boolean;
		/** Le tariffe a scelta del turno scelto, o del primo del giorno se non ne è scelto uno. */
		prices?: Schemas['PriceChoice'][];
		/** Il prezzo dei turni scelti per le persone indicate; `null` finché non se ne sceglie uno. */
		amount?: number | null;
		/** Il turno scelto è una giornata intera (si mostra il giorno, non l'orario). */
		allDay?: boolean;
		/** La fine dell'ultimo turno scelto. */
		endsAt?: string | null;
	} = $props();

	const uid = $props.id();
	let slots = $state<Schemas['Slot'][]>([]);
	// null mentre legge, poi se la lettura è riuscita
	let loaded = $state<boolean | null>(null);
	let loadError = $state<string>(m.error_internal());
	// cambiando spazio o giorno la scelta riparte; cambiando le persone resta se il turno è
	// ancora libero. All'inizio la scelta ritrovata (una bozza) resta, se gli orari la ammettono.
	let where: string | null = null;
	$effect(() => {
		const [s, d, p] = [space, day, party || 1];
		if (where === null) where = `${s}/${d}`;
		else if (`${s}/${d}` !== where) {
			where = `${s}/${d}`;
			picked = null;
			count = 1;
			queued = false;
			// gli orari di prima non valgono per il nuovo giorno; con altre persone restano finché
			// arrivano i prezzi nuovi
			slots = [];
			loaded = null;
		}
		if (!s || !d) {
			slots = [];
			loaded = true;
			return;
		}
		const base = endpoint ?? `${open ? '/public' : ''}/spaces/${s}/slots`;
		// cambiando giorno, spazio o persone, la risposta di prima non scrive più
		let stale = false;
		api<Schemas['Slot'][]>(`${base}${base.includes('?') ? '&' : '?'}day=${d}&party=${p}`)
			.then((r) => {
				if (stale) return;
				slots = r;
				loaded = true;
				if (r.length === 1 && r[0].all_day) {
					const whole = r[0];
					picked = whole.free || queueable(whole) ? whole.starts_at : null;
					count = 1;
					queued = !whole.free && picked !== null;
					return;
				}
				// la scelta di prima può venire scritta in un altro formato (dal calendario): conta l'istante
				const at = picked ? r.findIndex((x) => +new Date(x.starts_at) === +new Date(picked!)) : -1;
				if (at >= 0) picked = r[at].starts_at;
				const run = at < 0 ? [] : r.slice(at, at + count);
				const still = run.length === count && (queued || run.every((x) => x.free));
				if (!still) {
					picked = null;
					count = 1;
					queued = false;
				}
			})
			.catch((e) => {
				if (stale) return;
				slots = [];
				loaded = false;
				loadError = errorText(e);
			});
		return () => (stale = true);
	});
	$effect(() => {
		const at = slots.find((x) => x.starts_at === picked) ?? slots.find((x) => x.free) ?? slots[0];
		prices = at?.prices ?? [];
	});
	$effect(() => {
		const at = slots.find((x) => x.starts_at === picked);
		amount = at ? price(at, count) : null;
		allDay = at?.all_day ?? false;
		endsAt = at ? (slots[slots.indexOf(at) + count - 1] ?? at).ends_at : null;
	});
	const price = (s: Schemas['Slot'], n = 1) => s.run_cents[n - 1] ?? s.amount_cents;
	const queueable = (s: Schemas['Slot']) =>
		waitlist && !s.free && new Date(s.starts_at).getTime() > Date.now();
	const whole = $derived(slots.length === 1 && slots[0].all_day ? slots[0] : null);
	const start = $derived(slots.findIndex((s) => s.starts_at === picked));
	const chosen = $derived(start < 0 ? [] : slots.slice(start, start + count));

	// il prezzo uguale per tutti gli orari liberi si dice una volta, sopra; se no orario per orario
	const same = $derived(commonPrice(slots.filter((s) => s.free).map((s) => price(s))));
	const groups = $derived(byDayPart(slots));
	const priceText = (cents: number) => (cents ? money(cents) : m.booking_free());
	/** Sotto l'orario: completo o lista d'attesa; se no il prezzo (se cambia) e i posti. */
	const slotNote = (s: Schemas['Slot']) =>
		!s.free
			? queueable(s)
				? m.booking_slot_waitlist()
				: m.booking_full()
			: [
					priced && same === null ? priceText(price(s)) : '',
					s.places_left != null ? placesLeft(s.places_left) : ''
				]
					.filter(Boolean)
					.join(' · ');
	/** «17:00–19:00 · 2 turni · 10,00 €», o con la lista d'attesa. */
	const summary = $derived(
		chosen.length
			? [
					`${time(chosen[0].starts_at)}–${time(chosen[chosen.length - 1].ends_at)}`,
					turns(chosen.length),
					queued
						? m.booking_slot_waitlist()
						: priced
							? priceText(price(chosen[0], chosen.length))
							: ''
				]
					.filter(Boolean)
					.join(' · ')
			: ''
	);

	function pick(i: number) {
		const longer = queued || !slots[i].free ? null : stretch(slots, start, i, max);
		if (longer) count = longer;
		else {
			picked = slots[i].starts_at;
			count = 1;
			queued = !slots[i].free;
		}
	}
</script>

{#if !day}
	<!-- nessun giorno scelto -->
{:else if loaded === null}
	<div class="flex flex-col gap-2" aria-busy="true">
		<Skeleton class="h-5 w-24" />
		<div class="grid grid-cols-[repeat(auto-fill,minmax(7rem,1fr))] gap-2">
			{#each [0, 1, 2, 3] as k (k)}<Skeleton class="h-11" />{/each}
		</div>
	</div>
{:else if loaded === false}
	<ErrorAlert message={loadError} />
{:else if slots.length === 0}
	<p class="text-sm text-muted-foreground">{m.booking_closed()}</p>
{:else if whole}
	<p class="text-sm" aria-live="polite">
		{[
			m.booking_all_day(),
			whole.free
				? priced
					? priceText(price(whole))
					: ''
				: queueable(whole)
					? m.booking_slot_waitlist()
					: m.booking_full(),
			whole.free && whole.places_left != null ? placesLeft(whole.places_left) : ''
		]
			.filter(Boolean)
			.join(' · ')}
	</p>
	{#if queued}<p class="text-sm">{m.booking_waitlist_hint()}</p>{/if}
{:else}
	<fieldset class="flex flex-col gap-3">
		<legend class="mb-1 flex w-full flex-wrap items-baseline justify-between gap-x-3">
			<span class="text-sm font-medium">{m.booking_slots()}</span>
			{#if priced && same !== null}
				<span class="text-sm text-muted-foreground">
					{same ? m.booking_price_each({ amount: money(same) }) : m.booking_free()}
				</span>
			{/if}
		</legend>
		{#if max > 1}
			<p class="text-sm text-muted-foreground">{m.booking_slots_run_hint({ count: max })}</p>
		{/if}
		{#each groups as g (g.part)}
			<div class="flex flex-col gap-2" role="group" aria-labelledby="{uid}-{g.part}">
				<h3
					id="{uid}-{g.part}"
					class="text-xs font-medium tracking-wide text-muted-foreground uppercase"
				>
					{dayParts[g.part]()}
				</h3>
				<div class="grid grid-cols-[repeat(auto-fill,minmax(7rem,1fr))] gap-2">
					{#each g.items as { slot: s, index: i } (s.starts_at)}
						{@const inRun = start >= 0 && i >= start && i < start + count}
						{@const edge = inRun && (i === start || i === start + count - 1)}
						{@const note = slotNote(s)}
						<button
							type="button"
							class={cn(
								'flex min-h-11 flex-col items-center justify-center gap-0.5 rounded-lg border px-2 py-2 text-sm outline-none',
								'focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed',
								edge
									? 'border-primary bg-primary text-primary-foreground'
									: inRun
										? 'border-primary/40 bg-primary/15'
										: s.free || queueable(s)
											? 'bg-card hover:bg-muted'
											: 'border-dashed bg-transparent text-muted-foreground'
							)}
							disabled={!s.free && !queueable(s)}
							aria-pressed={inRun}
							aria-label={[`${time(s.starts_at)}–${time(s.ends_at)}`, note]
								.filter(Boolean)
								.join(', ')}
							onclick={() => pick(i)}
						>
							<span
								class={cn('font-medium tabular-nums', !s.free && !queueable(s) && 'line-through')}
							>
								{time(s.starts_at)}–{time(s.ends_at)}
							</span>
							{#if note}<span class="text-xs">{note}</span>{/if}
						</button>
					{/each}
				</div>
			</div>
		{/each}
		{#if summary}
			<p class="rounded-lg bg-muted px-3 py-2 text-sm font-medium" aria-live="polite">{summary}</p>
		{/if}
		{#if queued}
			<p class="text-sm">{m.booking_waitlist_hint()}</p>
		{/if}
	</fieldset>
{/if}
