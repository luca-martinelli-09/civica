<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { invalidateAll } from '$app/navigation';
	import PassChoice from '#lib/components/booking/pass-choice.svelte';
	import SlotPicker from '#lib/components/booking/slot-picker.svelte';
	import TicketLines from '#lib/components/booking/ticket-lines.svelte';
	import PayMethod from '#lib/components/booking/pay-method.svelte';
	import { bookingStatus, payMethods } from '#lib/booking.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import FormFill from '#lib/components/participation/form-fill.svelte';
	import {
		answersText,
		attendeesFor,
		type Answers,
		type AttendeeInput
	} from '#lib/participation.js';
	import type { PageProps } from './$types';

	/** Prenotazione di uno spazio dal portale: orario libero, prezzo, pagamento online. */
	let { data }: PageProps = $props();

	const tomorrow = new Date(Date.now() + 86_400_000).toLocaleDateString('sv');
	let space = $state('');
	let day = $state(tomorrow);
	let who = $state('');
	let picked = $state<string | null>(null);
	let count = $state(1);
	let queued = $state(false);
	let method = $state('online');
	let error = $state<string | null>(null);
	let busy = $state(false);

	$effect(() => {
		space ||= data.spaces[0]?.id ?? '';
		who ||= data.family[0]?.id ?? '';
	});
	const chosen = $derived(data.spaces.find((s) => s.id === space));
	// si parte dal minimo dello spazio; chi prenota lo cambia
	let party = $derived(chosen?.party_min ?? 1);
	let tickets = $state<Schemas['TicketLine'][]>([]);
	// il tariffario del turno (fascia, periodo o spazio); prima degli orari quello dello spazio
	let dayPrices = $state<Schemas['PriceChoice'][]>([]);
	const prices = $derived(dayPrices.length ? dayPrices : (chosen?.prices ?? []));

	const when = (b: Schemas['Booking']) =>
		new Date(b.starts_at).toLocaleString(getLocale(), {
			weekday: 'short',
			day: 'numeric',
			month: 'short',
			hour: '2-digit',
			minute: '2-digit'
		});
	// altri giocatori col numero di tessera; con la quota divisa ognuno paga la sua
	type Mate = { number: number | null; last: string };
	let mates = $state<Mate[]>([]);
	let split = $state(true);
	let pass = $state<string | null>(null);
	let answers = $state<Answers>({});
	let attendees = $state<AttendeeInput[]>([]);
	const people = $derived(Math.max(party, mates.length + 1));
	const formOf = (id: string) => data.spaces.find((s) => s.id === id)?.form;
	const failed = (e: unknown) =>
		e instanceof ApiError ? [e.message, e.detail].filter(Boolean).join(' · ') : m.error_internal();

	async function payFor(b: Schemas['Booking']) {
		const checkout = await api<Schemas['Checkout']>('/portal/pay', {
			method: 'POST',
			body: { installment_ids: [b.installment_id!] } satisfies Schemas['PortalPay']
		});
		location.assign(checkout.checkout_url);
	}

	async function book() {
		busy = true;
		error = null;
		try {
			const b = await api<Schemas['Booking']>('/bookings', {
				method: 'POST',
				body: {
					space_id: space,
					person_id: who,
					starts_at: picked!,
					slots: count,
					waitlist: queued,
					payment_method: method,
					party_size: people,
					tickets: prices.length ? tickets.filter((t) => t.quantity > 0) : [],
					participants: mates.map((x) => ({ member_number: x.number, last_name: x.last })),
					split: split && mates.length > 0 && !pass,
					pass_id: pass,
					answers: answers as Record<string, never>,
					attendees: chosen ? attendeesFor(chosen.form, attendees) : []
				} satisfies Schemas['BookingInput']
			});
			if (b.status === 'held' && b.installment_id) await payFor(b);
			else await invalidateAll();
		} catch (e) {
			error = failed(e);
		} finally {
			busy = false;
		}
	}

	async function cancel(b: Schemas['Booking']) {
		error = null;
		try {
			await api(`/bookings/${b.id}/cancel`, {
				method: 'POST',
				body: { reason: m.booking_cancel_by_family() } satisfies Schemas['CancelInput']
			});
			await invalidateAll();
		} catch (e) {
			error = failed(e);
		}
	}
</script>

<svelte:head><title>{m.booking_title()}</title></svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="type-page">{m.booking_title()}</h1>
	<p class="text-muted-foreground">{m.booking_description()}</p>
</header>

{#if data.spaces.length === 0}
	<p class="text-muted-foreground">{m.booking_no_spaces()}</p>
{:else}
	<Card.Root>
		<Card.Content class="flex flex-col gap-4">
			<Field.FieldGroup>
				<div class="grid gap-4 sm:grid-cols-2">
					<Field.Field>
						<Field.FieldLabel for="booking-space">{m.booking_space()}</Field.FieldLabel>
						<Choice
							id="booking-space"
							items={data.spaces.map((s) => ({ value: s.id, label: s.name }))}
							bind:value={space}
						/>
						{#if chosen?.access === 'members'}
							<Field.FieldDescription>{m.events_access_members()}</Field.FieldDescription>
						{/if}
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="booking-day">{m.booking_day()}</Field.FieldLabel>
						<DatePicker id="booking-day" min={tomorrow} bind:value={day} />
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="booking-who">{m.booking_who()}</Field.FieldLabel>
						<Choice
							id="booking-who"
							items={data.family.map((p) => ({
								value: p.id,
								label: `${p.first_name} ${p.last_name}`
							}))}
							bind:value={who}
						/>
					</Field.Field>
					{#if !prices.length}
						<Field.Field>
							<Field.FieldLabel for="booking-party">{m.booking_party()}</Field.FieldLabel>
							<Input
								id="booking-party"
								type="number"
								min={chosen?.party_min ?? 1}
								max={chosen?.party_max ?? undefined}
								bind:value={party}
							/>
						</Field.Field>
					{/if}
				</div>
			</Field.FieldGroup>

			{#if chosen && prices.length}
				<TicketLines
					id="booking-tickets"
					{prices}
					min={chosen.party_min ?? 1}
					max={chosen.party_max}
					bind:tickets
					bind:party
				/>
			{/if}
			<SlotPicker
				priced={!prices.length}
				bind:prices={dayPrices}
				{space}
				{day}
				{party}
				max={chosen?.max_slots ?? 1}
				waitlist={chosen?.waitlist ?? false}
				bind:picked
				bind:count
				bind:queued
			/>
			{#if !queued}
				<PayMethod
					methods={chosen?.payment_methods ?? ['online']}
					labels={payMethods}
					bind:value={method}
				/>
			{/if}
			<PassChoice person={who} {space} bind:pass />
			<Field.FieldSet>
				<Field.FieldLegend variant="label">{m.booking_mates()}</Field.FieldLegend>
				<Field.FieldDescription>{m.booking_mates_hint()}</Field.FieldDescription>
				{#each mates as mate, i (i)}
					<div class="grid grid-cols-[7rem_1fr_auto] gap-2">
						<Input
							type="number"
							min="1"
							required
							aria-label={m.booking_mate_number()}
							placeholder={m.booking_mate_number()}
							bind:value={mate.number}
						/>
						<Input
							required
							aria-label={m.booking_mate_last()}
							placeholder={m.booking_mate_last()}
							bind:value={mate.last}
						/>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.booking_mate_remove()}
							onclick={() => mates.splice(i, 1)}
						>
							<XIcon />
						</Button>
					</div>
				{/each}
				<Button
					variant="ghost"
					size="sm"
					class="self-start"
					onclick={() => mates.push({ number: null, last: '' })}
				>
					<PlusIcon data-icon="inline-start" />
					{m.booking_mate_add()}
				</Button>
				{#if mates.length}
					<label class="flex min-h-11 items-center gap-3 text-sm">
						<Checkbox bind:checked={split} />
						{m.booking_split()}
					</label>
				{/if}
			</Field.FieldSet>
			{#if chosen}
				<FormFill id="booking-form" form={chosen.form} count={people} bind:answers bind:attendees />
			{/if}
			{#if error}<ErrorAlert message={error} />{/if}
			<Button class="w-full sm:w-auto sm:self-start" disabled={busy || !picked} onclick={book}>
				{queued
					? m.booking_join_waitlist()
					: method === 'online'
						? m.booking_book()
						: m.bookings_book()}
			</Button>
			{#if method === 'online' && !queued}
				<p class="text-sm text-muted-foreground">{m.booking_hold_hint()}</p>
			{/if}
		</Card.Content>
	</Card.Root>
{/if}

<Card.Root>
	<Card.Header><Card.Title><h2>{m.booking_mine()}</h2></Card.Title></Card.Header>
	<Card.Content>
		{#if data.bookings.length === 0}
			<p class="text-sm text-muted-foreground">{m.booking_none()}</p>
		{:else}
			<ul class="flex flex-col divide-y">
				{#each data.bookings as b (b.id)}
					<li class="flex flex-wrap items-center gap-2 py-2 first:pt-0 last:pb-0">
						<span class="flex flex-1 flex-col">
							<span class="font-medium">{b.space_name}</span>
							<span class="text-sm text-muted-foreground first-letter:uppercase">
								{when(b)} · {b.person_name} · {money(b.amount_cents)}
							</span>
							{#if answersText(formOf(b.space_id), b.answers)}
								<span class="text-xs text-muted-foreground"
									>{answersText(formOf(b.space_id), b.answers)}</span
								>
							{/if}
							{#each b.attendees as a, i (i)}
								<span class="text-xs text-muted-foreground">
									{a.first_name}
									{a.last_name}{answersText(formOf(b.space_id), a.answers)
										? ` · ${answersText(formOf(b.space_id), a.answers)}`
										: ''}
								</span>
							{/each}
							{#each b.participants as p (p.person_id)}
								<span class="text-xs text-muted-foreground">
									{p.name}{p.share_cents ? ` · ${money(p.share_cents)}` : ''} ·
									{p.paid ? m.booking_share_paid() : m.booking_share_due()}
								</span>
							{/each}
						</span>
						<Badge variant={b.status === 'confirmed' ? 'secondary' : 'outline'}>
							{bookingStatus[b.status]?.() ?? b.status}
						</Badge>
						{#if b.status === 'held' && !b.paid && b.installment_id}
							<Button size="sm" onclick={() => payFor(b)}
								>{m.portal_pay_now({ amount: money(b.amount_cents) })}</Button
							>
						{/if}
						<Button variant="ghost" size="sm" onclick={() => cancel(b)}>{m.booking_cancel()}</Button
						>
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
</Card.Root>
