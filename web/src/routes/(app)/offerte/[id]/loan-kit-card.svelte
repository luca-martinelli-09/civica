<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le categorie di beni che ogni iscritto riceve in prestito, e chi deve ancora riceverle. */
	let {
		offer,
		kit,
		pending,
		categories
	}: {
		offer: string;
		kit: Schemas['LoanKit'];
		pending: Schemas['KitPending'][];
		categories: Schemas['AssetCategory'][];
	} = $props();

	let open = $state(false);
	let chosen = $state<string[]>([]);
	const name = (code: string) => categories.find((c) => c.code === code)?.name ?? code;

	const columns: Column<Schemas['KitPending']>[] = [
		{ label: m.checks_name(), cell: personCell, primary: true },
		{ label: m.loan_kit_missing(), cell: missingCell }
	];

	function edit() {
		chosen = [...kit.categories];
		open = true;
	}
	const save = () =>
		api(`/offers/${offer}/loan-kit`, {
			method: 'PUT',
			body: { categories: chosen } satisfies Schemas['LoanKit']
		});
</script>

{#snippet personCell(p: Schemas['KitPending'])}
	<a
		class="font-medium underline-offset-4 hover:underline"
		href={resolve('/(app)/persone/[id]', { id: p.person_id })}>{p.person_name}</a
	>
{/snippet}
{#snippet missingCell(p: Schemas['KitPending'])}{p.missing.join(', ')}{/snippet}

<PageSection bare title={m.loan_kit_title()} count={pending.length || undefined}>
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={edit}>{m.tpl_edit()}</Button>
	{/snippet}
	{#snippet description()}{m.loan_kit_description()}
		{#if kit.categories.length}· {kit.categories.map(name).join(', ')}{/if}{/snippet}
	<DataTable
		rows={pending}
		key={(p) => p.enrollment_id}
		label={m.loan_kit_title()}
		{columns}
		empty={{ title: kit.categories.length ? m.loan_kit_all_given() : m.loan_kit_none() }}
	/>
</PageSection>

<FormDialog bind:open title={m.loan_kit_title()} onsubmit={save}>
	<Field.FieldSet>
		<Field.FieldLegend variant="label">{m.loan_kit_categories()}</Field.FieldLegend>
		<div data-slot="checkbox-group" class="flex flex-col">
			{#each categories.filter((c) => c.active !== false) as c (c.code)}
				<label class="flex min-h-11 items-center gap-3 text-sm">
					<Checkbox
						checked={chosen.includes(c.code)}
						onCheckedChange={(on) =>
							(chosen = on ? [...chosen, c.code] : chosen.filter((x) => x !== c.code))}
					/>
					{c.name}
				</label>
			{/each}
		</div>
	</Field.FieldSet>
</FormDialog>
