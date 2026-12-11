<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	let { types }: { types: Schemas['RelationType'][] } = $props();

	let open = $state(false);
	let source = $state('person');
	let form = $state<Schemas['RelationTypeInput']>({
		code: '',
		name: '',
		target: 'person',
		requires_document: false,
		active: true
	});

	function add() {
		form = { code: '', name: '', target: 'person', requires_document: false, active: true };
		source = 'person';
		open = true;
	}

	type T = Schemas['RelationType'];
	const columns: Column<T>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.reltypes_source(), cell: sourceCell },
		{ label: m.reltypes_target(), cell: targetCell },
		{ label: m.reltypes_document(), cell: docCell, has: (t) => t.requires_document }
	];
</script>

{#snippet nameCell(t: T)}<span class="font-medium">{t.name}</span>{/snippet}
{#snippet sourceCell(t: T)}
	<Badge variant="outline">
		{t.source === 'organization' ? m.reltypes_from_organization() : m.reltypes_from_person()}
	</Badge>
{/snippet}
{#snippet targetCell(t: T)}
	<Badge variant="secondary">
		{t.target === 'person' ? m.reltypes_to_person() : m.reltypes_to_organization()}
	</Badge>
{/snippet}
{#snippet docCell(t: T)}
	{#if t.requires_document}<Badge variant="outline">{m.reltypes_document()}</Badge>{:else}—{/if}
{/snippet}

<PageSection bare title={m.reltypes_title()}>
	{#snippet description()}{m.reltypes_description()}{/snippet}
	<DataTable
		rows={types}
		key={(t) => t.id}
		name={(t) => t.name}
		label={m.reltypes_title()}
		{columns}
		empty={{ title: m.reltypes_empty() }}
	/>
	<div class="flex flex-wrap items-center gap-2">
		<Button variant="outline" onclick={add}>
			<PlusIcon data-icon="inline-start" />
			{m.reltypes_new()}
		</Button>
	</div>
</PageSection>

<FormDialog
	bind:open
	title={m.reltypes_new()}
	onsubmit={() =>
		api('/relation-types', {
			method: 'POST',
			body: { ...form, source: source as Schemas['RelationTarget'] }
		})}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="rlt-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="rlt-name"
				required
				bind:value={form.name}
				oninput={() => (form.code = slug(form.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rlt-code">{m.org_code()}</Field.FieldLabel>
			<Input id="rlt-code" class="font-mono" required bind:value={form.code} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rlt-source">{m.reltypes_source()}</Field.FieldLabel>
			<Choice
				id="rlt-source"
				items={[
					{ value: 'person', label: m.reltypes_from_person() },
					{ value: 'organization', label: m.reltypes_from_organization() }
				]}
				bind:value={source}
				onchange={(v) => {
					// da un'organizzazione si arriva solo a un'organizzazione
					if (v === 'organization') form.target = 'organization';
				}}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rlt-target">{m.reltypes_target()}</Field.FieldLabel>
			<Choice
				id="rlt-target"
				disabled={source === 'organization'}
				items={[
					{ value: 'person', label: m.reltypes_to_person() },
					{ value: 'organization', label: m.reltypes_to_organization() }
				]}
				bind:value={form.target}
			/>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Checkbox id="rlt-doc" bind:checked={form.requires_document} />
			<Field.FieldLabel for="rlt-doc" class="font-normal"
				>{m.reltypes_document_label()}</Field.FieldLabel
			>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
