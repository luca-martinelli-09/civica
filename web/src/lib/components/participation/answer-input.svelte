<script lang="ts">
	import Choice from '#lib/components/app/choice.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Answers, FormField } from '#lib/participation.js';

	/** Un campo del modulo da compilare, col controllo adatto al tipo. */
	let {
		field,
		answers = $bindable(),
		id
	}: { field: FormField; answers: Answers; id: string } = $props();

	const text = (v: unknown) => (typeof v === 'string' || typeof v === 'number' ? String(v) : '');
	const set = (v: unknown) => (answers[field.key] = v);
	const inputType: Record<string, string> = {
		number: 'number',
		date: 'date',
		email: 'email',
		phone: 'tel'
	};
</script>

{#if field.type === 'boolean'}
	<Field.Field orientation="horizontal">
		<Checkbox
			{id}
			required={field.required}
			checked={answers[field.key] === true}
			onCheckedChange={(on) => set(on)}
		/>
		<Field.FieldLabel for={id}>{field.label}{field.required ? ' *' : ''}</Field.FieldLabel>
	</Field.Field>
{:else}
	<Field.Field>
		<Field.FieldLabel for={id}>{field.label}{field.required ? ' *' : ''}</Field.FieldLabel>
		{#if field.type === 'long_text'}
			<Textarea
				{id}
				rows={2}
				required={field.required}
				value={text(answers[field.key])}
				oninput={(e) => set(e.currentTarget.value)}
			/>
		{:else if field.type === 'choice'}
			<Choice
				{id}
				required={field.required}
				placeholder={m.pform_choose()}
				items={(field.options ?? []).map((o) => ({ value: o, label: o }))}
				value={text(answers[field.key])}
				onchange={set}
			/>
		{:else}
			<Input
				{id}
				type={inputType[field.type] ?? 'text'}
				step={field.type === 'number' ? 'any' : undefined}
				required={field.required}
				value={text(answers[field.key])}
				oninput={(e) => set(e.currentTarget.value)}
			/>
		{/if}
	</Field.Field>
{/if}
