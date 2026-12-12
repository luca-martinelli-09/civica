<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import { bookingOpen, bookingStatus, bookingTone, bookingWhen } from '#lib/booking.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Una prenotazione della famiglia in una card che apre il dettaglio. */
	let { b, many = false }: { b: Schemas['Booking']; many?: boolean } = $props();
	const open = $derived(bookingOpen(b.status));
</script>

<a
	href={resolve('/portale/prenotazioni/[id]', { id: b.id })}
	class="flex h-full items-center gap-3 rounded-xl bg-card p-4 ring-1 ring-foreground/10 outline-none hover:bg-muted/40 focus-visible:ring-[3px] focus-visible:ring-ring"
>
	<span class="flex min-w-0 flex-1 flex-col gap-1.5">
		<span class="flex flex-wrap items-start justify-between gap-2">
			<span class="font-semibold">{b.space_name}</span>
			<Chip tone={bookingTone(b.status)}>{bookingStatus[b.status]?.() ?? b.status}</Chip>
		</span>
		<span class="text-sm first-letter:uppercase">{bookingWhen(b.starts_at, b.ends_at)}</span>
		{#if many}<span class="truncate text-sm text-muted-foreground">{b.person_name}</span>{/if}
		<span class="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-muted-foreground">
			<span>{m.portal_book_people({ count: b.party_size })}</span>
			{#if b.status === 'waitlist'}
				<!-- in lista d'attesa non c'è ancora un prezzo: si paga solo prendendo il posto -->
			{:else if b.with_pass}
				·
				<span>{m.booking_with_pass()}</span>
			{:else if !b.amount_cents}
				·
				<span>{m.booking_free()}</span>
			{:else if open && b.due_cents > 0}
				·
				<Chip tone="warning">{m.booking_to_pay({ amount: money(b.due_cents) })}</Chip>
			{:else}
				·
				<span class="tabular-nums">{money(b.amount_cents)}</span>
			{/if}
		</span>
	</span>
	<ChevronRightIcon class="shrink-0 text-muted-foreground" aria-hidden="true" />
</a>
