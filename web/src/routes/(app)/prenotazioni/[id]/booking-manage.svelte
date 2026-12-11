<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import SlotPicker from '#lib/components/booking/slot-picker.svelte';
	import FormFill from '#lib/components/participation/form-fill.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { bookingStatus } from '#lib/booking.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import {
		attendeesFor,
		type Answers,
		type AttendeeInput,
		type ParticipationForm
	} from '#lib/participation.js';

	/**
	 * La segreteria gestisce una prenotazione: stato, incasso, orario, persone e dati del modulo.
	 * Il prezzo resta quello pattuito anche spostando l'orario.
	 */
	let {
		booking,
		space
	}: {
		booking: Schemas['Booking'];
		space: Schemas['BookableSpace'] | undefined;
	} = $props();

	const ACTIVE = ['held', 'pending', 'confirmed', 'waitlist'];
	const blankForm: ParticipationForm = { fields: [], attendees: false };
	let status = $state('confirmed');
	let reason = $state('');
	let method = $state('cash');
	let day = $state('');
	let picked = $state<string | null>(null);
	let count = $state(1);
	let party = $state(1);
	let tags = $state('');
	let answers = $state<Answers>({});
	let attendees = $state<AttendeeInput[]>([]);
	let error = $state<string | null>(null);
	let busy = $state(false);

	$effect(() => {
		status = booking.status;
		reason = '';
		day = new Date(booking.starts_at).toLocaleDateString('sv');
		party = booking.party_size;
		tags = booking.tags.join(', ');
		answers = { ...(booking.answers as Answers) };
		attendees = booking.attendees.map((a) => ({
			first_name: a.first_name,
			last_name: a.last_name,
			answers: { ...(a.answers as Answers) }
		}));
		error = null;
	});

	const live = $derived(ACTIVE.includes(booking.status));
	// gli stati in cui la segreteria porta una prenotazione, più quello attuale (es. in lista d'attesa)
	const statuses = $derived(
		[
			...new Set([
				booking.status ?? 'confirmed',
				'confirmed',
				'pending',
				'no_show',
				'cancelled',
				'rejected'
			])
		].map((s) => ({ value: s, label: bookingStatus[s]?.() ?? s }))
	);

	async function run(work: () => Promise<unknown>) {
		busy = true;
		error = null;
		try {
			await work();
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		} finally {
			busy = false;
		}
	}
	const setStatus = () =>
		run(() =>
			api(`/bookings/${booking.id}/status`, {
				method: 'POST',
				body: { status, reason } satisfies Schemas['StatusInput']
			})
		);
	// annullare o rifiutare chiude la prenotazione: si chiede conferma
	let ask = $state<Confirmation | null>(null);
	const applyStatus = () =>
		status === 'cancelled' || status === 'rejected'
			? (ask = {
					title: m.booking_manage_apply(),
					detail: bookingStatus[status]?.(),
					run: setStatus
				})
			: setStatus();
	const markPaid = () =>
		run(() =>
			api('/payments', {
				method: 'POST',
				body: {
					payer_person_id: booking.person_id,
					method,
					amount_cents: booking.due_cents,
					received_on: new Date().toLocaleDateString('sv'),
					installment_ids: [booking.installment_id!]
				} satisfies Schemas['PaymentInput']
			})
		);
	const save = () =>
		run(() =>
			api(`/bookings/${booking.id}`, {
				method: 'PUT',
				body: {
					starts_at: picked,
					slots: picked ? count : null,
					party_size: party,
					answers: answers as Record<string, never>,
					attendees: space ? attendeesFor(space.form, attendees) : [],
					tags: tags
						.split(',')
						.map((t) => t.trim())
						.filter(Boolean)
				} satisfies Schemas['BookingChange']
			})
		);
	const cards = $derived(1 + Number(booking.amount_cents > 0) + Number(!!(live && space)));
</script>

{#if error}<ErrorAlert message={error} />{/if}

<ConfirmDialog bind:confirmation={ask} />

<!-- tante colonne quante card: mai una card sola con il vuoto accanto -->
<div
	class={[
		'grid items-stretch gap-4',
		cards === 2 && 'xl:grid-cols-2',
		cards === 3 && 'xl:grid-cols-3'
	]}
>
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.booking_manage_status()}</h2></Card.Title>
			{#if status === 'cancelled' || status === 'rejected'}
				<Card.Description>{m.booking_manage_close_hint()}</Card.Description>
			{/if}
		</Card.Header>
		<Card.Content>
			<div class="flex flex-wrap items-end gap-3">
				<Field.Field class="w-48">
					<Field.FieldLabel for="bm-status">{m.booking_manage_status_new()}</Field.FieldLabel>
					<Choice id="bm-status" items={statuses} bind:value={status} />
				</Field.Field>
				{#if status === 'cancelled' || status === 'rejected'}
					<Field.Field class="min-w-48 flex-1">
						<Field.FieldLabel for="bm-reason">{m.booking_manage_reason()}</Field.FieldLabel>
						<Input id="bm-reason" bind:value={reason} />
					</Field.Field>
				{/if}
				<Button
					variant="outline"
					disabled={busy || status === booking.status}
					onclick={applyStatus}
				>
					{#if busy}<Spinner data-icon="inline-start" />{/if}
					{m.booking_manage_apply()}
				</Button>
			</div>
		</Card.Content>
	</Card.Root>

	{#if booking.amount_cents > 0}
		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{m.booking_manage_payment()}</h2></Card.Title>
			</Card.Header>
			<Card.Content>
				{#if booking.with_pass}
					<p class="text-sm text-muted-foreground">{m.booking_manage_with_pass()}</p>
				{:else if booking.due_cents > 0 && booking.installment_id && live}
					<div class="flex flex-wrap items-end gap-3">
						<Field.Field class="w-48">
							<Field.FieldLabel for="bm-method">{m.booking_manage_method()}</Field.FieldLabel>
							<Choice
								id="bm-method"
								items={[
									{ value: 'cash', label: m.payment_method_cash() },
									{ value: 'pos', label: m.payment_method_pos() },
									{ value: 'bank_transfer', label: m.payment_method_bank_transfer() }
								]}
								bind:value={method}
							/>
						</Field.Field>
						<Button variant="outline" disabled={busy} onclick={markPaid}>
							{#if busy}<Spinner data-icon="inline-start" />{/if}
							{m.booking_manage_mark_paid({ amount: money(booking.due_cents) })}
						</Button>
					</div>
					<p class="mt-2 text-sm text-muted-foreground">{m.booking_manage_paid_hint()}</p>
				{:else}
					<p class="text-sm text-muted-foreground">
						{money(booking.amount_cents)} · {booking.paid || booking.due_cents === 0
							? m.booking_share_paid()
							: m.booking_share_due()}
					</p>
				{/if}
			</Card.Content>
		</Card.Root>
	{/if}

	{#if live && space}
		<Card.Root class="col-span-full">
			<Card.Header>
				<Card.Title><h2>{m.booking_manage_change()}</h2></Card.Title>
				<Card.Description>{m.booking_manage_move_hint()}</Card.Description>
			</Card.Header>
			<Card.Content>
				<Field.FieldGroup>
					<div class="grid gap-4 sm:grid-cols-2">
						<Field.Field>
							<Field.FieldLabel for="bm-day">{m.booking_day()}</Field.FieldLabel>
							<DatePicker id="bm-day" bind:value={day} />
						</Field.Field>
						<Field.Field>
							<Field.FieldLabel for="bm-party">{m.booking_party()}</Field.FieldLabel>
							<Input
								id="bm-party"
								type="number"
								min={space.party_min ?? 1}
								max={space.party_max ?? undefined}
								bind:value={party}
							/>
						</Field.Field>
					</div>
					<SlotPicker
						space={booking.space_id}
						{day}
						{party}
						max={space.max_slots}
						bind:picked
						bind:count
					/>
					<FormFill
						id="bm-form"
						form={space.form ?? blankForm}
						count={party}
						bind:answers
						bind:attendees
					/>
					<Field.Field>
						<Field.FieldLabel for="bm-tags">{m.space_tags()}</Field.FieldLabel>
						<Input id="bm-tags" autocomplete="off" bind:value={tags} />
						<Field.FieldDescription>{m.space_tags_hint()}</Field.FieldDescription>
					</Field.Field>
				</Field.FieldGroup>
			</Card.Content>
			<Card.Footer class="justify-end">
				<Button disabled={busy} onclick={save}>
					{#if busy}<Spinner data-icon="inline-start" />{/if}
					{m.booking_manage_save()}
				</Button>
			</Card.Footer>
		</Card.Root>
	{/if}
</div>
