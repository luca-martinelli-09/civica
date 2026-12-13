<script lang="ts">
	import PaymentReturn from '#lib/components/app/payment-return.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import BookingEntry from '#lib/components/booking/booking-entry.svelte';
	import BookingManage from '#lib/components/booking/booking-manage.svelte';
	import { bookingStatus, bookingStatusHint, bookingWhen } from '#lib/booking.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** La prenotazione aperta dal link firmato dell'email: si vede, si paga, si annulla, o dalla
	 * lista d'attesa si prende il posto liberato. */
	let { data }: PageProps = $props();
	const b = $derived(data.booking);
	const billed = $derived(!!b.amount_cents && ['held', 'pending', 'confirmed'].includes(b.status));
</script>

<svelte:head><title>{m.manage_booking_title()} · {data.site.name}</title></svelte:head>

<div class="min-h-dvh bg-background">
	<header class="border-b bg-card">
		<div class="mx-auto flex max-w-2xl items-center px-4 py-3">
			<span class="truncate font-[650]">{data.site.name}</span>
		</div>
	</header>
	<main class="mx-auto flex max-w-2xl flex-col gap-4 px-4 py-6">
		<h1 class="type-page">{m.manage_booking_title()}</h1>
		<PaymentReturn />
		<Card.Root>
			<Card.Header>
				<Card.Title class="flex flex-wrap items-center gap-2">
					<h2>{b.space_name}</h2>
					<Badge variant={b.status === 'confirmed' ? 'secondary' : 'outline'}>
						{bookingStatus[b.status]?.() ?? b.status}
					</Badge>
				</Card.Title>
				<Card.Description class="first-letter:uppercase">
					{bookingWhen(b.starts_at, b.ends_at)}
				</Card.Description>
			</Card.Header>
			<Card.Content class="flex flex-col gap-3 text-sm">
				<p>{bookingStatusHint[b.status]?.() ?? ''}</p>
				{#if b.reason && (b.status === 'cancelled' || b.status === 'rejected')}
					<p class="text-muted-foreground">{b.reason}</p>
				{/if}
				<BookingEntry {b} />
				<p>{m.public_booking_code()} <span class="font-mono">{b.code}</span></p>
				{#if billed}
					<p>
						{money(b.amount_cents)} · {b.paid ? m.booking_share_paid() : m.booking_share_due()}
					</p>
				{/if}
				<BookingManage
					{b}
					f={data.f}
					siteName={data.site.name}
					paidCents={billed && b.paid ? b.amount_cents : 0}
					dueCents={billed && !b.paid ? b.amount_cents : 0}
				/>
			</Card.Content>
		</Card.Root>
	</main>
</div>
