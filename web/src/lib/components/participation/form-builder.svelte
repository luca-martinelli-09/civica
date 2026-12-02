<script lang="ts">
	import XIcon from '@lucide/svelte/icons/x';
	import Choice from '#lib/components/app/choice.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { fieldTypes, type ParticipationForm } from '#lib/participation.js';

	/** I campi del modulo di un evento o di uno spazio, e se chiedere i partecipanti. */
	let { form = $bindable(), id }: { form: ParticipationForm; id: string } = $props();

	const types = Object.entries(fieldTypes).map(([value, label]) => ({ value, label: label() }));
	const scopes = $derived([
		{ value: 'order', label: m.pform_scope_order() },
		{ value: 'attendee', label: m.pform_scope_attendee() }
	]);
</script>

<Field.FieldSet>
	<Field.FieldLegend>{m.pform_title()}</Field.FieldLegend>
	<Field.FieldDescription>{m.pform_hint()}</Field.FieldDescription>
	<Field.Field orientation="horizontal">
		<Switch id="{id}-attendees" bind:checked={form.attendees} />
		<Field.FieldLabel for="{id}-attendees">{m.pform_attendees()}</Field.FieldLabel>
	</Field.Field>
	{#each form.fields as f, i (i)}
		<div class="flex flex-col gap-2 rounded-md border p-3">
			<div class="grid gap-2 sm:grid-cols-[2fr_1fr_auto]">
				<Input
					required
					aria-label={m.pform_label()}
					placeholder={m.pform_label()}
					bind:value={f.label}
				/>
				<Choice aria-label={m.pform_type()} items={types} bind:value={f.type} />
				<Button
					variant="ghost"
					size="icon"
					aria-label={m.pform_remove()}
					onclick={() => form.fields.splice(i, 1)}
				>
					<XIcon />
				</Button>
			</div>
			{#if f.type === 'choice'}
				<Input
					required
					aria-label={m.pform_options()}
					placeholder={m.pform_options()}
					value={(f.options ?? []).join(', ')}
					oninput={(e) => (f.options = e.currentTarget.value.split(','))}
				/>
			{/if}
			<div class="flex flex-wrap items-center gap-4">
				{#if form.attendees}
					<Choice
						class="w-56"
						size="sm"
						aria-label={m.pform_scope()}
						items={scopes}
						value={f.scope ?? 'order'}
						onchange={(v) => (f.scope = v)}
					/>
				{/if}
				<label class="flex items-center gap-2 text-sm">
					<Checkbox bind:checked={f.required} />
					{m.pform_required()}
				</label>
			</div>
		</div>
	{/each}
	<Button
		variant="outline"
		size="sm"
		class="self-start"
		disabled={form.fields.length >= 30}
		onclick={() =>
			form.fields.push({
				key: '',
				label: '',
				type: 'text',
				required: false,
				options: [],
				scope: form.attendees ? 'attendee' : 'order'
			})}
	>
		{m.pform_add_field()}
	</Button>
</Field.FieldSet>
