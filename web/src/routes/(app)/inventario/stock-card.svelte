<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import LoanDialog from '#lib/components/inventory/loan-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';

	/** Articoli a quantità (divise per taglia, magliette del kit): totale e disponibile. */
	let {
		stocks,
		categories,
		lists,
		structure,
		options
	}: {
		stocks: Schemas['StockRow'][];
		categories: Schemas['AssetCategory'][];
		lists: Schemas['OptionList'][];
		structure: Schemas['Structure'];
		options: Schemas['AssetOptions'];
	} = $props();

	let lending = $state<Schemas['StockRow'] | null>(null);
	let lendOpen = $state(false);

	const stockCategories = $derived(categories.filter((c) => c.mode === 'stock' && c.active));
	let open = $state(false);
	let form = $state({ category: '', section_id: '', variant: '', location: '', total: 0 });
	const variants = $derived(
		lists.find(
			(l) => l.code === stockCategories.find((c) => c.code === form.category)?.variant_list
		)?.items ?? []
	);
	function edit(s?: Schemas['StockRow']) {
		form = s
			? {
					category: s.category,
					section_id: s.section_id,
					variant: s.variant,
					location: s.location,
					total: s.quantity_total
				}
			: {
					category: stockCategories[0]?.code ?? '',
					section_id: structure.units[0]?.id ?? '',
					variant: '',
					location: '',
					total: 0
				};
		open = true;
	}
	const columns = $derived<Column<Schemas['StockRow']>[]>([
		{
			label: m.inventory_category(),
			cell: category,
			primary: true,
			sort: 'categoria',
			value: (s) => s.category_name
		},
		{
			label: m.inventory_variant(),
			cell: variant,
			has: (s) => !!s.variant,
			sort: 'variante',
			value: (s) => s.variant
		},
		{
			label: m.inventory_location(),
			cell: location,
			has: (s) => !!s.location,
			sort: 'luogo',
			value: (s) => s.location
		},
		{
			label: m.inventory_available(),
			cell: available,
			right: true,
			end: true,
			sort: 'disponibili',
			value: (s) => s.quantity_available
		}
	]);
	const save = () =>
		api('/asset-stocks', {
			method: 'PUT',
			body: {
				category: form.category,
				section_id: form.section_id,
				variant: form.variant,
				location: form.location,
				quantity_total: form.total
			} satisfies Schemas['StockInput']
		});
</script>

{#snippet category(s: Schemas['StockRow'])}{s.category_name}{/snippet}
{#snippet variant(s: Schemas['StockRow'])}{s.variant || '—'}{/snippet}
{#snippet location(s: Schemas['StockRow'])}{s.location || '—'}{/snippet}
{#snippet available(s: Schemas['StockRow'])}{s.quantity_available} / {s.quantity_total}{/snippet}

{#snippet rowMenu(s: Schemas['StockRow'])}
	<RowMenu
		name={s.category_name}
		actions={[
			{ label: m.edit(), onselect: () => edit(s) },
			{
				label: m.loan_give(),
				disabled: s.quantity_available < 1,
				onselect: () => {
					lending = s;
					lendOpen = true;
				}
			}
		]}
	/>
{/snippet}

{#snippet add()}
	<Button size="sm" variant="outline" disabled={!stockCategories.length} onclick={() => edit()}>
		{m.inventory_stock_add()}
	</Button>
{/snippet}

<PageSection bare title={m.inventory_stock()}>
	{#snippet description()}{m.inventory_stock_hint()}{/snippet}
	{#snippet action()}{@render add()}{/snippet}
	<DataTable
		rows={stocks}
		key={(s) => s.id}
		label={m.inventory_stock()}
		{columns}
		menu={rowMenu}
		name={(s) => s.category_name}
		sortParam="ordine_scorte"
		empty={{
			title: m.inventory_stock_empty_title(),
			description: m.inventory_stock_none(),
			action: stockCategories.length ? add : undefined
		}}
	/>
</PageSection>

<FormDialog bind:open title={m.inventory_stock()} onsubmit={save}>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="st-category">{m.inventory_category()}</Field.FieldLabel>
				<Choice
					id="st-category"
					items={stockCategories.map((c) => ({ value: c.code, label: c.name }))}
					bind:value={form.category}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="st-variant">{m.inventory_variant()}</Field.FieldLabel>
				<Choice
					id="st-variant"
					items={[
						{ value: '', label: '—' },
						...variants.map((v) => ({ value: v.code, label: v.label }))
					]}
					bind:value={form.variant}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="st-location">{m.inventory_location()}</Field.FieldLabel>
				<Input id="st-location" bind:value={form.location} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="st-total">{m.inventory_total()}</Field.FieldLabel>
				<NumberField id="st-total" min={0} required bind:value={form.total} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="st-section">{m.spaces_section()}</Field.FieldLabel>
			<Choice
				id="st-section"
				items={structure.units.map((u) => ({ value: u.id, label: u.name }))}
				bind:value={form.section_id}
			/>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<LoanDialog bind:open={lendOpen} stock={lending} {options} />
