<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import LoanDialog from '#lib/components/inventory/loan-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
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

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.inventory_stock()}</h2></Card.Title>
		<Card.Description>{m.inventory_stock_hint()}</Card.Description>
		<Card.Action>
			<Button size="sm" variant="outline" disabled={!stockCategories.length} onclick={() => edit()}>
				{m.inventory_stock_add()}
			</Button>
		</Card.Action>
	</Card.Header>
	<Card.Content>
		{#if stocks.length === 0}
			<p class="text-sm text-muted-foreground">{m.inventory_stock_none()}</p>
		{:else}
			<Table.Root>
				<Table.Header>
					<Table.Row>
						<Table.Head>{m.inventory_category()}</Table.Head>
						<Table.Head>{m.inventory_variant()}</Table.Head>
						<Table.Head>{m.inventory_location()}</Table.Head>
						<Table.Head class="text-right">{m.inventory_available()}</Table.Head>
						<Table.Head></Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each stocks as s (s.id)}
						<Table.Row class="cursor-pointer" onclick={() => edit(s)}>
							<Table.Cell>{s.category_name}</Table.Cell>
							<Table.Cell>{s.variant || '—'}</Table.Cell>
							<Table.Cell>{s.location || '—'}</Table.Cell>
							<Table.Cell class="text-right tabular-nums">
								{s.quantity_available} / {s.quantity_total}
							</Table.Cell>
							<Table.Cell class="text-right">
								<Button
									size="sm"
									variant="ghost"
									disabled={s.quantity_available < 1}
									onclick={(e) => {
										e.stopPropagation();
										lending = s;
										lendOpen = true;
									}}
								>
									{m.loan_give()}
								</Button>
							</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		{/if}
	</Card.Content>
</Card.Root>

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
				<Input id="st-total" type="number" min="0" required bind:value={form.total} />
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
