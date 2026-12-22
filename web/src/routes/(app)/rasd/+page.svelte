<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import SendIcon from '@lucide/svelte/icons/send';
	import { api, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { clearFilters, filtering, type FilterField } from '#lib/filters.js';
	import { date, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { reload } from '#lib/reload.js';
	import { classes } from '../staff/staff.js';
	import type { PageProps } from './$types';

	/** Le righe per il Registro delle attività sportive: cosa c'è da comunicare e cosa è fatto. */
	let { data }: PageProps = $props();
	type Card = Schemas['RasdCard'];
	type Activity = Schemas['RasdActivity'];
	type Worker = Schemas['RasdWorker'];
	type Kind = Schemas['RasdKind'];

	const kinds: [string, () => string][] = [
		['sport', m.rasd_kind_sport],
		['teaching', m.rasd_kind_teaching],
		['training', m.rasd_kind_training]
	];
	const levels: [string, () => string][] = [
		['non_competitive', m.rasd_level_non_competitive],
		['provincial', m.rasd_level_provincial],
		['regional', m.rasd_level_regional],
		['national', m.rasd_level_national],
		['international', m.rasd_level_international]
	];
	const choices = (list: [string, () => string][]) =>
		list.map(([value, label]) => ({ value, label: label() }));
	const name = (list: readonly (readonly [string, () => string])[], code: string) =>
		list.find(([c]) => c === code)?.[1]() ?? code;

	const fields = $derived<FilterField[]>([
		{
			key: 'stagione',
			label: m.rasd_season(),
			icon: CalendarIcon,
			kind: 'select',
			fixed: true,
			default: [data.current || 'tutti'],
			options: [
				{ value: 'tutti', label: m.enrolled_seg_all() },
				...data.seasons.map((s) => ({ value: s.id, label: s.code }))
			]
		},
		{ key: 'comunicato', label: m.rasd_notified(), icon: SendIcon, kind: 'bool' }
	]);
	const filtered = $derived(filtering(page.url.searchParams, fields));
	const exportParams = $derived({ season_id: data.season, notified: data.notified });

	// la selezione è di una tabella per volta: si comunica una maschera del portale alla volta
	let picked = $state<Record<Kind, string[]>>({ cards: [], activities: [], workers: [] });
	const active = $derived((Object.keys(picked) as Kind[]).find((k) => picked[k].length > 0));
	const choose = (kind: Kind) => (ids: string[]) =>
		(picked = { cards: [], activities: [], workers: [], [kind]: ids });
	let marking = $state(false);
	let on = $state(today());
	async function notify(notified_on: string | null) {
		await api('/rasd/notices', {
			method: 'POST',
			body: {
				kind: active!,
				ids: picked[active!],
				notified_on
			} satisfies Schemas['RasdNoticeInput']
		});
		picked = { cards: [], activities: [], workers: [] };
		await reload();
	}

	// i dati sportivi di un'attività
	let editing = $state<Activity | null>(null);
	let form = $state({
		kind: 'sport',
		level: 'non_competitive',
		disciplines: '',
		body: '',
		place: ''
	});
	const bodies = $derived([...new Set(data.records.cards.map((c) => c.body))]);
	function edit(a: Activity) {
		form = a.data
			? { ...form, ...a.data }
			: {
					kind: 'sport',
					level: 'non_competitive',
					disciplines: '',
					body: bodies[0] ?? '',
					place: ''
				};
		editing = a;
	}
	const save = () => api(`/rasd/activities/${editing!.id}`, { method: 'PUT', body: form });
	let confirmation = $state<Confirmation | null>(null);
	const clearData = (a: Activity) =>
		(confirmation = {
			title: m.rasd_remove(),
			detail: a.name,
			run: () => api(`/rasd/activities/${a.id}`, { method: 'DELETE' })
		});
	const unmark = () =>
		(confirmation = {
			title: m.rasd_unmark(),
			detail: m.rasd_selected({ count: picked[active!].length }),
			action: m.rasd_unmark(),
			run: () => notify(null)
		});
	const span = (from?: string | null, to?: string | null) =>
		[from && date(from), to && date(to)].filter(Boolean).join(' – ') || '—';
	const empty = $derived({ title: m.rasd_none() });
</script>

{#snippet notified(on: string | null | undefined)}
	{#if on}{date(on)}{:else}<Chip tone="warning">{m.rasd_pending()}</Chip>{/if}
{/snippet}
{#snippet person(p: Card | Worker)}
	<a
		class="font-medium underline-offset-4 hover:underline"
		href={resolve('/(app)/persone/[id]', { id: p.person_id })}>{p.last_name} {p.first_name}</a
	>
	{#if p.tax_code}<span class="block font-mono text-xs text-muted-foreground">{p.tax_code}</span>
	{:else}<span class="block text-xs text-destructive">{m.rasd_no_code()}</span>{/if}
{/snippet}

{#snippet cardBody(c: Card)}{c.body}{/snippet}
{#snippet cardNumber(c: Card)}{[c.card_type, c.card_number].filter(Boolean).join(' · ') ||
		'—'}{/snippet}
{#snippet cardSpan(c: Card)}{span(c.valid_from, c.valid_to)}{/snippet}
{#snippet cardOn(c: Card)}{@render notified(c.notified_on)}{/snippet}

{#snippet actName(a: Activity)}
	<a
		class="font-medium underline-offset-4 hover:underline"
		href={resolve('/(app)/offerte/[id]', { id: a.id })}>{a.name}</a
	>
	<span class="block text-xs text-muted-foreground">{a.section_name}</span>
{/snippet}
{#snippet actData(a: Activity)}
	{#if a.data}
		{name(kinds, a.data.kind ?? '')} · {name(levels, a.data.level ?? '')}
		<span class="block text-xs text-muted-foreground"
			>{[a.data.disciplines, a.data.body].filter(Boolean).join(' · ')}</span
		>
	{:else}
		<Button variant="link" size="sm" class="h-auto px-0" onclick={() => edit(a)}
			>{m.rasd_missing()}</Button
		>
	{/if}
{/snippet}
{#snippet actSpan(a: Activity)}{span(a.starts_on, a.ends_on)}{/snippet}
{#snippet actPeople(a: Activity)}{a.participants}{/snippet}
{#snippet actOn(a: Activity)}
	{#if a.data || a.notified_on}{@render notified(a.notified_on)}{:else}—{/if}
{/snippet}
{#snippet actMenu(a: Activity)}
	<RowMenu
		name={a.name}
		actions={[
			{ label: m.rasd_edit(), onselect: () => edit(a) },
			...(a.data ? [{ label: m.rasd_remove(), onselect: () => clearData(a) }] : [])
		]}
	/>
{/snippet}

{#snippet workRole(w: Worker)}
	{w.role}<span class="block text-xs text-muted-foreground">{w.section_name}</span>
{/snippet}
{#snippet workClass(w: Worker)}{name(classes, w.classification)}{/snippet}
{#snippet workSpan(w: Worker)}{span(w.valid_from, w.valid_to)}{/snippet}
{#snippet workOn(w: Worker)}{@render notified(w.notified_on)}{/snippet}

<svelte:head><title>{m.rasd_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.rasd_title()} description={m.rasd_description()} />

<FilterBar {fields} search={false} />

<p class="max-w-prose text-sm text-muted-foreground">{m.rasd_hint()}</p>

<PageSection bare title={m.rasd_cards()} count={data.records.cards.length}>
	{#snippet action()}<ExportLink list="rasd_cards" params={exportParams} />{/snippet}
	<DataTable
		rows={data.records.cards}
		key={(c) => c.id}
		name={(c) => `${c.first_name} ${c.last_name}`}
		label={m.rasd_cards()}
		bind:selected={() => picked.cards, choose('cards')}
		columns={[
			{ label: m.inj_person(), cell: person, primary: true },
			{ label: m.rasd_body(), cell: cardBody },
			{ label: m.rasd_card(), cell: cardNumber },
			{ label: m.rasd_validity(), cell: cardSpan },
			{ label: m.rasd_notified(), cell: cardOn }
		] satisfies Column<Card>[]}
		{empty}
		{filtered}
		onclear={() => clearFilters(fields)}
		paged
	/>
</PageSection>

<PageSection bare title={m.rasd_activities()} count={data.records.activities.length}>
	{#snippet action()}<ExportLink list="rasd_activities" params={exportParams} />{/snippet}
	<DataTable
		rows={data.records.activities}
		key={(a) => a.id}
		name={(a) => a.name}
		label={m.rasd_activities()}
		bind:selected={() => picked.activities, choose('activities')}
		columns={[
			{ label: m.inj_offer(), cell: actName, primary: true },
			{ label: m.rasd_kind(), cell: actData },
			{ label: m.rasd_period(), cell: actSpan },
			{ label: m.rasd_participants(), cell: actPeople, right: true },
			{ label: m.rasd_notified(), cell: actOn }
		] satisfies Column<Activity>[]}
		menu={actMenu}
		{empty}
		{filtered}
		onclear={() => clearFilters(fields)}
		paged
	/>
</PageSection>

<PageSection bare title={m.rasd_workers()} count={data.records.workers.length}>
	{#snippet action()}<ExportLink list="rasd_workers" params={exportParams} />{/snippet}
	<DataTable
		rows={data.records.workers}
		key={(w) => w.id}
		name={(w) => `${w.first_name} ${w.last_name}`}
		label={m.rasd_workers()}
		bind:selected={() => picked.workers, choose('workers')}
		columns={[
			{ label: m.inj_person(), cell: person, primary: true },
			{ label: m.rasd_role(), cell: workRole },
			{ label: m.rasd_classification(), cell: workClass },
			{ label: m.rasd_period(), cell: workSpan },
			{ label: m.rasd_notified(), cell: workOn }
		] satisfies Column<Worker>[]}
		{empty}
		{filtered}
		onclear={() => clearFilters(fields)}
		paged
	/>
</PageSection>

<SelectionBar
	count={active ? picked[active].length : 0}
	label={m.rasd_selected({ count: active ? picked[active].length : 0 })}
	onclear={() => (picked = { cards: [], activities: [], workers: [] })}
>
	<Button size="sm" onclick={() => ((on = today()), (marking = true))}>{m.rasd_mark()}</Button>
	<Button size="sm" variant="outline" onclick={unmark}>{m.rasd_unmark()}</Button>
</SelectionBar>

<FormDialog bind:open={marking} title={m.rasd_mark()} onsubmit={() => notify(on)}>
	<Field.Field>
		<Field.FieldLabel for="rasd-on">{m.rasd_notified_on()}</Field.FieldLabel>
		<DatePicker id="rasd-on" required bind:value={on} />
	</Field.Field>
</FormDialog>

<FormDialog
	bind:open={() => editing !== null, (o) => !o && (editing = null)}
	title={m.rasd_complete({ name: editing?.name ?? '' })}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="rasd-kind">{m.rasd_kind()}</Field.FieldLabel>
			<Choice id="rasd-kind" items={choices(kinds)} bind:value={form.kind} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rasd-level">{m.rasd_level()}</Field.FieldLabel>
			<Choice id="rasd-level" items={choices(levels)} bind:value={form.level} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rasd-disc">{m.rasd_disciplines()}</Field.FieldLabel>
			<Input id="rasd-disc" required maxlength={500} bind:value={form.disciplines} />
			<Field.FieldDescription>{m.rasd_disciplines_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rasd-body">{m.rasd_body()}</Field.FieldLabel>
			<Input id="rasd-body" required maxlength={200} list="rasd-bodies" bind:value={form.body} />
			<datalist id="rasd-bodies"
				>{#each bodies as b (b)}<option value={b}></option>{/each}</datalist
			>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rasd-place">{m.rasd_place()}</Field.FieldLabel>
			<Input id="rasd-place" required maxlength={200} bind:value={form.place} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<ConfirmDialog bind:confirmation />
