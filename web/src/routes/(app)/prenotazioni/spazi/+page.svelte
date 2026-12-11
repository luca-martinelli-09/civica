<script lang="ts">
	import { toast } from '#lib/toast.svelte.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CalendarCheckIcon from '@lucide/svelte/icons/calendar-check';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import LayersIcon from '@lucide/svelte/icons/layers';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import ShapesIcon from '@lucide/svelte/icons/shapes';
	import TagIcon from '@lucide/svelte/icons/tag';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { spaceInUse, spaceKinds, spaceStatus, spaceStatusLabel } from '#lib/booking.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import CheckinDialog from './checkin-dialog.svelte';
	import type { PageProps } from './$types';

	/**
	 * Spazi ed eventi: tutto ciò che si prenota, con tipologia, stato e tag. Un evento è uno spazio
	 * di tipologia «evento» con le sue date come periodi di apertura.
	 */
	let { data }: PageProps = $props();

	// i filtri stanno nell'indirizzo: «Attuali» (sale prenotabili ed eventi in corso) c'è sempre
	const tags = $derived([...new Set(data.spaces.flatMap((s) => s.tags))].sort());
	const filterFields = $derived<FilterField[]>([
		{
			key: 'attuali',
			label: m.bookable_filter_current(),
			icon: CalendarCheckIcon,
			kind: 'bool',
			fixed: true,
			default: ['1']
		},
		{
			key: 'tipo',
			label: m.space_kind(),
			icon: ShapesIcon,
			kind: 'select',
			options: Object.entries(spaceKinds).map(([value, label]) => ({ value, label: label() }))
		},
		{
			key: 'stato',
			label: m.space_status(),
			icon: CircleDotIcon,
			kind: 'select',
			options: Object.entries(spaceStatus).map(([value, label]) => ({
				value,
				label:
					value === 'draft'
						? `${label()} / ${m.space_status_not_bookable().toLowerCase()}`
						: label()
			}))
		},
		...(data.structure.units.length > 1
			? [
					{
						key: 'sezione',
						label: m.spaces_section(),
						icon: LayersIcon,
						kind: 'select' as const,
						options: data.structure.units.map((u) => ({ value: u.id, label: u.name }))
					}
				]
			: []),
		{
			key: 'tag',
			label: m.space_tags(),
			icon: TagIcon,
			kind: 'select',
			options: tags.map((t) => ({ value: t, label: t }))
		}
	]);
	const q = $derived(page.url.searchParams);
	function clearFilters() {
		const next = cleared(q, filterFields, ['cerca']);
		// anche gli spazi non attuali: «Attuali» resta, ma spento
		next.set('attuali', '0');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}
	const unitName = (id: string) => data.structure.units.find((u) => u.id === id)?.name ?? '';
	const listed = $derived(
		data.spaces
			.filter((s) => {
				const [kind, status, search] = [q.get('tipo'), q.get('stato'), q.get('cerca')?.trim()];
				const [unit, tag] = [q.get('sezione'), q.get('tag')];
				return (
					(!kind || s.kind === kind) &&
					(!unit || s.section_id === unit) &&
					(!tag || s.tags.includes(tag)) &&
					(!status || s.booking_status === status) &&
					((q.get('attuali') ?? '1') !== '1' || spaceInUse(s)) &&
					(!search || `${s.name} ${s.tags.join(' ')}`.toLowerCase().includes(search.toLowerCase()))
				);
			})
			.sort(
				(a, b) =>
					Number(b.booking_status === 'published') - Number(a.booking_status === 'published') ||
					a.name.localeCompare(b.name)
			)
	);

	// il link diretto: la pagina pubblica per gli spazi aperti a tutti, il portale per gli altri
	let copied = $state<string | null>(null);
	async function copyLink(s: Schemas['Space']) {
		const settings = await api<Schemas['BookingSettings']>(`/spaces/${s.id}/booking-settings`);
		const page = settings.access === 'public' ? '/prenota' : '/portale/prenota';
		const link = `${location.origin}${page}?${new URLSearchParams({ spazio: s.code })}`;
		await navigator.clipboard.writeText(link).catch(() => prompt(m.bookable_link(), link));
		copied = s.id;
		toast(m.bookable_link_copied());
		setTimeout(() => (copied = null), 2000);
	}
	let entries = $state<Schemas['Space'] | null>(null);
	// nuovo spazio o evento: nome, sezione e tipologia, poi le impostazioni di prenotazione
	let creating = $state(false);
	let form = $state({ name: '', section_id: '', kind: 'event' });
	function startNew() {
		form = { name: '', section_id: data.structure.units[0]?.id ?? '', kind: 'event' };
		creating = true;
	}
	const columns = $derived<Column<Schemas['Space']>[]>([
		{ label: m.org_name(), cell: name, primary: true, sort: 'nome', value: (s) => s.name },
		{
			label: m.space_kind(),
			cell: kindCell,
			sort: 'tipo',
			value: (s) => spaceKinds[s.kind]?.() ?? s.kind
		},
		{
			label: m.space_status(),
			cell: statusCell,
			end: true,
			sort: 'stato',
			value: (s) => spaceStatus[s.booking_status]?.() ?? s.booking_status
		},
		{ label: m.space_tags(), cell: tagsCell, has: (s) => s.tags.length > 0 }
	]);
	async function create() {
		const made = await api<Schemas['Saved']>('/spaces', {
			method: 'POST',
			body: {
				name: form.name,
				code: `${slug(form.name)}-${Date.now().toString(36)}`,
				section_id: form.section_id,
				parent_space_id: null,
				capacity: null,
				active: true
			} satisfies Schemas['SpaceInput']
		});
		const settings = await api<Schemas['BookingSettings']>(`/spaces/${made.id}/booking-settings`);
		await api(`/spaces/${made.id}/booking-settings`, {
			method: 'PUT',
			body: { ...settings, kind: form.kind } satisfies Schemas['BookingSettings']
		});
		creating = false;
		await goto(resolve('/(app)/prenotazioni/spazi/[id]', { id: made.id }));
	}
</script>

{#snippet name(s: Schemas['Space'])}
	<span class="flex flex-col">
		<span class="font-medium">{s.name}</span>
		<span class="text-xs text-muted-foreground">{unitName(s.section_id)}</span>
	</span>
{/snippet}

{#snippet kindCell(s: Schemas['Space'])}{spaceKinds[s.kind]?.() ?? s.kind}{/snippet}

{#snippet statusCell(s: Schemas['Space'])}
	<Badge variant={s.booking_status === 'published' ? 'secondary' : 'outline'}>
		{spaceStatusLabel(s.booking_status, s.kind)}
	</Badge>
{/snippet}

{#snippet tagsCell(s: Schemas['Space'])}
	<span class="flex flex-wrap gap-1">
		{#each s.tags as t (t)}<Badge variant="outline">{t}</Badge>{/each}
	</span>
{/snippet}

{#snippet rowMenu(s: Schemas['Space'])}
	<RowMenu
		name={s.name}
		actions={[
			{
				label: m.bookable_settings(),
				href: resolve('/(app)/prenotazioni/spazi/[id]', { id: s.id })
			},
			{ label: m.checkin_title(), onselect: () => (entries = s) },
			...(['published', 'hidden'].includes(s.booking_status)
				? [
						{
							label: copied === s.id ? m.bookable_link_copied() : m.bookable_link(),
							onselect: () => copyLink(s)
						}
					]
				: [])
		]}
	/>
{/snippet}

{#snippet add()}
	<Button size="sm" onclick={startNew}>
		<PlusIcon data-icon="inline-start" />
		{m.bookable_new()}
	</Button>
{/snippet}

<svelte:head><title>{m.nav_bookable()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.nav_bookable()} count={listed.length} description={m.bookable_description()}>
	{@render add()}
</PageHeader>

<div class="flex flex-col gap-4">
	<FilterBar fields={filterFields} searchLabel={m.bookable_search()} />
	<DataTable
		rows={listed}
		key={(s) => s.id}
		label={m.nav_bookable()}
		{columns}
		menu={rowMenu}
		empty={{ title: m.bookable_empty_title(), description: m.bookable_none(), action: add }}
		filtered={filtering(q, filterFields, ['cerca']) ||
			(q.get('attuali') !== '0' && data.spaces.length > 0)}
		onclear={clearFilters}
	/>
</div>

<FormDialog bind:open={creating} title={m.bookable_new()} onsubmit={create}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="new-name">{m.org_name()}</Field.FieldLabel>
			<Input id="new-name" required bind:value={form.name} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="new-kind">{m.space_kind()}</Field.FieldLabel>
				<Choice
					id="new-kind"
					items={Object.entries(spaceKinds).map(([value, label]) => ({ value, label: label() }))}
					bind:value={form.kind}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="new-section">{m.bookable_section()}</Field.FieldLabel>
				<Choice
					id="new-section"
					items={data.structure.units.map((u) => ({ value: u.id, label: u.name }))}
					bind:value={form.section_id}
				/>
			</Field.Field>
		</div>
		<Field.FieldDescription>{m.bookable_new_hint()}</Field.FieldDescription>
	</Field.FieldGroup>
</FormDialog>

<CheckinDialog bind:space={entries} />
