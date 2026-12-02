<script lang="ts">
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Answers, AttendeeInput, ParticipationForm } from '#lib/participation.js';
	import AnswerInput from './answer-input.svelte';

	/** Il modulo da compilare: i campi dell'ordine e, se chiesti, nome, cognome e campi di ognuno
	 * degli `count` partecipanti. */
	let {
		form,
		count,
		answers = $bindable(),
		attendees = $bindable(),
		id
	}: {
		form: ParticipationForm;
		count: number;
		answers: Answers;
		attendees: AttendeeInput[];
		id: string;
	} = $props();

	const order = $derived(form.fields.filter((f) => (f.scope ?? 'order') === 'order'));
	const each = $derived(form.fields.filter((f) => f.scope === 'attendee'));

	$effect(() => {
		const n = form.attendees ? Math.max(0, Math.min(Number(count) || 0, 30)) : 0;
		if (attendees.length > n) attendees.length = n;
		while (attendees.length < n) attendees.push({ first_name: '', last_name: '', answers: {} });
	});
</script>

{#each order as f (f.key)}
	<AnswerInput field={f} bind:answers id="{id}-{f.key}" />
{/each}
{#each attendees as a, i (i)}
	<Field.FieldSet class="rounded-md border p-3">
		<Field.FieldLegend variant="label">{m.pform_attendee_n({ n: i + 1 })}</Field.FieldLegend>
		<div class="grid gap-3 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="{id}-{i}-first">{m.pform_first_name()} *</Field.FieldLabel>
				<Input id="{id}-{i}-first" required autocomplete="off" bind:value={a.first_name} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="{id}-{i}-last">{m.pform_last_name()} *</Field.FieldLabel>
				<Input id="{id}-{i}-last" required autocomplete="off" bind:value={a.last_name} />
			</Field.Field>
		</div>
		{#each each as f (f.key)}
			<AnswerInput field={f} bind:answers={a.answers} id="{id}-{i}-{f.key}" />
		{/each}
	</Field.FieldSet>
{/each}
