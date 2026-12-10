<script lang="ts">
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { bookingStatus } from '#lib/booking.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import SlotPicker from '#lib/components/booking/slot-picker.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import type { PageProps } from './$types';

	/** La prenotazione aperta dal link firmato dell'email: si vede, si paga, si annulla, o dalla
	 * lista d'attesa si prende il posto liberato. */
	let { data }: PageProps = $props();

	// svelte-ignore state_referenced_locally
	let b = $state(data.booking);
	let error = $state<string | null>(null);
	let busy = $state(false);
	const open = $derived(['held', 'pending', 'confirmed', 'waitlist'].includes(b.status));

	const date = (iso: string) =>
		new Date(iso).toLocaleString(getLocale(), {
			weekday: 'long',
			day: 'numeric',
			month: 'long',
			hour: '2-digit',
			minute: '2-digit'
		});
	const time = (iso: string) =>
		new Date(iso).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
	const signed = (action: string) =>
		`/public/bookings/${encodeURIComponent(b.code)}/${action}?${new URLSearchParams({ f: data.f })}`;

	async function run(work: () => Promise<void>) {
		busy = true;
		error = null;
		try {
			await work();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		} finally {
			busy = false;
		}
	}
	// conferma nella finestra dell'app, con l'errore dentro
	let cancelling = $state(false);
	const cancel = async () => {
		b = await api<Schemas['ManagedBooking']>(signed('cancel'), { method: 'POST' });
	};
	const claim = () =>
		run(async () => {
			b = await api<Schemas['ManagedBooking']>(signed('claim'), { method: 'POST' });
		});
	// cambio data: un altro orario libero, con gli stessi turni e persone
	let moving = $state(false);
	let day = $state('');
	let picked = $state<string | null>(null);
	const slotsAt = $derived(
		`/public/bookings/${encodeURIComponent(b.code)}/slots?${new URLSearchParams({ f: data.f })}`
	);
	function startMove() {
		moving = true;
		day = new Date(b.starts_at).toLocaleDateString('sv');
		picked = null;
	}
	const move = () =>
		run(async () => {
			b = await api<Schemas['ManagedBooking']>(signed('reschedule'), {
				method: 'POST',
				body: { starts_at: picked! } satisfies Schemas['RescheduleInput']
			});
			moving = false;
		});
	const pay = () =>
		run(async () => {
			const c = await api<Schemas['Checkout']>('/public/booking-payments', {
				method: 'POST',
				body: { code: b.code } satisfies Schemas['BookingPaymentInput']
			});
			location.assign(c.checkout_url);
		});
</script>

<svelte:head><title>{m.manage_booking_title()} · {data.site.name}</title></svelte:head>

<div class="min-h-dvh bg-background">
	<header class="border-b bg-card">
		<div class="mx-auto flex max-w-2xl items-center px-4 py-3">
			<span class="truncate font-[650]">{data.site.name}</span>
		</div>
	</header>
	<main class="mx-auto flex max-w-2xl flex-col gap-4 px-4 py-6">
		<h1 class="text-2xl font-[650] tracking-[-0.02em]">{m.manage_booking_title()}</h1>
		<Card.Root>
			<Card.Header>
				<Card.Title class="flex flex-wrap items-center gap-2">
					<h2>{b.space_name}</h2>
					<Badge variant={b.status === 'confirmed' ? 'secondary' : 'outline'}>
						{bookingStatus[b.status]?.() ?? b.status}
					</Badge>
				</Card.Title>
				<Card.Description class="first-letter:uppercase">
					{date(b.starts_at)}–{time(b.ends_at)}
				</Card.Description>
			</Card.Header>
			<Card.Content class="flex flex-col gap-2 text-sm">
				{#if b.passes.length}
					<p class="text-muted-foreground">{m.manage_booking_passes_hint()}</p>
					<ul class="grid gap-3 sm:grid-cols-2">
						{#each b.passes as p (p.code)}
							<li class="flex flex-col items-center gap-1 rounded-md border p-3">
								<span class="font-medium">{p.holder}</span>
								{#if p.entered}
									<span class="text-xs text-muted-foreground"
										>{m.manage_booking_pass_entered()}</span
									>
								{:else}
									<div class="w-40 rounded-md bg-white p-2 [&_svg]:h-auto [&_svg]:w-full">
										<!-- eslint-disable-next-line svelte/no-at-html-tags -- SVG del QR generato dal server, senza testo dell'utente -->
										{@html p.qr_svg}
									</div>
								{/if}
								<span class="font-mono text-xs">{p.code}</span>
							</li>
						{/each}
					</ul>
				{:else if b.qr_svg && !b.checked_in_at}
					<div class="flex flex-col items-center gap-1 self-center">
						<div class="w-48 rounded-md bg-white p-2 [&_svg]:h-auto [&_svg]:w-full">
							<!-- eslint-disable-next-line svelte/no-at-html-tags -- SVG del QR generato dal server, senza testo dell'utente -->
							{@html b.qr_svg}
						</div>
						<span class="text-xs text-muted-foreground">{m.manage_booking_qr_hint()}</span>
					</div>
				{/if}
				{#if b.checked_in_at}
					<p>{m.manage_booking_checked_in({ time: time(b.checked_in_at) })}</p>
				{/if}
				<p>{m.public_booking_code()} <span class="font-mono">{b.code}</span></p>
				{#if b.amount_cents && ['held', 'pending', 'confirmed'].includes(b.status)}
					<p>
						{money(b.amount_cents)} · {b.paid ? m.booking_share_paid() : m.booking_share_due()}
					</p>
				{/if}
				{#if b.status === 'held' && b.hold_expires_at}
					<p>{m.manage_booking_hold({ time: time(b.hold_expires_at) })}</p>
				{/if}
				{#if b.reason && (b.status === 'cancelled' || b.status === 'rejected')}
					<p class="text-muted-foreground">{b.reason}</p>
				{/if}
				{#if b.can_cancel}
					<p class="text-muted-foreground">
						{m.manage_booking_cancel_until({ date: date(b.cancel_until) })}
					</p>
				{:else if open && new Date(b.starts_at) > new Date()}
					<p class="text-muted-foreground">
						{m.manage_booking_cancel_closed({ date: date(b.cancel_until), name: data.site.name })}
					</p>
				{/if}
				{#if b.can_reschedule && b.reschedule_until && !moving}
					<p class="text-muted-foreground">
						{m.manage_booking_reschedule_until({ date: date(b.reschedule_until) })}
					</p>
				{/if}
				{#if moving}
					<Field.FieldGroup class="rounded-md border p-3">
						<Field.Field class="sm:w-48">
							<Field.FieldLabel for="mb-day">{m.booking_day()}</Field.FieldLabel>
							<Input id="mb-day" type="date" bind:value={day} />
						</Field.Field>
						<SlotPicker space={b.code} {day} party={b.party_size} endpoint={slotsAt} bind:picked />
						{#if b.slots > 1}
							<Field.FieldDescription>
								{m.manage_booking_reschedule_slots({ count: b.slots })}
							</Field.FieldDescription>
						{/if}
						<div class="flex gap-2">
							<Button disabled={busy || !picked} onclick={move}>
								{m.manage_booking_reschedule_confirm()}
							</Button>
							<Button variant="ghost" onclick={() => (moving = false)}>{m.cancel()}</Button>
						</div>
					</Field.FieldGroup>
				{/if}
				{#if error}<ErrorAlert message={error} />{/if}
			</Card.Content>
			{#if b.can_pay || b.can_claim || b.can_cancel || (b.can_reschedule && !moving)}
				<Card.Footer class="flex flex-wrap gap-2">
					{#if b.can_claim}
						<Button disabled={busy} onclick={claim}>{m.manage_booking_claim()}</Button>
					{/if}
					{#if b.can_pay}
						<Button disabled={busy} onclick={pay}>
							{m.portal_pay_now({ amount: money(b.amount_cents) })}
						</Button>
					{/if}
					{#if b.can_reschedule && !moving}
						<Button variant="outline" disabled={busy} onclick={startMove}>
							{m.manage_booking_reschedule()}
						</Button>
					{/if}
					{#if b.can_cancel}
						<Button variant="outline" disabled={busy} onclick={() => (cancelling = true)}>
							{m.manage_booking_cancel()}
						</Button>
					{/if}
				</Card.Footer>
			{/if}
		</Card.Root>
	</main>
</div>

<FormDialog
	bind:open={cancelling}
	title={m.manage_booking_cancel_confirm()}
	submitLabel={m.manage_booking_cancel()}
	cancelLabel={m.close()}
	destructive
	onsubmit={cancel}
/>
