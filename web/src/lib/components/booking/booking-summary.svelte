<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import { turns } from '#lib/booking.js';
	import { weekdayDate } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Le righe del riepilogo della prenotazione mentre la si compone: spazio (se si sceglie),
	 * quando, quante persone e le tariffe scelte. Il totale lo mette chi lo usa. */
	let {
		name = '',
		person = '',
		when,
		day,
		count,
		party,
		prices,
		tickets
	}: {
		name?: string;
		/** Per chi si prenota (nel portale, dove si sceglie nella famiglia). */
		person?: string;
		/** Giorno e orario scelti; vuoto finché non si sceglie l'orario (allora il giorno). */
		when: string;
		day: string;
		count: number;
		party: number | null;
		prices: Schemas['PriceChoice'][];
		tickets: Schemas['TicketLine'][];
	} = $props();

	const lines = $derived(
		prices.length
			? tickets.flatMap((t) => {
					const p = prices.find((x) => x.code === t.code);
					return p && t.quantity > 0 ? [{ ...p, quantity: t.quantity }] : [];
				})
			: []
	);
</script>

{#snippet row(label: string, value: string)}
	<div class="flex justify-between gap-4">
		<dt class="shrink-0 text-muted-foreground">{label}</dt>
		<dd class="min-w-0 text-right first-letter:uppercase">{value}</dd>
	</div>
{/snippet}

<dl class="flex flex-col gap-2">
	{#if name}{@render row(m.booking_space(), name)}{/if}
	{#if person}{@render row(m.booking_who(), person)}{/if}
	{@render row(
		m.booking_step_when(),
		when ? (count > 1 ? `${when} · ${turns(count)}` : when) : day ? weekdayDate(day) : '—'
	)}
	{@render row(m.booking_summary_people(), party ? String(party) : '—')}
	{#each lines as l (l.code)}
		{@render row(`${l.quantity} × ${l.label}`, money(l.amount_cents * l.quantity))}
	{/each}
</dl>
