<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import SlotPicker from '#lib/components/booking/slot-picker.svelte';
	import FormFill from '#lib/components/participation/form-fill.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import {
		attendeesFor,
		type Answers,
		type AttendeeInput,
		type ParticipationForm
	} from '#lib/participation.js';

	/**
	 * La segreteria corregge orario, persone e dati del modulo di una prenotazione (stato e
	 * pagamenti sono nella pagina). Il prezzo resta quello pattuito anche spostando l'orario;
	 * salvando si resta qui.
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
</script>

{#if error}<ErrorAlert message={error} />{/if}

<div class="flex flex-col gap-4">
	{#if live && space}
		<Card.Root>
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
							<NumberField
								id="bm-party"
								min={space.party_min ?? 1}
								max={space.party_max}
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
