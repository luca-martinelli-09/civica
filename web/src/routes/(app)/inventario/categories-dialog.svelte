<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	/** Nuova categoria di bene: singolo (con matricola) o a quantità per variante (la taglia). */
	let { open = $bindable(false), lists }: { open?: boolean; lists: Schemas['OptionList'][] } =
		$props();

	let form = $state({ name: '', mode: 'item', variant_list: '' });
	$effect(() => {
		if (open) form = { name: '', mode: 'item', variant_list: '' };
	});
	const save = () =>
		api('/asset-categories', {
			method: 'PUT',
			body: {
				code: slug(form.name),
				name: form.name,
				mode: form.mode,
				variant_list: form.mode === 'stock' ? form.variant_list || null : null,
				active: true
			} satisfies Schemas['AssetCategory']
		});
</script>

<FormDialog
	bind:open
	title={m.inventory_new_category()}
	description={m.inventory_category_hint()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="ac-name">{m.inventory_category()}</Field.FieldLabel>
			<Input id="ac-name" required bind:value={form.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ac-mode">{m.inventory_mode()}</Field.FieldLabel>
			<Choice
				id="ac-mode"
				items={[
					{ value: 'item', label: m.inventory_mode_item() },
					{ value: 'stock', label: m.inventory_mode_stock() }
				]}
				bind:value={form.mode}
			/>
		</Field.Field>
		{#if form.mode === 'stock'}
			<Field.Field>
				<Field.FieldLabel for="ac-list">{m.inventory_variants()}</Field.FieldLabel>
				<Choice
					id="ac-list"
					items={[
						{ value: '', label: '—' },
						...lists.map((l) => ({ value: l.code, label: l.name }))
					]}
					bind:value={form.variant_list}
				/>
			</Field.Field>
		{/if}
	</Field.FieldGroup>
</FormDialog>
