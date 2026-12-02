<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import SlotPicker from '#lib/components/booking/slot-picker.svelte';
	import FormFill from '#lib/components/participation/form-fill.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Separator } from '#lib/components/ui/separator/index.js';
	import { bookingStatus } from '#lib/booking.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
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
		open = $bindable(false),
		booking,
		space
	}: {
		open?: boolean;
		booking: Schemas['Booking'] | null;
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
		if (!open || !booking) return;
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

	const live = $derived(!!booking && ACTIVE.includes(booking.status));
	// gli stati in cui la segreteria porta una prenotazione, più quello attuale (es. in lista d'attesa)
	const statuses = $derived(
		[
			...new Set([
				booking?.status ?? 'confirmed',
				'confirmed',
				'pending',
				'no_show',
				'cancelled',
				'rejected'
			])
		].map((s) => ({ value: s, label: bookingStatus[s]?.() ?? s }))
	);
	const when = (b: Schemas['Booking']) => {
		const d = new Date(b.starts_at);
		const t = (iso: string) =>
			new Date(iso).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
		return `${d.toLocaleDateString(getLocale(), { weekday: 'long', day: 'numeric', month: 'long' })} · ${t(b.starts_at)}–${t(b.ends_at)}`;
	};

	async function run(work: () => Promise<unknown>) {
		busy = true;
		error = null;
		try {
			await work();
			await invalidateAll();
			open = false;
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
			api(`/bookings/${booking!.id}/status`, {
				method: 'POST',
				body: { status, reason } satisfies Schemas['StatusInput']
			})
		);
	const markPaid = () =>
		run(() =>
			api('/payments', {
				method: 'POST',
				body: {
					payer_person_id: booking!.person_id,
					method,
					amount_cents: booking!.due_cents,
					received_on: new Date().toLocaleDateString('sv'),
					installment_ids: [booking!.installment_id!]
				} satisfies Schemas['PaymentInput']
			})
		);
	const save = () =>
		run(() =>
			api(`/bookings/${booking!.id}`, {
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
</script>

<Dialog.Root bind:open>
	<Dialog.Content class="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
		{#if booking}
			<Dialog.Header>
				<Dialog.Title class="flex flex-wrap items-center gap-2">
					{booking.person_name} · {booking.space_name}
					<Badge variant={booking.status === 'confirmed' ? 'secondary' : 'outline'}>
						{bookingStatus[booking.status]?.() ?? booking.status}
					</Badge>
				</Dialog.Title>
				<Dialog.Description class="first-letter:uppercase">
					{when(booking)}{booking.code ? ` · ${booking.code}` : ''}
				</Dialog.Description>
			</Dialog.Header>

			<Field.FieldSet>
				<Field.FieldLegend>{m.booking_manage_status()}</Field.FieldLegend>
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
						onclick={setStatus}
					>
						{m.booking_manage_apply()}
					</Button>
				</div>
				{#if status === 'cancelled' || status === 'rejected'}
					<Field.FieldDescription>{m.booking_manage_close_hint()}</Field.FieldDescription>
				{/if}
			</Field.FieldSet>

			{#if booking.amount_cents > 0}
				<Separator />
				<Field.FieldSet>
					<Field.FieldLegend>{m.booking_manage_payment()}</Field.FieldLegend>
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
								{m.booking_manage_mark_paid({ amount: money(booking.due_cents) })}
							</Button>
						</div>
						<Field.FieldDescription>{m.booking_manage_paid_hint()}</Field.FieldDescription>
					{:else}
						<p class="text-sm text-muted-foreground">
							{money(booking.amount_cents)} · {booking.paid || booking.due_cents === 0
								? m.booking_share_paid()
								: m.booking_share_due()}
						</p>
					{/if}
				</Field.FieldSet>
			{/if}

			{#if live && space}
				<Separator />
				<Field.FieldSet>
					<Field.FieldLegend>{m.booking_manage_change()}</Field.FieldLegend>
					<Field.FieldGroup>
						<div class="grid gap-4 sm:grid-cols-2">
							<Field.Field>
								<Field.FieldLabel for="bm-day">{m.booking_day()}</Field.FieldLabel>
								<Input id="bm-day" type="date" bind:value={day} />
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
						<Field.FieldDescription>{m.booking_manage_move_hint()}</Field.FieldDescription>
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
					<Button class="self-start" disabled={busy} onclick={save}>
						{m.booking_manage_save()}
					</Button>
				</Field.FieldSet>
			{/if}

			{#if error}<ErrorAlert message={error} />{/if}
		{/if}
	</Dialog.Content>
</Dialog.Root>
