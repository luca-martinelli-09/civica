<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { kindName } from '#lib/notices.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	let { kinds }: { kinds: Schemas['ConsentKind'][] } = $props();

	let open = $state(false);
	let editing = $state<Schemas['ConsentKind'] | null>(null);
	let form = $state({ name: '', required: false, archived: false });

	function edit(k?: Schemas['ConsentKind']) {
		editing = k ?? null;
		form = { name: k?.name ?? '', required: k?.required ?? false, archived: k?.archived ?? false };
		open = true;
	}

	const save = () =>
		editing
			? api(`/consent-kinds/${editing.code}`, {
					method: 'PUT',
					// vuoto: per un tipo di sempre torna il nome standard
					body: {
						name: form.name.trim() || null,
						required: form.required,
						archived: form.archived
					} satisfies Schemas['ConsentKindChange']
				})
			: api('/consent-kinds', {
					method: 'POST',
					body: {
						code: slug(form.name).replaceAll('-', '_'),
						name: form.name.trim(),
						required: form.required
					} satisfies Schemas['ConsentKindInput']
				});

	type K = Schemas['ConsentKind'];
	const columns: Column<K>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.set_col_status(), cell: statusCell, has: (k) => k.required || k.archived }
	];
</script>

{#snippet nameCell(k: K)}<span class="font-medium">{kindName(kinds, k.code)}</span>{/snippet}
{#snippet statusCell(k: K)}
	<span class="flex flex-wrap gap-1">
		{#if k.required}<Badge variant="secondary">{m.consent_kinds_required()}</Badge>{/if}
		{#if k.archived}<Badge variant="outline">{m.consent_kinds_archived()}</Badge>{/if}
	</span>
{/snippet}
{#snippet menu(k: K)}
	<RowMenu
		name={kindName(kinds, k.code)}
		actions={[{ label: m.edit(), onselect: () => edit(k) }]}
		remove={k.builtin
			? undefined
			: { run: () => api(`/consent-kinds/${k.code}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<PageSection bare title={m.consent_kinds_title()}>
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.consent_kinds_new()}
		</Button>
	{/snippet}
	<DataTable
		rows={kinds}
		key={(k) => k.code}
		name={(k) => kindName(kinds, k.code)}
		label={m.consent_kinds_title()}
		{columns}
		{menu}
		muted={(k) => k.archived}
	/>
</PageSection>

<FormDialog
	bind:open
	title={editing
		? m.consent_kinds_edit({ name: kindName(kinds, editing.code) })
		: m.consent_kinds_new()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="kind-name">{m.consent_kinds_name()}</Field.FieldLabel>
			<Input id="kind-name" required={!editing?.builtin} bind:value={form.name} />
			{#if editing?.builtin}
				<Field.FieldDescription>{m.consent_kinds_name_hint()}</Field.FieldDescription>
			{/if}
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Checkbox id="kind-required" bind:checked={form.required} />
			<Field.FieldLabel for="kind-required" class="font-normal">
				{m.consent_kinds_required()}
			</Field.FieldLabel>
		</Field.Field>
		{#if editing}
			<Field.Field orientation="horizontal">
				<Checkbox id="kind-archived" bind:checked={form.archived} />
				<Field.FieldLabel for="kind-archived" class="font-normal">
					{m.consent_kinds_archived()}
				</Field.FieldLabel>
			</Field.Field>
			<Field.FieldDescription>{m.consent_kinds_archived_hint()}</Field.FieldDescription>
		{/if}
	</Field.FieldGroup>
</FormDialog>
