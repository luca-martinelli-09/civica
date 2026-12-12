<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import Chip from '#lib/components/app/chip.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { cn } from '#lib/utils.js';
	import { chosen as family } from '../famiglia.svelte.js';
	import PassChoice from '#lib/components/booking/pass-choice.svelte';
	import DayChoice from '#lib/components/booking/day-choice.svelte';
	import SlotPicker from '#lib/components/booking/slot-picker.svelte';
	import TicketLines from '#lib/components/booking/ticket-lines.svelte';
	import PayMethod from '#lib/components/booking/pay-method.svelte';
	import { allDay, bookingStatus, payMethods, spaceKinds } from '#lib/booking.js';
	import { bookingTotal } from '#lib/booking-total.js';
	import { toast } from '#lib/toast.svelte.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { dateTime } from '#lib/format.js';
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

	/**
	 * Prenotazione dal portale: senza `?spazio=` gli spazi in card e le mie prenotazioni; con
	 * `?spazio=` (anche il link che copia la segreteria) la prenotazione di quello spazio, a passi.
	 */
	let { data }: PageProps = $props();
	const form = $derived(!!data.only && data.spaces.length > 0);
	let kind = $state('');
	const kinds = $derived([...new Set(data.spaces.map((s) => s.kind))]);
	const listed = $derived(data.spaces.filter((s) => !kind || s.kind === kind));

	// svelte-ignore state_referenced_locally
	let space = $state(data.spaces[0]?.id ?? '');
	let day = $state('');
	let picked = $state<string | null>(null);
	let count = $state(1);
	let queued = $state(false);
	let method = $state('online');
	let amount = $state<number | null>(null);
	let error = $state<string | null>(null);
	let busy = $state(false);

	$effect(() => {
		space ||= data.spaces[0]?.id ?? '';
	});
	// la persona del selettore della famiglia, finché chi prenota non ne sceglie un'altra
	let pickedWho = $state('');
	const who = $derived(
		pickedWho || ((data.family.find((p) => p.id === family.id) ?? data.family[0])?.id ?? '')
	);
	const chosen = $derived(data.spaces.find((s) => s.id === space));
	// si parte dal minimo dello spazio; chi prenota lo cambia
	let party = $derived(chosen?.party_min ?? 1);
	let tickets = $state<Schemas['TicketLine'][]>([]);
	// il tariffario del turno (fascia, periodo o spazio); prima degli orari quello dello spazio
	let dayPrices = $state<Schemas['PriceChoice'][]>([]);
	const prices = $derived(dayPrices.length ? dayPrices : (chosen?.prices ?? []));
	const free = $derived(bookingTotal(prices, tickets, amount) === 0);

	const when = (b: Schemas['Booking']) =>
		new Date(b.starts_at).toLocaleString(getLocale(), {
			weekday: 'short',
			day: 'numeric',
			month: 'short',
			...(allDay(b.starts_at, b.ends_at) ? {} : { hour: '2-digit', minute: '2-digit' })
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
			else {
				await goto(resolve('/portale/prenota'), { invalidateAll: true });
				toast(m.booking_done({ status: bookingStatus[b.status]?.() ?? b.status }));
			}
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

<svelte:head><title>{m.booking_title()} · {data.site.name}</title></svelte:head>

{#if form && chosen}
	<PageHeader
		title={chosen.name}
		description={[spaceKinds[chosen.kind]?.(), chosen.location].filter(Boolean).join(' · ')}
		crumbs={[{ label: m.booking_title(), href: resolve('/portale/prenota') }]}
	/>
	{#if chosen.description}
		<p class="text-sm whitespace-pre-line">{chosen.description}</p>
	{/if}

	<PageSection title={m.portal_book_when()}>
		{#snippet description()}{chosen?.access === 'members'
				? m.events_access_members()
				: ''}{/snippet}
		<DayChoice {space} waitlist={chosen.waitlist ?? false} bind:day />
		{#if day}
			<SlotPicker
				priced={!prices.length}
				bind:prices={dayPrices}
				{space}
				{day}
				{party}
				max={chosen.max_slots ?? 1}
				waitlist={chosen.waitlist ?? false}
				bind:picked
				bind:amount
				bind:count
				bind:queued
			/>
		{/if}
	</PageSection>

	<PageSection title={m.portal_book_who()}>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="booking-who">{m.booking_who()}</Field.FieldLabel>
				<Choice
					id="booking-who"
					items={data.family.map((p) => ({
						value: p.id,
						label: `${p.first_name} ${p.last_name}`
					}))}
					value={who}
					onchange={(v) => (pickedWho = v)}
				/>
			</Field.Field>
			{#if !prices.length}
				<Field.Field>
					<Field.FieldLabel for="booking-party">{m.booking_party()}</Field.FieldLabel>
					<Input
						id="booking-party"
						type="number"
						min={chosen.party_min ?? 1}
						max={chosen.party_max ?? undefined}
						bind:value={party}
					/>
				</Field.Field>
			{/if}
		</div>
		{#if prices.length}
			<TicketLines
				id="booking-tickets"
				{prices}
				min={chosen.party_min ?? 1}
				max={chosen.party_max}
				bind:tickets
				bind:party
			/>
		{/if}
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
				variant="outline"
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
		<FormFill id="booking-form" form={chosen.form} count={people} bind:answers bind:attendees />
	</PageSection>

	<PageSection title={m.portal_book_payment()}>
		<PassChoice person={who} {space} bind:pass />
		{#if !queued && !free}
			<PayMethod
				methods={chosen.payment_methods ?? ['online']}
				labels={payMethods}
				bind:value={method}
			/>
		{/if}
		{#if picked}
			<p class="flex flex-wrap justify-between gap-2 border-t pt-3 font-medium">
				<span class="first-letter:uppercase">{dateTime(picked)}</span>
				<span>{m.portal_book_people({ count: people })}</span>
			</p>
		{:else}
			<p class="text-sm text-muted-foreground">{m.portal_book_pick_slot()}</p>
		{/if}
		{#if error}<ErrorAlert message={error} />{/if}
		<Button class="w-full sm:w-auto sm:self-start" disabled={busy || !picked} onclick={book}>
			{queued
				? m.booking_join_waitlist()
				: method === 'online' && !free
					? m.booking_book()
					: m.bookings_book()}
		</Button>
		{#if method === 'online' && !queued && !free}
			<p class="text-sm text-muted-foreground">{m.booking_hold_hint()}</p>
		{/if}
	</PageSection>
{:else}
	<PageHeader title={m.booking_title()} description={m.booking_description()} />

	{#if data.spaces.length === 0}
		<EmptyState title={m.booking_no_spaces()} />
	{:else}
		{#if kinds.length > 1}
			<div role="group" aria-label={m.space_kind()} class="tabs-scroll flex gap-2">
				{#each ['', ...kinds] as k (k)}
					<button
						type="button"
						aria-pressed={kind === k}
						class={cn(
							'flex min-h-11 shrink-0 items-center rounded-full border px-4 text-sm font-medium outline-none focus-visible:ring-[3px] focus-visible:ring-ring',
							kind === k
								? 'border-primary bg-primary text-primary-foreground'
								: 'bg-card hover:bg-muted'
						)}
						onclick={() => (kind = k)}
					>
						{k ? (spaceKinds[k]?.() ?? k) : m.portal_family_all()}
					</button>
				{/each}
			</div>
		{/if}
		<ul class="grid gap-3 sm:grid-cols-2">
			{#each listed as s (s.id)}
				<li>
					<a
						href="{resolve('/portale/prenota')}?{new URLSearchParams({ spazio: s.code })}"
						class="flex h-full items-center gap-3 rounded-xl bg-card p-4 ring-1 ring-foreground/10 outline-none hover:bg-muted/40 focus-visible:ring-[3px] focus-visible:ring-ring"
					>
						<span class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-semibold">{s.name}</span>
							<span class="text-sm text-muted-foreground">
								{[spaceKinds[s.kind]?.(), s.location].filter(Boolean).join(' · ')}
							</span>
							{#if s.description}<span class="line-clamp-2 text-sm">{s.description}</span>{/if}
						</span>
						<ChevronRightIcon class="shrink-0 text-muted-foreground" aria-hidden="true" />
					</a>
				</li>
			{/each}
		</ul>
	{/if}

	<PageSection title={m.booking_mine()} count={data.bookings.length}>
		{#if error}<ErrorAlert message={error} />{/if}
		{#if data.bookings.length === 0}
			<EmptyState title={m.booking_none()} />
		{:else}
			<ul class="-my-2 flex flex-col divide-y">
				{#each data.bookings as b (b.id)}
					<li class="flex flex-wrap items-center gap-2 py-3">
						<span class="flex min-w-0 flex-1 basis-48 flex-col">
							<span class="font-medium">{b.space_name}</span>
							<span class="text-sm text-muted-foreground first-letter:uppercase">
								{[
									when(b),
									b.person_name,
									b.amount_cents ? money(b.amount_cents) : m.booking_free()
								].join(' · ')}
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
						<Chip tone={b.status === 'confirmed' ? 'success' : 'muted'}>
							{bookingStatus[b.status]?.() ?? b.status}
						</Chip>
						<span class="flex w-full gap-2 sm:w-auto">
							{#if b.status === 'held' && !b.paid && b.installment_id}
								<Button class="flex-1 sm:flex-none" onclick={() => payFor(b)}
									>{m.portal_pay_now({ amount: money(b.amount_cents) })}</Button
								>
							{/if}
							<Button variant="outline" class="flex-1 sm:flex-none" onclick={() => cancel(b)}
								>{m.booking_cancel()}</Button
							>
						</span>
					</li>
				{/each}
			</ul>
		{/if}
	</PageSection>
{/if}
