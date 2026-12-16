<script lang="ts">
	import type { CustomField, CustomList } from '#lib/custom-fields.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Textarea } from '#lib/components/ui/textarea/index.js';

	/**
	 * Gli input dei campi personalizzati (persone o rapporti), con i valori in `form`; un campo con
	 * `editable: false` resta disabilitato.
	 */
	let {
		fields,
		lists,
		form = $bindable(),
		prefix = 'cf'
	}: {
		fields: CustomField[];
		lists: CustomList[];
		form: Record<string, unknown>;
		prefix?: string;
	} = $props();

	const items = (f: CustomField) =>
		lists.find((l) => l.id === f.option_list_id)?.items.filter((i) => i.active !== false) ?? [];

	function toggle(key: string, code: string, on: boolean) {
		const list = (form[key] as string[]) ?? [];
		form[key] = on ? [...list, code] : list.filter((c) => c !== code);
	}
</script>

<Field.FieldGroup>
	{#each fields as f (f.id)}
		{@const id = `${prefix}-${f.key}`}
		{#if f.type === 'boolean'}
			<Field.Field orientation="horizontal">
				<Checkbox
					{id}
					disabled={f.editable === false}
					checked={form[f.key] === true}
					onCheckedChange={(on) => (form[f.key] = on)}
				/>
				<Field.FieldLabel for={id} class="font-normal">{f.label}</Field.FieldLabel>
			</Field.Field>
		{:else if f.type === 'multi_choice'}
			<Field.FieldSet {id} tabindex={-1}>
				<Field.FieldLegend variant="label">{f.label}</Field.FieldLegend>
				<Field.FieldGroup class="gap-3">
					{#each items(f) as item (item.code)}
						<Field.Field orientation="horizontal">
							<Checkbox
								id="{id}-{item.code}"
								disabled={f.editable === false}
								checked={((form[f.key] as string[]) ?? []).includes(item.code)}
								onCheckedChange={(on) => toggle(f.key, item.code, on)}
							/>
							<Field.FieldLabel for="{id}-{item.code}" class="font-normal">
								{item.label}
							</Field.FieldLabel>
						</Field.Field>
					{/each}
				</Field.FieldGroup>
			</Field.FieldSet>
		{:else}
			<Field.Field>
				<Field.FieldLabel for={id}>{f.label}</Field.FieldLabel>
				{#if f.type === 'long_text'}
					<Textarea
						{id}
						disabled={f.editable === false}
						rows={3}
						value={(form[f.key] as string) ?? ''}
						oninput={(e) => (form[f.key] = e.currentTarget.value)}
					/>
				{:else if f.type === 'choice'}
					<Choice
						{id}
						disabled={f.editable === false}
						items={[
							{ value: '', label: '—' },
							...items(f).map((item) => ({ value: item.code, label: item.label }))
						]}
						value={(form[f.key] as string) ?? ''}
						onchange={(v) => (form[f.key] = v || null)}
					/>
				{:else}
					<Input
						{id}
						disabled={f.editable === false}
						type={f.type === 'number' ? 'number' : f.type === 'date' ? 'date' : 'text'}
						required={f.required}
						value={form[f.key] == null ? '' : String(form[f.key])}
						oninput={(e) =>
							(form[f.key] =
								f.type === 'number'
									? e.currentTarget.value === ''
										? null
										: Number(e.currentTarget.value)
									: e.currentTarget.value)}
					/>
				{/if}
				{#if f.help}<Field.FieldDescription>{f.help}</Field.FieldDescription>{/if}
			</Field.Field>
		{/if}
	{/each}
</Field.FieldGroup>
