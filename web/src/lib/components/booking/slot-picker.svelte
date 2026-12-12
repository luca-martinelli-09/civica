<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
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
		allDay = $bindable(false)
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
	} = $props();

	let slots = $state<Schemas['Slot'][]>([]);
	// cambiando spazio o giorno la scelta riparte; cambiando le persone resta se il turno è
	// ancora libero
	let where = '';
	$effect(() => {
		const [s, d, p] = [space, day, party || 1];
		if (`${s}/${d}` !== where) {
			where = `${s}/${d}`;
			picked = null;
			count = 1;
			queued = false;
		}
		if (!s || !d) {
			slots = [];
			return;
		}
		const base = endpoint ?? `${open ? '/public' : ''}/spaces/${s}/slots`;
		api<Schemas['Slot'][]>(`${base}${base.includes('?') ? '&' : '?'}day=${d}&party=${p}`)
			.then((r) => {
				slots = r;
				if (r.length === 1 && r[0].all_day) {
					const whole = r[0];
					picked = whole.free || queueable(whole) ? whole.starts_at : null;
					count = 1;
					queued = !whole.free && picked !== null;
					return;
				}
				const at = r.findIndex((x) => x.starts_at === picked);
				const run = at < 0 ? [] : r.slice(at, at + count);
				const still = run.length === count && (queued || run.every((x) => x.free));
				if (!still) {
					picked = null;
					count = 1;
					queued = false;
				}
			})
			.catch(() => (slots = []));
	});
	$effect(() => {
		const at = slots.find((x) => x.starts_at === picked) ?? slots.find((x) => x.free) ?? slots[0];
		prices = at?.prices ?? [];
	});
	$effect(() => {
		const at = slots.find((x) => x.starts_at === picked);
		amount = at ? price(at, count) : null;
		allDay = at?.all_day ?? false;
	});
	const time = (iso: string) =>
		new Date(iso).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
	const price = (s: Schemas['Slot'], n = 1) => s.run_cents[n - 1] ?? s.amount_cents;
	const queueable = (s: Schemas['Slot']) =>
		waitlist && !s.free && new Date(s.starts_at).getTime() > Date.now();
	const whole = $derived(slots.length === 1 && slots[0].all_day ? slots[0] : null);
	const start = $derived(slots.findIndex((s) => s.starts_at === picked));
	const chosen = $derived(start < 0 ? [] : slots.slice(start, start + count));

	function pick(i: number) {
		const run = slots.slice(start, i + 1);
		const longer =
			!queued &&
			slots[i].free &&
			start >= 0 &&
			i > start &&
			run.length <= max &&
			run.every((s, j) => s.free && (j === 0 || run[j - 1].ends_at === s.starts_at));
		if (longer) count = run.length;
		else {
			picked = slots[i].starts_at;
			count = 1;
			queued = !slots[i].free;
		}
	}
</script>

{#if slots.length === 0}
	<p class="text-sm text-muted-foreground">{m.booking_closed()}</p>
{:else if whole}
	<p class="text-sm" aria-live="polite">
		{[
			m.booking_all_day(),
			whole.free
				? priced && price(whole)
					? money(price(whole))
					: ''
				: queueable(whole)
					? m.booking_slot_waitlist()
					: m.booking_full(),
			whole.free && whole.places_left != null
				? m.booking_places_left({ count: whole.places_left })
				: ''
		]
			.filter(Boolean)
			.join(' · ')}
	</p>
	{#if queued}<p class="text-sm">{m.booking_waitlist_hint()}</p>{/if}
{:else}
	<fieldset class="flex flex-col gap-2">
		<legend class="mb-2 text-sm font-medium">{m.booking_slots()}</legend>
		{#if max > 1}
			<p class="text-sm text-muted-foreground">{m.booking_slots_run_hint({ count: max })}</p>
		{/if}
		<div class="grid grid-cols-2 gap-2 sm:grid-cols-4">
			{#each slots as s, i (s.starts_at)}
				{@const inRun = start >= 0 && i >= start && i < start + count}
				<Button
					variant={inRun ? 'default' : 'outline'}
					class="h-auto flex-col gap-0 py-2"
					disabled={!s.free && !queueable(s)}
					aria-pressed={inRun}
					onclick={() => pick(i)}
				>
					<span class="tabular-nums">{time(s.starts_at)}–{time(s.ends_at)}</span>
					<span class="text-xs">
						{s.free
							? priced
								? price(s)
									? money(price(s))
									: m.booking_free()
								: ''
							: queueable(s)
								? m.booking_slot_waitlist()
								: m.booking_taken()}
					</span>
					{#if s.free && s.places_left != null}
						<span class="text-xs">{m.booking_places_left({ count: s.places_left })}</span>
					{/if}
				</Button>
			{/each}
		</div>
		{#if chosen.length > 1 && priced}
			<p class="text-sm" aria-live="polite">
				{m.booking_slots_run({
					from: time(chosen[0].starts_at),
					to: time(chosen[chosen.length - 1].ends_at),
					amount: money(price(chosen[0], count))
				})}
			</p>
		{:else if queued}
			<p class="text-sm" aria-live="polite">{m.booking_waitlist_hint()}</p>
		{/if}
	</fieldset>
{/if}
