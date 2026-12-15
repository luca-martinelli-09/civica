<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormFill from '#lib/components/participation/form-fill.svelte';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import TagInput from '#lib/components/app/tag-input.svelte';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import {
		attendeesFor,
		type Answers,
		type AttendeeInput,
		type ParticipationForm
	} from '#lib/participation.js';

	/**
	 * La segreteria corregge persone e dati del modulo di una prenotazione (stato, pagamenti e
	 * «Sposta» sono nella testata); il prezzo resta quello pattuito. Un modulo come gli altri: la
	 * barra Annulla/Salva in fondo, l'avviso delle modifiche non salvate, e salvando si resta qui.
	 */
	let {
		booking,
		space,
		movable,
		suggestions = []
	}: {
		booking: Schemas['Booking'];
		space: Schemas['BookableSpace'] | undefined;
		/** Si può spostare: allora il rimando a «Sposta» in testata. */
		movable: boolean;
		/** I tag già usati nell'ente. */
		suggestions?: string[];
	} = $props();

	const ACTIVE = ['held', 'pending', 'confirmed', 'waitlist'];
	const blankForm: ParticipationForm = { fields: [], attendees: false };
	let party = $state(1);
	let tags = $state<string[]>([]);
	let answers = $state<Answers>({});
	let attendees = $state<AttendeeInput[]>([]);

	$effect.pre(() => {
		party = booking.party_size;
		tags = [...booking.tags];
		answers = { ...(booking.answers as Answers) };
		attendees = booking.attendees.map((a) => ({
			first_name: a.first_name,
			last_name: a.last_name,
			answers: { ...(a.answers as Answers) }
		}));
	});

	const live = $derived(ACTIVE.includes(booking.status));
	const save = () =>
		api(`/bookings/${booking.id}`, {
			method: 'PUT',
			body: {
				starts_at: null,
				slots: null,
				party_size: party,
				answers: answers as Record<string, never>,
				attendees: space ? attendeesFor(space.form, attendees) : [],
				tags
			} satisfies Schemas['BookingChange']
		});
</script>

{#if live && space}
	<FormPage
		full
		submitLabel={m.booking_manage_save()}
		value={[party, tags, answers, attendees]}
		onsubmit={save}
	>
		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{m.booking_manage_change()}</h2></Card.Title>
				{#if movable}<Card.Description>{m.booking_manage_move_hint()}</Card.Description>{/if}
			</Card.Header>
			<Card.Content>
				<Field.FieldGroup>
					<Field.Field class="sm:max-w-xs">
						<Field.FieldLabel for="bm-party">{m.booking_party()}</Field.FieldLabel>
						<NumberField
							id="bm-party"
							min={space.party_min ?? 1}
							max={space.party_max}
							bind:value={party}
						/>
					</Field.Field>
					<FormFill
						id="bm-form"
						form={space.form ?? blankForm}
						count={party}
						bind:answers
						bind:attendees
					/>
					<Field.Field>
						<Field.FieldLabel for="bm-tags">{m.space_tags()}</Field.FieldLabel>
						<TagInput
							id="bm-tags"
							aria-describedby="bm-tags-hint"
							{suggestions}
							bind:value={tags}
						/>
						<Field.FieldDescription id="bm-tags-hint">{m.space_tags_hint()}</Field.FieldDescription>
					</Field.Field>
				</Field.FieldGroup>
			</Card.Content>
		</Card.Root>
	</FormPage>
{/if}
