<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import { goto } from '$app/navigation';
	import { reload } from '#lib/reload.js';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import BadgeCheckIcon from '@lucide/svelte/icons/badge-check';
	import CalendarClockIcon from '@lucide/svelte/icons/calendar-clock';
	import HashIcon from '@lucide/svelte/icons/hash';
	import LandmarkIcon from '@lucide/svelte/icons/landmark';
	import ShapesIcon from '@lucide/svelte/icons/shapes';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { batch } from '#lib/batch.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import CardDialog from '#lib/components/person/card-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { filtering, type FilterField, clearFilters } from '#lib/filters.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const kinds: Record<string, () => string> = {
		fsn: m.body_kind_fsn,
		dsa: m.body_kind_dsa,
		eps: m.body_kind_eps,
		national_network: m.body_kind_national_network,
		other: m.body_kind_other
	};

	// l'ente è sempre uno: il filtro fisso `ente` si cambia, non si toglie
	const fields = $derived<FilterField[]>([
		...(data.bodies.length > 0
			? [
					{
						key: 'ente',
						label: m.cards_body(),
						icon: LandmarkIcon,
						kind: 'select' as const,
						fixed: true,
						default: [data.body],
						options: data.bodies.map((b) => ({
							value: b.id!,
							label: `${b.name} · ${kinds[b.kind]?.() ?? b.kind}`
						}))
					}
				]
			: []),
		{
			key: 'tipo',
			label: m.cards_type(),
			icon: ShapesIcon,
			kind: 'select',
			nullable: true,
			options: data.types.map((t) => ({ value: t, label: t }))
		},
		{
			key: 'validita',
			label: m.cards_validity(),
			icon: BadgeCheckIcon,
			kind: 'select',
			options: [
				{ value: 'valide', label: m.cards_valid_today() },
				{ value: 'scadute', label: m.cards_expired() },
				{ value: 'future', label: m.cards_future() }
			]
		},
		{
			key: 'scadenza',
			label: m.cards_valid_to(),
			icon: CalendarClockIcon,
			kind: 'date-range',
			params: ['scadenza_dal', 'scadenza_al']
		},
		{ key: 'senza_numero', label: m.cards_without_number(), icon: HashIcon, kind: 'bool' }
	]);
	// i filtri e l'ordine li applica l'API, una pagina per volta
	const rows = $derived(data.cards?.items ?? []);

	// nuovo ente
	let bodyOpen = $state(false);
	let body = $state({ name: '', code: '', kind: 'national_network' });
	const saveBody = async () => {
		const { id } = await api<Schemas['Saved']>('/affiliation-bodies', {
			method: 'PUT',
			body: { ...body, code: body.code || slug(body.name) } satisfies Schemas['AffiliationBody']
		});
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${resolve('/(app)/tessere')}?ente=${id}`, { reset: false });
	};

	// nuova tessera e numero
	let cardOpen = $state(false);
	let outcome = $state<Schemas['CardsCreated'] | null>(null);
	let numbering = $state<Schemas['Card'] | null>(null);
	let numberOpen = $state(false);
	let number = $state('');
	const saveNumber = () =>
		api(`/cards/${numbering!.id}/number`, {
			method: 'PUT',
			body: { card_number: number || null } satisfies Schemas['CardNumber']
		});

	// in blocco: i numeri in sequenza seguono l'ordine dell'elenco
	let selected = $state<string[]>([]);
	let bulkOpen = $state(false);
	let bulk = $state({ action: 'number', value: '' });
	const bulkActions = [
		{ value: 'number', label: m.cards_bulk_number() },
		{ value: 'card_type', label: m.cards_type() },
		{ value: 'insurance', label: m.cards_bulk_insurance() },
		{ value: 'delete', label: m.cards_bulk_delete() }
	];
	const ordered = () => [
		...rows.filter((r) => selected.includes(r.id)).map((r) => r.id),
		...selected.filter((id) => !rows.some((r) => r.id === id))
	];
	const saveBulk = () =>
		batch(
			'/cards/batch',
			{
				card_ids: ordered(),
				action: bulk.action,
				value: bulk.value || null
			} satisfies Schemas['CardBatch'],
			async (ids) => {
				selected = ids;
				await reload();
			}
		).then(() => (selected = []));

	type Card = Schemas['Card'];
	const personHref = (c: Card) =>
		`${resolve('/(app)/persone/[id]', { id: c.person_id })}?sezione=tesseramento`;
	const columns: Column<Card>[] = [
		{
			label: m.members_name(),
			cell: nameCell,
			primary: true,
			sort: 'nome'
		},
		{ label: m.cards_number(), cell: numberCell, sort: 'numero' },
		{
			label: m.cards_type(),
			cell: typeCell,
			has: (c) => !!c.card_type,
			sort: 'tipo'
		},
		{ label: m.cards_validity(), cell: validityCell, sort: 'scadenza' }
	];
	function setNumber(c: Card) {
		numbering = c;
		number = c.card_number ?? '';
		numberOpen = true;
	}
</script>

{#snippet nameCell(c: Card)}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
	<a class="font-semibold underline-offset-4 hover:underline" href={personHref(c)}
		>{c.last_name} {c.first_name}</a
	>
{/snippet}
{#snippet numberCell(c: Card)}<span class="font-mono">{c.card_number ?? '—'}</span>{/snippet}
{#snippet typeCell(c: Card)}{c.card_type ?? ''}{/snippet}
{#snippet validityCell(c: Card)}{date(c.valid_from)} – {date(c.valid_to)}{/snippet}
{#snippet menu(c: Card)}
	<RowMenu
		name={`${c.first_name} ${c.last_name}`}
		actions={[
			{ label: m.row_open(), href: personHref(c) },
			{
				label: m.cards_set_number({ name: `${c.first_name} ${c.last_name}` }),
				onselect: () => setNumber(c)
			}
		]}
	/>
{/snippet}
{#snippet create()}
	<Button size="sm" variant="outline" onclick={() => ((outcome = null), (cardOpen = true))}>
		<PlusIcon data-icon="inline-start" />
		{m.cards_new()}
	</Button>
{/snippet}

<svelte:head><title>{m.cards_title()} · {data.site.name}</title></svelte:head>

<PageHeader
	title={m.cards_title()}
	count={data.cards?.total ?? 0}
	description={m.cards_description()}
>
	<Button
		variant={data.bodies.length > 0 ? 'outline' : 'default'}
		onclick={() => ((body = { name: '', code: '', kind: 'national_network' }), (bodyOpen = true))}
	>
		<PlusIcon data-icon="inline-start" />
		{m.cards_body_new()}
	</Button>
	{#if data.bodies.length > 0}
		<Button onclick={() => ((outcome = null), (cardOpen = true))}>
			<PlusIcon data-icon="inline-start" />
			{m.cards_new()}
		</Button>
	{/if}
</PageHeader>

<FilterBar {fields}>
	{#snippet actions()}
		{#if data.bodies.length > 0}
			<ExportLink list="cards" params={{ affiliation_body_id: data.body }} />
		{/if}
	{/snippet}
</FilterBar>

{#if outcome}
	<Alert.Root>
		<CircleCheckIcon />
		<Alert.Title
			>{m.cards_created({ created: outcome.created, skipped: outcome.skipped.length })}</Alert.Title
		>
	</Alert.Root>
{/if}

<DataTable
	{rows}
	key={(c) => c.id}
	label={m.cards_title()}
	{columns}
	{menu}
	empty={{
		title: m.cards_none(),
		description: m.cards_none_description(),
		action: data.bodies.length > 0 ? create : undefined
	}}
	filtered={filtering(page.url.searchParams, fields, ['cerca'])}
	onclear={() => clearFilters(fields, ['cerca'])}
	defaultSort="nome"
	bind:selected
/>
<SelectionBar
	count={selected.length}
	label={m.cards_selected({ count: selected.length })}
	onclear={() => (selected = [])}
>
	<Button size="sm" onclick={() => ((bulk = { action: 'number', value: '' }), (bulkOpen = true))}
		>{m.bulk_edit()}</Button
	>
</SelectionBar>

<FormDialog
	bind:open={bulkOpen}
	title={m.bulk_edit()}
	description={m.cards_selected({ count: selected.length })}
	destructive={bulk.action === 'delete'}
	onsubmit={saveBulk}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="cards-bulk-action">{m.cards_bulk_action()}</Field.FieldLabel>
			<Choice id="cards-bulk-action" items={bulkActions} bind:value={bulk.action} />
		</Field.Field>
		{#if bulk.action !== 'delete'}
			<Field.Field>
				<Field.FieldLabel for="cards-bulk-value"
					>{bulk.action === 'number'
						? m.cards_bulk_first()
						: m.cards_bulk_value()}</Field.FieldLabel
				>
				<Input
					id="cards-bulk-value"
					class={bulk.action === 'number' ? 'font-mono' : ''}
					required={bulk.action === 'number'}
					bind:value={bulk.value}
				/>
				{#if bulk.action === 'number'}
					<Field.FieldDescription>{m.cards_bulk_number_hint()}</Field.FieldDescription>
				{/if}
			</Field.Field>
		{/if}
	</Field.FieldGroup>
</FormDialog>

{#if data.cards}<Pagination total={data.cards.total} perPage={data.cards.per_page} />{/if}

<CardDialog
	bind:open={cardOpen}
	bodies={data.bodies}
	body={data.body}
	title={m.cards_new()}
	ondone={(o) => ((outcome = o), reload())}
/>

<FormDialog bind:open={bodyOpen} title={m.cards_body_new()} onsubmit={saveBody}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="body-name">{m.org_name()}</Field.FieldLabel>
			<Input id="body-name" required bind:value={body.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="body-kind">{m.cards_kind()}</Field.FieldLabel>
			<Choice
				id="body-kind"
				items={Object.entries(kinds).map(([code, label]) => ({ value: code, label: label() }))}
				bind:value={body.kind}
			/>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={numberOpen}
	title={numbering
		? m.cards_set_number({ name: `${numbering.first_name} ${numbering.last_name}` })
		: ''}
	onsubmit={saveNumber}
>
	<Field.Field>
		<Field.FieldLabel for="card-number-edit">{m.cards_number()}</Field.FieldLabel>
		<Input id="card-number-edit" class="font-mono" bind:value={number} />
	</Field.Field>
</FormDialog>
