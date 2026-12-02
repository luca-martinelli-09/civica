<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/**
	 * Le tariffe a scelta del tariffario dello spazio («2 interi, 1 ridotto»): le persone sono la
	 * somma, il totale è per turno. Le tariffe riservate valgono per chi ne ha diritto (lo controlla
	 * il server alla prenotazione).
	 */
	let {
		id,
		prices,
		min = 1,
		max,
		tickets = $bindable([]),
		party = $bindable(1)
	}: {
		id: string;
		prices: Schemas['PriceChoice'][];
		min?: number;
		max?: number | null;
		tickets: Schemas['TicketLine'][];
		party: number;
	} = $props();

	// un tariffario nuovo riparte dalla prima tariffa per il minimo di persone
	let shown = '';
	$effect(() => {
		const key = prices.map((p) => p.code).join();
		if (key === shown) return;
		shown = key;
		tickets = prices.map((p, i) => ({ code: p.code, quantity: i === 0 ? Math.max(1, min) : 0 }));
	});
	$effect(() => {
		party = tickets.reduce((n, t) => n + (Number(t.quantity) || 0), 0);
	});
	const total = $derived(
		tickets.reduce(
			(n, t) =>
				n + (Number(t.quantity) || 0) * (prices.find((p) => p.code === t.code)?.amount_cents ?? 0),
			0
		)
	);
</script>

<Field.FieldSet>
	<Field.FieldLegend variant="label">{m.booking_tickets()}</Field.FieldLegend>
	<ul class="flex flex-col divide-y rounded-md border">
		{#each prices as p, i (p.code)}
			<li class="flex items-center gap-3 px-3 py-2">
				<label for="{id}-{p.code}" class="flex flex-1 flex-col text-sm">
					<span>{p.label} · {p.amount_cents ? money(p.amount_cents) : m.public_events_free()}</span>
					{#if p.restricted}
						<span class="text-xs text-muted-foreground">{m.booking_ticket_restricted()}</span>
					{/if}
					{#if p.left === 0}
						<span class="text-xs text-destructive">{m.booking_ticket_sold_out()}</span>
					{:else if p.left != null}
						<span class="text-xs text-muted-foreground">
							{m.booking_ticket_left({ count: p.left })}
						</span>
					{/if}
				</label>
				{#if tickets[i]}
					<Input
						id="{id}-{p.code}"
						type="number"
						min="0"
						max={p.left != null ? Math.min(p.left, max ?? p.left) : (max ?? undefined)}
						disabled={p.left === 0}
						class="w-20"
						bind:value={tickets[i].quantity}
					/>
				{/if}
			</li>
		{/each}
	</ul>
	<Field.FieldDescription>
		{m.booking_tickets_total({ people: party, amount: money(total) })}
	</Field.FieldDescription>
</Field.FieldSet>
