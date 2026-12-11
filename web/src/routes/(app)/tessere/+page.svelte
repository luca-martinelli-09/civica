<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import { goto, invalidateAll } from '$app/navigation';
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
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import CardDialog from '#lib/components/person/card-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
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
			options: [...new Set(data.cards.flatMap((c) => (c.card_type ? [c.card_type] : [])))].map(
				(t) => ({ value: t, label: t })
			)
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
	const today = new Date().toLocaleDateString('sv');
	/** Dove sta la tessera rispetto a oggi. */
	const phase = (c: Schemas['Card']) =>
		c.valid_from > today ? 'future' : c.valid_to < today ? 'scadute' : 'valide';
	const param = (k: string) => page.url.searchParams.get(k) ?? '';
	const rows = $derived(
		data.cards.filter(
			(c) =>
				(!param('tipo') || c.card_type === param('tipo')) &&
				(!param('validita') || phase(c) === param('validita')) &&
				(!param('scadenza_dal') || c.valid_to >= param('scadenza_dal')) &&
				(!param('scadenza_al') || c.valid_to <= param('scadenza_al')) &&
				(!param('senza_numero') || (param('senza_numero') === '1') === !c.card_number) &&
				(!param('cerca') ||
					`${c.last_name} ${c.first_name} ${c.card_number ?? ''}`
						.toLowerCase()
						.includes(param('cerca').toLowerCase()))
		)
	);
	function clearFilters() {
		const q = cleared(page.url.searchParams, fields, ['cerca']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${q}`, { reset: false });
	}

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

	type Card = Schemas['Card'];
	const personHref = (c: Card) =>
		`${resolve('/(app)/persone/[id]', { id: c.person_id })}?sezione=tesseramento`;
	const columns: Column<Card>[] = [
		{
			label: m.members_name(),
			cell: nameCell,
			primary: true,
			sort: 'nome',
			value: (c) => `${c.last_name} ${c.first_name}`
		},
		{ label: m.cards_number(), cell: numberCell, sort: 'numero', value: (c) => c.card_number },
		{
			label: m.cards_type(),
			cell: typeCell,
			has: (c) => !!c.card_type,
			sort: 'tipo',
			value: (c) => c.card_type
		},
		{ label: m.cards_validity(), cell: validityCell, sort: 'scadenza', value: (c) => c.valid_to }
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

<svelte:head><title>{m.cards_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.cards_title()} count={rows.length} description={m.cards_description()}>
	<Button
		size="sm"
		variant="outline"
		onclick={() => ((body = { name: '', code: '', kind: 'national_network' }), (bodyOpen = true))}
	>
		<PlusIcon data-icon="inline-start" />
		{m.cards_body_new()}
	</Button>
	{#if data.bodies.length > 0}
		<Button size="sm" onclick={() => ((outcome = null), (cardOpen = true))}>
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
	onclear={clearFilters}
	defaultSort="nome"
/>

<CardDialog
	bind:open={cardOpen}
	bodies={data.bodies}
	body={data.body}
	title={m.cards_new()}
	ondone={(o) => ((outcome = o), invalidateAll())}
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
